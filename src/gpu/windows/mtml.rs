use super::{Adapters, LUID, MooreThreads, pci_address, query_adapter};
use libloading::os::windows::{
    LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32, Library,
};
use std::{ffi::OsString, os::windows::ffi::OsStringExt, path::PathBuf};
use windows::Wdk::Graphics::Direct3D::{
    D3DDDI_QUERYREGISTRY_DRIVERSTOREPATH, D3DDDI_QUERYREGISTRY_INFO,
    D3DDDI_QUERYREGISTRY_STATUS_SUCCESS, D3DKMT_PNP_KEY_HARDWARE,
    D3DKMT_QUERY_PHYSICAL_ADAPTER_PNP_KEY, KMTQAITYPE_PHYSICALADAPTERPNPKEY,
    KMTQAITYPE_QUERYREGISTRY,
};
use windows::Win32::{
    Devices::DeviceAndDriverInstallation::{
        CM_DRP_DEVICE_POWER_DATA, CM_Get_DevNode_Registry_PropertyW, CM_LOCATE_DEVNODE_NORMAL,
        CM_Locate_DevNodeW, CR_SUCCESS,
    },
    System::{
        Power::{CM_POWER_DATA, PowerDeviceD1, PowerDeviceD2, PowerDeviceD3},
        SystemInformation::GetSystemDirectoryW,
    },
};
use windows::core::{PCWSTR, PWSTR};

pub(super) fn update(driver: &mut MooreThreads, adapters: &mut Adapters, cards: &mut Vec<LUID>) {
    if driver.unavailable() {
        return;
    }
    let count = cards.len();
    cards.retain(|&luid| sleeping(luid) != Some(true));
    let Some(session) = driver.session(!cards.is_empty(), || open(cards)) else {
        return;
    };
    for &luid in cards.iter() {
        if let Some(id) = pci_address(luid)
            && let Some(card) = adapters.get_mut(&(luid.HighPart as u32, luid.LowPart))
        {
            card.id = id;
            session.update(card, count != cards.len());
        }
    }
}

fn sleeping(luid: LUID) -> Option<bool> {
    let mut key = [0u16; 512];
    let mut len = key.len() as u32;
    let mut query = D3DKMT_QUERY_PHYSICAL_ADAPTER_PNP_KEY {
        PnPKeyType: D3DKMT_PNP_KEY_HARDWARE,
        pDest: PWSTR(key.as_mut_ptr()),
        pCchDest: &mut len,
        ..Default::default()
    };
    unsafe { query_adapter(luid, KMTQAITYPE_PHYSICALADAPTERPNPKEY, &mut query) }?;
    let key = key.get(..len as usize)?;
    let prefix = b"PCI\\".map(u16::from);
    let id = key.windows(prefix.len()).position(|s| s == prefix)?;
    if key.last() != Some(&0) {
        return None;
    }
    let mut node = 0;
    let mut data = CM_POWER_DATA::default();
    let mut size = size_of::<CM_POWER_DATA>() as u32;
    unsafe {
        if CM_Locate_DevNodeW(
            &mut node,
            PCWSTR(key[id..].as_ptr()),
            CM_LOCATE_DEVNODE_NORMAL,
        ) != CR_SUCCESS
            || CM_Get_DevNode_Registry_PropertyW(
                node,
                CM_DRP_DEVICE_POWER_DATA,
                None,
                Some((&raw mut data).cast()),
                &mut size,
                0,
            ) != CR_SUCCESS
        {
            return None;
        }
    }
    Some([PowerDeviceD1, PowerDeviceD2, PowerDeviceD3].contains(&data.PD_MostRecentPowerState))
}

fn open(cards: &[LUID]) -> Option<libloading::Library> {
    let mut system = [0; 260];
    let len = unsafe { GetSystemDirectoryW(Some(&mut system)) } as usize;
    if len == 0 || len >= system.len() {
        return None;
    }
    let system = PathBuf::from(OsString::from_wide(&system[..len]));
    let repository = system.join(r"DriverStore\FileRepository");
    let installed = cards
        .iter()
        .filter_map(|&luid| driver_store(luid))
        .filter(|dir| {
            dir.parent()
                .is_some_and(|p| p.as_os_str().eq_ignore_ascii_case(&repository))
        });
    // Restrict dependencies as well as mtml.dll itself to driver and system files.
    std::iter::once(system)
        .chain(installed)
        .find_map(|dir| unsafe {
            Library::load_with_flags(
                dir.join("mtml.dll"),
                LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32,
            )
            .ok()
            .map(Into::into)
        })
}

fn driver_store(luid: LUID) -> Option<PathBuf> {
    // OutputString is a variable-length UTF-16 array at the end of the query.
    #[repr(C)]
    struct StorePath {
        info: D3DDDI_QUERYREGISTRY_INFO,
        extra: [u16; 512],
    }
    let mut path = StorePath {
        info: D3DDDI_QUERYREGISTRY_INFO {
            QueryType: D3DDDI_QUERYREGISTRY_DRIVERSTOREPATH,
            ..Default::default()
        },
        extra: [0; 512],
    };
    unsafe { query_adapter(luid, KMTQAITYPE_QUERYREGISTRY, &mut path) }?;
    let n = path.info.OutputValueSize as usize;
    if path.info.Status != D3DDDI_QUERYREGISTRY_STATUS_SUCCESS
        || n > size_of_val(&path.extra)
        || !n.is_multiple_of(2)
    {
        return None;
    }
    let offset = std::mem::offset_of!(D3DDDI_QUERYREGISTRY_INFO, Anonymous);
    let wide = unsafe {
        std::slice::from_raw_parts((&raw const path).byte_add(offset).cast::<u16>(), n / 2)
    };
    Some(OsString::from_wide(wide.strip_suffix(&[0])?).into())
}
