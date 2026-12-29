use super::Gpu;
use nvml_wrapper::{
    Device, Nvml,
    enum_wrappers::device::{Clock, TemperatureSensor},
    enums::device::{BusType, UsedGpuMemory},
    struct_wrappers::device::{ProcessInfo, ProcessUtilizationSample},
};
use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Default)]
pub struct Nvidia {
    library: Option<Nvml>,
    last: HashMap<String, u64>,
}

#[cfg(windows)]
fn init() -> Option<Nvml> {
    use std::{ffi::OsString, os::windows::ffi::OsStringExt, path::PathBuf};
    use windows::Win32::{
        System::{Com::CoTaskMemFree, SystemInformation::GetSystemDirectoryW},
        UI::Shell::{FOLDERID_ProgramFiles, KF_FLAG_DEFAULT, SHGetKnownFolderPath},
    };

    // Avoid looking for nvml.dll in the directory where mintop was launched.
    let mut system = [0; 260];
    let len = unsafe { GetSystemDirectoryW(Some(&mut system)) } as usize;
    if len == 0 || len >= system.len() {
        return None;
    }
    let mut path = PathBuf::from(OsString::from_wide(&system[..len])).join("nvml.dll");
    if !path.is_file() {
        // Standard (non-DCH) drivers put NVML under Program Files.
        let program_files =
            unsafe { SHGetKnownFolderPath(&FOLDERID_ProgramFiles, KF_FLAG_DEFAULT, None) }.ok()?;
        let folder = unsafe { OsString::from_wide(program_files.as_wide()) };
        unsafe { CoTaskMemFree(Some(program_files.0.cast())) };
        path = PathBuf::from(folder).join(r"NVIDIA Corporation\NVSMI\nvml.dll");
    }
    Nvml::builder().lib_path(path.as_os_str()).init().ok()
}

#[cfg(target_os = "linux")]
fn init() -> Option<Nvml> {
    Nvml::init().ok()
}

impl Nvidia {
    /// With suspended cards, look up only known awake PCI addresses.
    pub fn sample(&mut self, active: Option<&[String]>) -> Vec<Gpu> {
        if matches!(active, Some([])) {
            *self = Self::default();
            return vec![];
        }
        if self.library.is_none() {
            self.library = init();
        }
        let Some(library) = &self.library else {
            return vec![];
        };
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_micros() as u64;
        let mut next = HashMap::new();
        let mut gpus = Vec::new();
        let mut sample = |d: Device<'_>, fallback: String| {
            let id = d
                .pci_info()
                .ok()
                .and_then(|info| pci_id(&info.bus_id))
                .or_else(|| d.uuid().ok())
                .unwrap_or(fallback);
            let last = self
                .last
                .get(&id)
                .copied()
                .filter(|&v| v <= now)
                .unwrap_or_else(|| now.saturating_sub(1_000_000));
            let (gpu, timestamp) = read_device(&d, id, last, now);
            next.insert(gpu.id.clone(), timestamp);
            gpus.push(gpu);
        };
        match active {
            Some(ids) => {
                for id in ids {
                    if let Ok(d) = library.device_by_pci_bus_id(id.as_str()) {
                        sample(d, id.clone());
                    }
                }
            }
            None => {
                for i in 0..library.device_count().unwrap_or(0) {
                    if let Ok(d) = library.device_by_index(i) {
                        sample(d, format!("nvml:{i}"));
                    }
                }
            }
        }
        self.last = next;
        if gpus.is_empty() {
            self.library = None;
        }
        gpus
    }
}

fn pci_id(id: &str) -> Option<String> {
    let (domain, slot) = id.split_once(':')?;
    let domain = u32::from_str_radix(domain, 16).ok()?;
    Some(format!("{domain:04x}:{}", slot.to_ascii_lowercase()))
}

fn integrated(name: &str) -> bool {
    name.split(|c: char| !c.is_ascii_alphanumeric())
        .any(|word| {
            ["tegra", "nvgpu", "orin", "thor", "gb10"]
                .iter()
                .any(|w| word.eq_ignore_ascii_case(w))
        })
}

