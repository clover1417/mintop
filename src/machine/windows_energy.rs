use std::{
    fs::File,
    mem::offset_of,
    os::windows::io::{AsRawHandle, FromRawHandle},
};
use windows::{
    Win32::{
        Devices::DeviceAndDriverInstallation::*,
        Foundation::*,
        Storage::FileSystem::*,
        System::{IO::DeviceIoControl, Power::*},
    },
    core::PCWSTR,
};

fn query(file: &File, code: u32, size: usize) -> Option<Vec<u8>> {
    let mut data = vec![0; size];
    let mut n = 0;
    unsafe {
        DeviceIoControl(
            HANDLE(file.as_raw_handle()),
            code,
            None,
            0,
            Some(data.as_mut_ptr().cast()),
            size as u32,
            Some(&mut n),
            None,
        )
        .ok()?;
    }
    (n as usize == size).then_some(data)
}

fn name(data: &[u8]) -> Option<String> {
    if !data.len().is_multiple_of(2) || !data.ends_with(&[0, 0]) {
        return None;
    }
    let utf16 = data
        .as_chunks::<2>()
        .0
        .iter()
        .map(|a| u16::from_le_bytes(*a))
        .collect::<Vec<_>>();
    String::from_utf16(&utf16[..utf16.len() - 1]).ok()
}

// EMI v2 channels are variable-sized and can start on a 2-byte boundary.
fn channels(version: u32, data: &[u8]) -> Option<Vec<String>> {
    let word = |p: usize| Some(u16::from_le_bytes(data.get(p..p + 2)?.try_into().ok()?) as usize);
    let supported =
        |p: usize| data.get(p..p + 4) == Some(&EmiMeasurementUnitPicowattHours.0.to_le_bytes()[..]);
    match version {
        EMI_VERSION_V1 if supported(0) => {
            let p = offset_of!(EMI_METADATA_V1, MeteredHardwareName);
            Some(vec![name(data.get(p..p + word(p - 2)?)?)?])
        }
        EMI_VERSION_V2 => {
            let count = word(offset_of!(EMI_METADATA_V2, ChannelCount))?;
            let mut p = offset_of!(EMI_METADATA_V2, Channels);
            let mut labels = Vec::new();
            for _ in 0..count {
                if !supported(p) {
                    return None;
                }
                let size = word(p + offset_of!(EMI_CHANNEL_V2, ChannelNameSize))?;
                p += offset_of!(EMI_CHANNEL_V2, ChannelName);
                labels.push(name(data.get(p..p + size)?)?);
                p += size;
            }
            Some(labels)
        }
        _ => None,
    }
}

struct Channel {
    index: usize,
    last: Option<(u64, u64)>,
}

pub(super) struct Meter {
    file: File,
    size: usize,
    packages: Vec<Channel>,
}

impl Meter {
    pub(super) fn open() -> Option<Self> {
        let guid = &GUID_DEVICE_ENERGY_METER;
        let present = CM_GET_DEVICE_INTERFACE_LIST_PRESENT;
        let mut size = 0;
        unsafe {
            if CM_Get_Device_Interface_List_SizeW(&mut size, guid, PCWSTR::null(), present)
                != CR_SUCCESS
                || !(2..=65536).contains(&size)
            {
                return None;
            }
            let mut paths = vec![0; size as usize];
            if CM_Get_Device_Interface_ListW(guid, PCWSTR::null(), &mut paths, present)
                != CR_SUCCESS
            {
                return None;
            }
            for path in paths
                .split_inclusive(|c| *c == 0)
                .filter(|p| p.len() > 1 && p.ends_with(&[0]))
            {
                if let Ok(h) = CreateFileW(
                    PCWSTR(path.as_ptr()),
                    GENERIC_READ.0,
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    None,
                    OPEN_EXISTING,
                    FILE_ATTRIBUTE_NORMAL,
                    None,
                ) && let Some(meter) = Self::new(File::from_raw_handle(h.0))
                {
                    return Some(meter);
                }
            }
        }
        None
    }

    fn new(file: File) -> Option<Self> {
        let version = u16::from_le_bytes(query(&file, IOCTL_EMI_GET_VERSION, 2)?.try_into().ok()?);
        let size = u32::from_le_bytes(
            query(&file, IOCTL_EMI_GET_METADATA_SIZE, 4)?
                .try_into()
                .ok()?,
        ) as usize;
        if !(1..=1 << 20).contains(&size) {
            return None;
        }
        let labels = channels(version.into(), &query(&file, IOCTL_EMI_GET_METADATA, size)?)?;
        let mut packages = Vec::new();
        for (index, label) in labels.iter().enumerate() {
            // Ignore whole-system meters and subdomains already in the package.
            if label == "Current Socket Energy"
                || label
                    .strip_prefix("RAPL_Package")
                    .and_then(|s| s.strip_suffix("_PKG"))
                    .is_some_and(|s| s.parse::<u32>().is_ok())
            {
                packages.push(Channel { index, last: None });
            }
        }
        (!packages.is_empty()).then_some(Self {
            file,
            size: labels.len() * size_of::<EMI_CHANNEL_MEASUREMENT_DATA>(),
            packages,
        })
    }

    pub(super) fn sample(&mut self, _elapsed: f64) -> Option<f64> {
        let data = query(&self.file, IOCTL_EMI_GET_MEASUREMENT, self.size)?;
        let mut watts = Some(0.);
        for ch in &mut self.packages {
            let row = data.get(ch.index * 16..)?;
            let energy = u64::from_le_bytes(row[..8].try_into().ok()?);
            let time = u64::from_le_bytes(row[8..16].try_into().ok()?);
            let prev = ch.last.replace((energy, time));
            // Picowatt-hours per 100 ns tick.
            watts = watts.and_then(|w| {
                let (before, t) = prev?;
                let delta = energy.checked_sub(before)?;
                (time > t).then(|| w + 0.036 * delta as f64 / (time - t) as f64)
            });
        }
        watts
    }
}

#[cfg(test)]
#[test]
fn variable_channel_names_and_truncated_metadata() {
    let mut data = vec![0; offset_of!(EMI_METADATA_V2, Channels)];
    data[offset_of!(EMI_METADATA_V2, ChannelCount)] = 2;
    for label in ["PSYS", "RAPL_Package0_PKG"] {
        data.extend(0u32.to_le_bytes());
        data.extend(((label.len() + 1) as u16 * 2).to_le_bytes());
        data.extend(label.encode_utf16().chain([0]).flat_map(u16::to_le_bytes));
    }
    assert_eq!(channels(2, &data).unwrap(), ["PSYS", "RAPL_Package0_PKG"]);
    data.pop();
    assert_eq!(channels(2, &data), None);
}
