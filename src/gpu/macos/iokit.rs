use super::{Gpu, adapter};
use crate::iokit::Entry;
use objc2_core_foundation::{
    CFData, CFDictionary, CFNumber, CFRetained, CFString, CFType, kCFAllocatorDefault,
};
use objc2_io_kit::{
    IOIteratorNext, IORegistryEntryCreateCFProperty, IOServiceGetMatchingServices,
    IOServiceMatching, kIOReturnSuccess,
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
pub struct Native;

impl Native {
    pub fn sample(&mut self) -> Vec<Gpu> {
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
        std::iter::from_fn(|| {
            let entry = IOIteratorNext(iterator.0);
            (entry != 0).then(|| Entry(entry))
        })
        .filter_map(|entry| entry.read())
        .collect()
    }
}
