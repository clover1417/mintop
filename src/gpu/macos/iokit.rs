use super::{Gpu, adapter};
use crate::iokit::Entry;
use objc2_core_foundation::{
    CFArray, CFData, CFDictionary, CFNumber, CFRetained, CFString, CFType, kCFAllocatorDefault,
};
use objc2_io_kit::{
    IOIteratorNext, IORegistryEntryCreateCFProperties, IORegistryEntryCreateCFProperty,
    IORegistryEntryGetChildIterator, IOServiceGetMatchingServices, IOServiceMatching,
    kIOReturnSuccess, kIOServicePlane,
};

impl Entry {
    fn get(&self, key: &str) -> Option<CFRetained<CFType>> {
        // IOKit returns a retained snapshot, independent of the registry handle.
        unsafe {
            IORegistryEntryCreateCFProperty(
                self.0,
                Some(&CFString::from_str(key)),
                kCFAllocatorDefault,
                0,
            )
        }
    }

    fn model(&self) -> Option<String> {
        let value = self.get("model")?;
        let name = match value.downcast_ref::<CFString>() {
            Some(name) => name.to_string(),
            None => String::from_utf8_lossy(&value.downcast_ref::<CFData>()?.to_vec()).into_owned(),
        };
        let clean = name.trim_matches(char::is_control).trim();
        (!clean.is_empty()).then(|| clean.replace(char::is_control, " "))
    }

    fn vendor(&self) -> Option<u32> {
        let value = self.get("vendor-id")?;
        if let Some(number) = value.downcast_ref::<CFNumber>() {
            return u32::try_from(number.as_i64()?).ok();
        }
        let data = value.downcast_ref::<CFData>()?.to_vec();
        Some(u32::from_le_bytes(data.get(..4)?.try_into().ok()?))
    }

    fn usage(&self) -> Option<(u32, u64)> {
        let mut ptr = std::ptr::null_mut();
        // Dynamic client statistics are generated when serializing the registry table.
        let props = unsafe {
            if IORegistryEntryCreateCFProperties(self.0, &mut ptr, None, 0) != kIOReturnSuccess {
                return None;
            }
            let table = CFRetained::from_raw(std::ptr::NonNull::new(ptr)?);
            CFRetained::cast_unchecked::<CFDictionary<CFString, CFType>>(table)
        };
        let creator = props.get(&CFString::from_str("IOUserClientCreator"))?;
        let creator = creator.downcast_ref::<CFString>()?.to_string();
        let pid = creator
            .strip_prefix("pid ")?
            .split_once(',')?
            .0
            .parse()
            .ok()?;
        let array = props.get(&CFString::from_str("AppUsage"))?;
        let queues = unsafe { array.downcast_ref::<CFArray>()?.cast_unchecked::<CFType>() };
        let mut ns = None;
        let key = CFString::from_str("accumulatedGPUTime");
        for i in 0..queues.len() {
            let item = queues.get(i)?;
            let values = unsafe {
                item.downcast_ref::<CFDictionary>()?
                    .cast_unchecked::<CFString, CFType>()
            };
            if let Some(time) = values.get(&key) {
                let time = u64::try_from(time.downcast_ref::<CFNumber>()?.as_i64()?).ok()?;
                ns = Some(time.checked_add(ns.unwrap_or_default())?);
            }
        }
        Some((pid, ns?))
    }

    fn children(&self) -> Option<Entry> {
        let mut iter = 0;
        let status = unsafe {
            IORegistryEntryGetChildIterator(
                self.0,
                &mut crate::iokit::io_name(kIOServicePlane),
                &mut iter,
            )
        };
        (status == kIOReturnSuccess && iter != 0).then(|| Entry(iter))
    }

    fn read(&self) -> Option<Gpu> {
        let id = self.id()?;
        let parent = self.parent();
        let apple = parent
            .as_ref()
            .is_some_and(|device| device.conforms_to(c"AppleARMIODevice"));
        let model = self.model().or_else(|| parent.as_ref()?.model());
        let vendor = self.vendor().or_else(|| parent.as_ref()?.vendor());
        let properties = self.get("PerformanceStatistics");
        let stats = properties
            .as_ref()
            .and_then(|prop| prop.downcast_ref::<CFDictionary>());
        Some(adapter(id, model, vendor, apple, |key| {
            // OSDictionary keys are strings. Driver values can be heterogeneous.
            let dict = unsafe { stats?.cast_unchecked::<CFString, CFType>() };
            dict.get(&CFString::from_str(key))?
                .downcast_ref::<CFNumber>()?
                .as_f64()
        }))
    }
}

#[derive(Default)]
pub struct Native(super::Times);

impl Native {
    pub fn sample(&mut self, tasks: &[crate::model::Process], elapsed: f64) -> Vec<Gpu> {
        let previous = std::mem::take(&mut self.0);
        let starts = tasks
            .iter()
            .map(|p| (p.pid, p.start))
            .collect::<std::collections::HashMap<_, _>>();
        let Some(matching) = (unsafe { IOServiceMatching(c"IOAccelerator".as_ptr()) }) else {
            return vec![];
        };
        let mut iterator = 0;
        // The default Mach port works across macOS versions. Matching consumes a reference.
        let status = unsafe {
            IOServiceGetMatchingServices(
                libc::MACH_PORT_NULL as _,
                Some(CFRetained::from(&matching)),
                &mut iterator,
            )
        };
        if status != kIOReturnSuccess || iterator == 0 {
            return vec![];
        }
        let iterator = Entry(iterator);
        let mut devices: Vec<_> = std::iter::from_fn(|| {
            let entry = IOIteratorNext(iterator.0);
            (entry != 0).then(|| Entry(entry))
        })
        .filter_map(|entry| {
            let mut gpu = entry.read()?;
            if let Some(iter) = entry.children() {
                let id = entry.id()?;
                loop {
                    let handle = IOIteratorNext(iter.0);
                    if handle == 0 {
                        break;
                    }
                    let child = Entry(handle);
                    if let Some((pid, time)) = child.usage()
                        && let Some(client) = child.id()
                        && let Some(&start) = starts.get(&pid)
                    {
                        self.0
                            .record(&previous, &mut gpu, (id, client, pid, start), time, elapsed);
                    }
                }
            }
            Some(gpu)
        })
        .collect();
        // The graphics ledger is task-wide. Charge it once, never to dedicated VRAM.
        if let Some(gpu) = devices.iter_mut().find(|g| g.shared) {
            gpu.shared_counters = true;
            for p in tasks {
                if let Some(bytes) = p.graphics {
                    gpu.shared_bytes.insert(p.pid, bytes);
                }
                if p.graphics.is_some_and(|n| n > 0) {
                    gpu.clients.entry(p.pid).or_default();
                    gpu.client_status.clear();
                }
            }
        }
        devices
    }
}
