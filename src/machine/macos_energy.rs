use objc2_core_foundation::{CFArray, CFDictionary, CFRetained, CFString, CFType};
use std::{
    ffi::c_void,
    ptr::{NonNull, null_mut},
};

type Raw = *mut c_void;
type Group = unsafe extern "C" fn(*const CFString, Raw, u64, u64, u64) -> Raw;
type Subscribe = unsafe extern "C" fn(Raw, Raw, *mut Raw, u64, Raw) -> Raw;
type Sample = unsafe extern "C" fn(Raw, Raw, Raw) -> Raw;
type Label = unsafe extern "C" fn(*const CFDictionary) -> *const CFString;
type Value = unsafe extern "C" fn(*const CFDictionary, i32) -> i64;

struct Library(Raw);
impl Drop for Library {
    fn drop(&mut self) {
        unsafe {
            libc::dlclose(self.0);
        }
    }
}

pub(super) struct Meter {
    subscription: CFRetained<CFType>,
    channels: CFRetained<CFType>,
    sample: Sample,
    name: Label,
    unit: Label,
    value: Value,
    last: Option<(usize, f64)>,
    _library: Library,
}

impl Meter {
    pub(super) fn open() -> Option<Self> {
        // IOReport is optional. Keep it loaded until the CF objects are released.
        unsafe {
            let lib = Library(
                NonNull::new(libc::dlopen(
                    c"/usr/lib/libIOReport.dylib".as_ptr(),
                    libc::RTLD_LOCAL | libc::RTLD_LAZY,
                ))?
                .as_ptr(),
            );
            macro_rules! symbol {
                ($s:expr, $t:ty) => {
                    std::mem::transmute::<NonNull<c_void>, $t>(NonNull::new(libc::dlsym(
                        lib.0,
                        $s.as_ptr(),
                    ))?)
                };
            }
            let group = symbol!(c"IOReportCopyChannelsInGroup", Group);
            let subscribe = symbol!(c"IOReportCreateSubscription", Subscribe);
            let name = CFString::from_str("Energy Model");
            let requested = owned(group(&*name, null_mut(), 0, 0, 0))?;
            let mut subscribed = null_mut();
            let subscription = owned(subscribe(
                null_mut(),
                raw(&requested),
                &mut subscribed,
                0,
                null_mut(),
            ));
            let channels = owned(subscribed);
            Some(Self {
                subscription: subscription?,
                channels: channels?,
                sample: symbol!(c"IOReportCreateSamples", Sample),
                name: symbol!(c"IOReportChannelGetChannelName", Label),
                unit: symbol!(c"IOReportChannelGetUnitLabel", Label),
                value: symbol!(c"IOReportSimpleGetIntegerValue", Value),
                last: None,
                _library: lib,
            })
        }
    }

    fn reading(&self) -> Option<(usize, f64)> {
        let mut dies = 0;
        let mut joules = 0.;
        unsafe {
            let sample = owned((self.sample)(
                raw(&self.subscription),
                raw(&self.channels),
                null_mut(),
            ))?;
            let dict = sample
                .downcast_ref::<CFDictionary>()?
                .cast_unchecked::<CFString, CFType>();
            let entries = dict.get(&CFString::from_str("IOReportChannels"))?;
            let list = entries
                .downcast_ref::<CFArray>()?
                .cast_unchecked::<CFType>();
            for i in 0..list.len() {
                let item = list.get(i)?;
                let ch = item.downcast_ref::<CFDictionary>()?;
                let Some(name) = (self.name)(ch).as_ref() else {
                    continue;
                };
                let name = name.to_string();
                if name != "CPU Energy"
                    && !(name.starts_with("DIE_") && name.ends_with("_CPU Energy"))
                {
                    continue;
                }
                let unit = (self.unit)(ch).as_ref()?.to_string();
                let scale = match unit.as_str() {
                    "mJ" => 1e-3,
                    "uJ" | "µJ" => 1e-6,
                    "nJ" => 1e-9,
                    _ => return None,
                };
                let energy = u64::try_from((self.value)(ch, 0)).ok()? as f64 * scale;
                if name == "CPU Energy" {
                    return Some((1, energy));
                }
                dies += 1;
                joules += energy;
            }
        }
        (dies > 0).then_some((dies, joules))
    }

    pub(super) fn sample(&mut self, elapsed: f64) -> Option<f64> {
        let old = self.last.take();
        let next = self.reading()?;
        self.last = Some(next);
        let (count, prev) = old?;
        (elapsed > 0. && count == next.0 && next.1 > prev).then_some((next.1 - prev) / elapsed)
    }
}

fn raw(value: &CFRetained<CFType>) -> Raw {
    CFRetained::as_ptr(value).as_ptr().cast()
}

unsafe fn owned(p: Raw) -> Option<CFRetained<CFType>> {
    Some(unsafe { CFRetained::from_raw(NonNull::new(p.cast())?) })
}
