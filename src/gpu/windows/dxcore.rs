use std::ffi::c_void;
use windows::Win32::{
    Foundation::{HMODULE, LUID},
    Graphics::DXCore::{IDXCoreAdapter, IDXCoreAdapterFactory, IsIntegrated},
    System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW},
};
use windows::core::{GUID, HRESULT, Interface, Owned, s, w};

pub(super) struct DxCore {
    // Field order keeps the module loaded until the COM interface is released.
    factory: IDXCoreAdapterFactory,
    _library: Owned<HMODULE>,
}

impl DxCore {
    pub(super) fn open() -> Option<Self> {
        // DXCore ships with Windows 10 2004 and later. Use the SDK factory ABI
        // dynamically so older systems can still load mintop and use DXGI.
        type Create = unsafe extern "system" fn(*const GUID, *mut *mut c_void) -> HRESULT;
        unsafe {
            let library = Owned::new(
                LoadLibraryExW(w!("dxcore.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?,
            );
            let symbol = GetProcAddress(*library, s!("DXCoreCreateAdapterFactory"))?;
            let create: Create = std::mem::transmute(symbol);
            let mut ptr = std::ptr::null_mut();
            create(&IDXCoreAdapterFactory::IID, &mut ptr).ok().ok()?;
            if ptr.is_null() {
                return None;
            }
            Some(Self {
                factory: IDXCoreAdapterFactory::from_raw(ptr),
                _library: library,
            })
        }
    }

    pub(super) fn integrated(&self, luid: LUID) -> Option<bool> {
        // IsIntegrated is a C++ bool. Let the API validate the buffer size.
        let mut value = 0u8;
        unsafe {
            let adapter = self
                .factory
                .GetAdapterByLuid::<IDXCoreAdapter>(&luid)
                .ok()?;
            adapter
                .GetProperty(IsIntegrated, size_of::<u8>(), (&raw mut value).cast())
                .ok()?;
        }
        Some(value != 0)
    }
}
