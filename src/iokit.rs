use objc2_io_kit::{
    IOObjectConformsTo, IOObjectRelease, IORegistryEntryGetParentEntry,
    IORegistryEntryGetRegistryEntryID, io_object_t, kIOReturnSuccess, kIOServicePlane,
};

pub(crate) fn io_name(value: &std::ffi::CStr) -> [libc::c_char; 128] {
    let mut buffer = [0; 128];
    for (dest, byte) in buffer.iter_mut().zip(value.to_bytes_with_nul()) {
        *dest = *byte as libc::c_char;
    }
    buffer
}

pub(crate) struct Entry(pub(crate) io_object_t);

impl Drop for Entry {
    fn drop(&mut self) {
        IOObjectRelease(self.0);
    }
}

impl Entry {
    pub(crate) fn id(&self) -> Option<u64> {
        let mut id = 0;
        let status = unsafe { IORegistryEntryGetRegistryEntryID(self.0, &mut id) };
        (status == kIOReturnSuccess).then_some(id)
    }

    pub(crate) fn parent(&self) -> Option<Self> {
        let mut parent = 0;
        let status = unsafe {
            IORegistryEntryGetParentEntry(self.0, &mut io_name(kIOServicePlane), &mut parent)
        };
        (status == kIOReturnSuccess && parent != 0).then(|| Self(parent))
    }

    pub(crate) fn conforms_to(&self, class: &std::ffi::CStr) -> bool {
        unsafe { IOObjectConformsTo(self.0, &mut io_name(class)) }
    }
}
