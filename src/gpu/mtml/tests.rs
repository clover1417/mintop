use super::*;
use std::cell::Cell;

thread_local! {
    static FREED: Cell<u32> = const { Cell::new(0) };
    static PROBED: Cell<u32> = const { Cell::new(0) };
}

unsafe extern "system" fn init(out: *mut Handle) -> u32 {
    unsafe { *out = ptr::without_provenance_mut(3) };
    0
}

unsafe extern "system" fn free(_: Handle) -> u32 {
    FREED.set(FREED.get() + 1);
    0
}

unsafe extern "system" fn by_pci(_: Handle, address: *const c_char, out: *mut Handle) -> u32 {
    PROBED.set(PROBED.get() + 1);
    let id = match unsafe { CStr::from_ptr(address) }.to_bytes() {
        b"0000:0a:00.1" => 1,
        b"0000:02:00.0" => 2,
        _ => return 1,
    };
    unsafe { *out = ptr::without_provenance_mut(id) };
    0
}

unsafe extern "system" fn by_index(_: Handle, i: u32, out: *mut Handle) -> u32 {
    PROBED.set(PROBED.get() + 1);
    unsafe { *out = ptr::without_provenance_mut(2 - i as usize) };
    0
}

unsafe extern "system" fn pci(handle: Handle, info: *mut PciInfo) -> u32 {
    let address = if handle.addr() == 1 {
        b"00000000:0A:00.1"
    } else {
        b"00000000:02:00.0"
    };
    unsafe {
        (*info)
            .sbdf
            .as_mut_ptr()
            .copy_from_nonoverlapping(address.as_ptr(), address.len())
    };
    0
}

unsafe extern "system" fn name(_: Handle, out: *mut c_char, len: u32) -> u32 {
    if len != 32 {
        return 1;
    }
    let name = c"MTT S80".to_bytes_with_nul();
    unsafe {
        out.cast::<u8>()
            .copy_from_nonoverlapping(name.as_ptr(), name.len())
    };
    0
}

unsafe extern "system" fn child(handle: Handle, out: *mut Handle) -> u32 {
    unsafe { *out = handle };
    0
}

unsafe extern "system" fn value<const N: u32>(_: Handle, out: *mut u32) -> u32 {
    unsafe { *out = N };
    0
}

unsafe extern "system" fn bytes<const N: u64>(_: Handle, out: *mut u64) -> u32 {
    unsafe { *out = N };
    0
}

unsafe extern "system" fn load(handle: Handle, out: *mut u32) -> u32 {
    unsafe { *out = 25 * handle.addr() as u32 };
    0
}

unsafe extern "system" fn codec<const ENC: u32>(_: Handle, out: *mut CodecUtil) -> u32 {
    unsafe {
        (*out).utilization = 90;
        (*out).period = 1000;
        (*out).encode = ENC;
        (*out).decode = 37;
    }
    0
}

unsafe extern "system" fn error<T>(_: Handle, _: *mut T) -> u32 {
    1
}

fn api() -> Api {
    Api {
        init,
        shutdown: free,
        free_device: free,
        by_pci: Some(by_pci),
        count: Some(value::<2>),
        by_index: Some(by_index),
        pci: Some(pci),
        name: Some(name),
        power: Some(value::<141_750>),
        gpu: Some(child),
        free_gpu: Some(free),
        load: Some(load),
        temp: Some(value::<65>),
        clock: Some(value::<1800>),
        memory: Some(child),
        free_memory: Some(free),
        total: Some(bytes::<{ 16 << 30 }>),
        used: Some(bytes::<{ 5 << 30 }>),
        memory_clock: Some(value::<1400>),
        vpu: Some(child),
        free_vpu: Some(free),
        video_clock: Some(value::<720>),
        codec: Some(codec::<12>),
    }
}

fn card(id: &str) -> Gpu {
    Gpu {
        id: id.into(),
        name: "Kernel name".into(),
        ..Gpu::default()
    }
}

#[test]
fn only_updates_matching_cards_and_releases_handles() {
    FREED.set(0);
    let driver = Session::new(api()).unwrap();
    let mut first = card("0000:0a:00.1");
    let mut second = card("0000:02:00.0");
    let mut other = card("0000:03:00.0");
    first.clients.entry(17).or_default().memory = Some(1024);
    driver.update(&mut second, false);
    driver.update(&mut first, false);
    driver.update(&mut other, false);
    assert_eq!(other, card("0000:03:00.0"));
    assert_eq!(first.clients[&17].memory, Some(1024));
    assert_eq!(first.name, "MTT S80");
    assert_eq!((first.load, second.load), (Some(25.), Some(50.)));
    assert_eq!((first.temp, first.power), (Some(65.), Some(141.75)));
    assert_eq!((first.total, first.used), (Some(16 << 30), Some(5 << 30)));
    assert_eq!(
        (first.clock, first.memory_clock, first.video_clock),
        (Some(1800.), Some(1400.), Some(720.))
    );
    assert_eq!((first.encoder, first.decoder), (Some(12.), Some(37.)));
    assert_eq!(FREED.get(), 8);
    drop(driver);
    assert_eq!(FREED.get(), 9);
}