fn read_device(d: &Device<'_>, id: String, last: u64, now: u64) -> (Gpu, u64) {
    let mut name = d.name().unwrap_or_else(|_| "NVIDIA".into());
    let shared = integrated(&name) || matches!(d.bus_type(), Ok(BusType::Fpci));
    if shared && !name.starts_with("NVIDIA") {
        name.insert_str(0, "NVIDIA ");
    }
    let mut gpu = Gpu {
        id,
        name,
        shared,
        load: d.utilization_rates().ok().and_then(|v| percent(v.gpu)),
        encoder: d
            .encoder_utilization()
            .ok()
            .and_then(|v| percent(v.utilization)),
        decoder: d
            .decoder_utilization()
            .ok()
            .and_then(|v| percent(v.utilization)),
        temp: d.temperature(TemperatureSensor::Gpu).ok().map(f64::from),
        clock: d.clock_info(Clock::Graphics).ok().map(f64::from),
        power: d.power_usage().ok().map(|v| v as f64 / 1000.0),
        limit: d.enforced_power_limit().ok().map(|v| v as f64 / 1000.0),
        ..Gpu::default()
    };
    if !shared {
        if let Ok(m) = d.memory_info() {
            memory(&mut gpu, m.total, m.free, Some(m.reserved));
        } else if let Ok(legacy) = &d.nvml().lib().nvmlDeviceGetMemoryInfo {
            // Older drivers expose only the v1 symbol. Its output has no reservation field.
            let mut info = std::mem::MaybeUninit::uninit();
            if unsafe { legacy(d.handle(), info.as_mut_ptr()) } == 0 {
                let m = unsafe { info.assume_init() };
                memory(&mut gpu, m.total, m.free, None);
            }
        }
    }
    for list in [
        d.running_compute_processes(),
        d.running_graphics_processes(),
    ] {
        match list {
            Ok(processes) => merge(&mut gpu, processes),
            Err(_) => gpu.client_status = "Partial NVML process data".into(),
        }
    }
    let mut timestamp = now;
    if !gpu.clients.is_empty()
        && let Ok(samples) = d.process_utilization_stats(last)
    {
        timestamp = update_load(&mut gpu, last, samples);
    }
    (gpu, timestamp)
}

fn percent(value: u32) -> Option<f64> {
    (value <= 100).then_some(value as f64)
}

fn memory(gpu: &mut Gpu, total: u64, free: u64, reserved: Option<u64>) {
    // NVML versions disagree on whether Used already includes the driver reservation.
    if total > 0
        && let Some(used) = total
            .checked_sub(free)
            .and_then(|v| v.checked_sub(reserved.unwrap_or(0)))
    {
        gpu.total = Some(total);
        gpu.used = Some(used);
        gpu.reserved = reserved;
    }
}

fn merge(gpu: &mut Gpu, processes: Vec<ProcessInfo>) {
    for p in processes {
        // One PID can have both graphics and compute contexts on this GPU.
        let client = gpu.clients.entry(p.pid).or_default();
        if !gpu.shared
            && let UsedGpuMemory::Used(bytes) = p.used_gpu_memory
            && bytes != u64::MAX
        {
            client.memory = client.memory.max(Some(bytes));
        }
    }
}

fn update_load(gpu: &mut Gpu, last: u64, samples: Vec<ProcessUtilizationSample>) -> u64 {
    let mut latest = HashMap::new();
    let mut timestamp = last;
    for entry in samples {
        timestamp = timestamp.max(entry.timestamp);
        if let Some(client) = gpu.clients.get_mut(&entry.pid)
            && let Some(load) = percent(entry.sm_util)
        {
            let seen = latest.entry(entry.pid).or_insert(last);
            if entry.timestamp > *seen {
                client.load = Some(load);
                *seen = entry.timestamp;
            }
        }
    }
    timestamp
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_ids_and_memory_types() {
        assert_eq!(pci_id("00000000:8A:00.1").as_deref(), Some("0000:8a:00.1"));
        assert_eq!(pci_id("00001234:8A:00.1").as_deref(), Some("1234:8a:00.1"));
        assert!(integrated("NVIDIA Thor"));
        assert!(integrated("Orin (nvgpu)"));
        assert!(integrated("NVIDIA GB10"));
        assert!(!integrated("NVIDIA GB100"));
    }

    #[test]
    fn driver_reservation_and_bad_memory_readings() {
        let mut gpu = Gpu::default();
        memory(&mut gpu, 4096, 4100, None);
        assert_eq!(gpu.used, None);
        memory(&mut gpu, 4096, 3784, Some(306));
        assert_eq!(gpu.used, Some(6));
        memory(&mut gpu, 4096, 3784, None);
        assert_eq!((gpu.used, gpu.reserved), (Some(312), None));
    }

    #[test]
    fn one_client_per_pid_and_device_with_latest_valid_sample() {
        let proc = |pid, bytes| ProcessInfo {
            pid,
            used_gpu_memory: UsedGpuMemory::from(bytes),
            gpu_instance_id: None,
            compute_instance_id: None,
        };
        let sample = |timestamp, sm_util| ProcessUtilizationSample {
            pid: 1,
            timestamp,
            sm_util,
            mem_util: 0,
            enc_util: 0,
            dec_util: 0,
        };
        let mut a = Gpu::default();
        let mut b = Gpu {
            shared: true,
            ..Gpu::default()
        };
        merge(&mut a, vec![proc(1, 300), proc(2, u64::MAX)]);
        merge(&mut a, vec![proc(1, 300)]);
        merge(&mut b, vec![proc(1, 0)]);
        let latest = update_load(
            &mut a,
            12,
            vec![sample(23, 42), sample(21, 25), sample(24, 101)],
        );
        assert_eq!(latest, 24);
        assert_eq!(a.clients[&1].load, Some(42.0));
        assert_eq!(a.clients[&1].memory, Some(300));
        assert_eq!(a.clients[&2].memory, None);
        assert_eq!(b.clients[&1].memory, None);
        assert_eq!(b.clients[&1].load, None);
    }
}