#[test]
fn old_library_matches_by_pci_not_enumeration_order() {
    assert_eq!(size_of::<PciInfo>(), 104);
    assert_eq!(size_of::<CodecUtil>(), 24);
    let driver = Session::new(Api {
        by_pci: None,
        ..api()
    })
    .unwrap();
    let mut first = card("0000:0a:00.1");
    PROBED.set(0);
    driver.update(&mut first, true);
    assert_eq!(PROBED.get(), 0);
    driver.update(&mut first, false);
    assert_eq!(PROBED.get(), 2);
    assert_eq!(first.load, Some(25.));
    let mut missing = card("0000:07:00.0");
    driver.update(&mut missing, false);
    assert_eq!(missing, card("0000:07:00.0"));
    let driver = Session::new(api()).unwrap();
    PROBED.set(0);
    driver.update(&mut first, true);
    assert_eq!(PROBED.get(), 1);
}

#[test]
fn optional_symbols_and_errors_are_local_to_the_reading() {
    let driver = Session::new(Api {
        power: Some(error),
        temp: None,
        load: Some(value::<0>),
        total: Some(error),
        used: Some(bytes::<0>),
        name: None,
        codec: Some(error),
        ..api()
    })
    .unwrap();
    let mut gpu = card("0000:02:00.0");
    driver.update(&mut gpu, false);
    assert_eq!(gpu.name, "Kernel name");
    assert_eq!((gpu.load, gpu.clock), (Some(0.), Some(1800.)));
    assert_eq!((gpu.temp, gpu.power), (None, None));
    assert_eq!((gpu.total, gpu.used), (None, Some(0)));
    assert_eq!((gpu.encoder, gpu.decoder), (None, None));
    assert_eq!(gpu.video_clock, Some(720.));
}

#[test]
fn failed_subsystems_preserve_independent_os_readings() {
    let driver = Session::new(Api {
        gpu: Some(error),
        free_memory: None,
        vpu: None,
        ..api()
    })
    .unwrap();
    let mut gpu = card("0000:02:00.0");
    gpu.load = Some(45.);
    gpu.encoder = Some(40.);
    gpu.total = Some(4 << 30);
    driver.update(&mut gpu, false);
    assert_eq!(gpu.power, Some(141.75));
    assert_eq!((gpu.load, gpu.temp), (Some(45.), None));
    assert_eq!((gpu.encoder, gpu.decoder), (Some(40.), None));
    assert_eq!((gpu.total, gpu.used), (Some(4 << 30), None));

    gpu.shared = true;
    gpu.total = None;
    Session::new(api()).unwrap().update(&mut gpu, false);
    assert_eq!((gpu.total, gpu.used), (None, None));
}

#[test]
fn invalid_values_are_neither_clamped_nor_reported_as_zero() {
    let driver = Session::new(Api {
        power: Some(value::<{ u32::MAX }>),
        temp: Some(value::<9000>),
        load: Some(value::<101>),
        clock: Some(value::<{ u32::MAX }>),
        total: Some(bytes::<0>),
        used: Some(bytes::<{ u64::MAX }>),
        codec: Some(codec::<101>),
        ..api()
    })
    .unwrap();
    let mut gpu = card("0000:02:00.0");
    driver.update(&mut gpu, false);
    assert_eq!(
        (gpu.power, gpu.temp, gpu.load, gpu.clock),
        (None, None, None, None)
    );
    assert_eq!((gpu.total, gpu.used), (None, None));
    assert_eq!((gpu.encoder, gpu.decoder), (None, Some(37.)));

    let driver = Session::new(Api {
        total: Some(bytes::<1024>),
        ..api()
    })
    .unwrap();
    driver.update(&mut gpu, false);
    assert_eq!((gpu.total, gpu.used), (Some(1024), None));
}

#[test]
fn invalid_handles_names_and_counts_are_rejected() {
    unsafe extern "system" fn no_handle(_: *mut Handle) -> u32 {
        0
    }
    assert!(
        Session::new(Api {
            init: no_handle,
            ..api()
        })
        .is_none()
    );
    assert_eq!(text(&[b'x'; 32]), None);
    assert_eq!(text(&[0xff, 0]), None);
    let driver = Session::new(Api {
        by_pci: None,
        count: Some(value::<{ u32::MAX }>),
        ..api()
    })
    .unwrap();
    PROBED.set(0);
    driver.update(&mut card("0000:02:00.0"), false);
    assert_eq!(PROBED.get(), 0);
}

#[test]
fn absent_driver_is_not_probed_each_tick() {
    let mut moore = MooreThreads::default();
    let mut calls = 0;
    assert!(moore.session(false, || panic!("no active card")).is_none());
    for active in [true, true, false, true] {
        assert!(
            moore
                .session(active, || {
                    calls += 1;
                    None
                })
                .is_none()
        );
    }
    assert_eq!(calls, 1);
}
