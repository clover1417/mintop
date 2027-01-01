use super::Gpu;
use std::collections::HashMap;

#[derive(Default)]
struct Times(HashMap<(u64, u64, u32, u64), u64>);

impl Times {
    fn record(
        &mut self,
        previous: &Self,
        gpu: &mut Gpu,
        key: (u64, u64, u32, u64),
        time: u64,
        elapsed: f64,
    ) {
        let (_, _, pid, start) = key;
        if start == 0 || self.0.insert(key, time).is_some() {
            return;
        }
        let client = gpu.clients.entry(pid).or_default();
        gpu.client_status.clear();
        if elapsed > 0.
            && let Some(delta) = previous.0.get(&key).and_then(|old| time.checked_sub(*old))
        {
            let pct = delta as f64 / (elapsed * 10_000_000.);
            client.load = Some((client.load.unwrap_or_default() + pct).min(100.));
        }
    }
}

// mach/task_info.h: revision 3 ends at the 21st ledger. Counts use 32-bit words.
fn footprint(info: &[i64; 42], count: u32) -> (Option<u64>, Option<u64>) {
    let read = |i: usize| {
        (count as usize >= (i + 1) * 2)
            .then(|| u64::try_from(info[i]).ok())
            .flatten()
    };
    let graphics = read(34).zip(read(35)).and_then(|(a, b)| a.checked_add(b));
    (read(18), graphics)
}

#[cfg(target_os = "macos")]
pub(crate) fn memory(pid: u32) -> (Option<u64>, Option<u64>) {
    unsafe extern "C" {
        static mach_task_self_: u32;
        fn task_name_for_pid(task: u32, pid: i32, port: *mut u32) -> i32;
        fn mach_port_deallocate(task: u32, port: u32) -> i32;
    }
    let mut port = 0;
    let mut info = [0i64; 42];
    let mut count = 84;
    // task_name_for_pid returns a send right, including for our own task.
    unsafe {
        let task = mach_task_self_;
        if task_name_for_pid(task, pid as i32, &mut port) == 0 && port != 0 {
            let status = libc::task_info(port, 22, info.as_mut_ptr().cast(), &mut count);
            mach_port_deallocate(task, port);
            if status == 0
                && count <= 84
                && let (Some(phys), graphics) = footprint(&info, count)
            {
                return (Some(phys), graphics);
            }
        }
        let mut usage = std::mem::MaybeUninit::<libc::rusage_info_v0>::uninit();
        if libc::proc_pid_rusage(pid as i32, libc::RUSAGE_INFO_V0, usage.as_mut_ptr().cast()) == 0 {
            return (Some(usage.assume_init().ri_phys_footprint), None);
        }
    }
    (None, None)
}

#[cfg(target_os = "macos")]
mod iokit;
#[cfg(target_os = "macos")]
pub use iokit::Native;

fn adapter(
    registry_id: u64,
    model: Option<String>,
    vendor: Option<u32>,
    apple_soc: bool,
    counter: impl Fn(&str) -> Option<f64>,
) -> Gpu {
    let brand = match vendor {
        Some(0x106b) => "Apple",
        Some(0x8086) => "Intel",
        Some(0x1002) => "AMD",
        Some(0x10de) => "NVIDIA",
        _ if apple_soc => "Apple",
        _ => "Mac",
    };
    let name = model.unwrap_or_else(|| format!("{brand} GPU"));
    let bytes = |key| {
        counter(key)
            .filter(|&v| v >= 0.0 && v < u64::MAX as f64)
            .map(|v| v as u64)
    };
    let free = bytes("vramFreeBytes");
    let used = bytes("vramUsedBytes");
    let shared = apple_soc
        || brand == "Apple"
        || name.starts_with("Apple ")
        || ((brand == "Intel" || name.starts_with("Intel"))
            && free.unwrap_or_default() == 0
            && used.unwrap_or_default() == 0);
    let mut gpu = Gpu {
        id: format!("ioreg:{registry_id:x}"),
        name,
        load: ["Device Utilization %", "Device Utilization"]
            .into_iter()
            .find_map(|key| counter(key).filter(|v| (0.0..=100.0).contains(v))),
        shared,
        client_status: "Per-process GPU counters unavailable".into(),
        ..Gpu::default()
    };
    if !shared {
        gpu.used = used;
        gpu.total = used
            .zip(free)
            .and_then(|(u, f)| u.checked_add(f))
            .filter(|v| *v > 0);
    }
    gpu
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "checks live task ports and a Metal allocation"]
    fn metal_footprint() {
        use objc2::{msg_send, rc::Retained, runtime::AnyObject};
        use std::process::Command;
        #[link(name = "Metal", kind = "framework")]
        unsafe extern "C" {
            fn MTLCreateSystemDefaultDevice() -> *mut AnyObject;
        }
        let mut idle = Command::new("/bin/sleep").arg("15").spawn().unwrap();
        let start = std::time::Instant::now();
        let idle_memory = memory(idle.id());
        eprintln!("one name-port memory reading: {:?}", start.elapsed());
        let _ = idle.kill();
        idle.wait().unwrap();
        assert!(idle_memory.0.is_some());
        assert_eq!(idle_memory.1, Some(0));
        const N: usize = 16 << 20;
        // Use shared storage and touch every page before sampling the ledger.
        unsafe {
            let Some(device) = Retained::from_raw(MTLCreateSystemDefaultDevice()) else {
                crate::skipped("Metal allocation: no Metal device");
                return;
            };
            let buffer: Option<Retained<AnyObject>> =
                msg_send![&*device, newBufferWithLength: N, options: 0usize];
            let Some(buffer) = buffer else {
                crate::skipped("Metal allocation: device cannot create a shared buffer");
                return;
            };
            let data: *mut std::ffi::c_void = msg_send![&*buffer, contents];
            assert!(!data.is_null());
            data.write_bytes(1, N);
            let used = memory(std::process::id()).1.expect("graphics footprint");
            assert!(used >= N as u64, "Metal reported {used} bytes");
        }
    }

    #[test]
    fn ledger_counts_and_client_lifetimes() {
        let mut data = [0i64; 42];
        data[18] = 123;
        assert_eq!(footprint(&data, 71), (Some(123), None));
        assert_eq!(footprint(&data, 72), (Some(123), Some(0)));
        data[34] = 100;
        data[35] = 22;
        assert_eq!(footprint(&data, 84).1, Some(122));
        data[34] = -1;
        assert_eq!(footprint(&data, 84).1, None);
        let mut prev = Times::default();
        let mut next = Times::default();
        let mut gpu = Gpu::default();
        for client in 1..=5 {
            prev.record(&Times::default(), &mut gpu, (1, client, 9, 7), 100, 0.);
        }
        assert_eq!(gpu.clients[&9].load, None);
        for id in [1, 2] {
            next.record(&prev, &mut gpu, (1, id, 9, 7), 100_000_100, 1.);
        }
        for key in [(1, 3, 9, 7), (2, 4, 9, 7), (1, 5, 9, 8)] {
            next.record(&prev, &mut gpu, key, 50, 1.);
        }
        assert_eq!(gpu.clients[&9].load, Some(20.));
        let mut returned = Gpu::default();
        Times::default().record(&next, &mut returned, (1, 4, 9, 7), 400, 1.);
        assert_eq!(returned.clients[&9].load, None);
    }

    #[test]
    fn same_model_without_pci_metadata_stays_distinct() {
        let mac = |id| {
            adapter(id, Some("AMD Radeon".into()), None, false, |k| match k {
                "vramFreeBytes" => Some(1024.),
                "vramUsedBytes" => Some(512.),
                "Device Utilization %" => Some(37.),
                _ => None,
            })
        };
        let (a, b) = (mac(44), mac(98));
        assert_ne!(a.id, b.id);
        assert_eq!(
            (a.load, a.used, a.total),
            (Some(37.), Some(512), Some(1536))
        );
    }

    #[test]
    fn intel_with_empty_vram_fields_is_shared() {
        for field in ["vramFreeBytes", "vramUsedBytes", "both"] {
            let intel = adapter(52, None, Some(0x8086), false, |key| {
                (key == field || field == "both" && key.starts_with("vram")).then_some(0.)
            });
            assert!(intel.shared, "{field}");
            assert_eq!((intel.used, intel.total), (None, None));
        }
        let full = adapter(52, None, Some(0x8086), false, |key| match key {
            "vramFreeBytes" => Some(0.),
            "vramUsedBytes" => Some(1024.),
            _ => None,
        });
        assert!(!full.shared);
        assert_eq!((full.used, full.total), (Some(1024), Some(1024)));
    }

    #[test]
    fn apple_and_intel_shared_memory_stays_separate() {
        let apple = adapter(97, None, None, true, |k| match k {
            "Device Utilization %" => Some(107.),
            "Device Utilization" => Some(27.),
            "vramFreeBytes" | "vramUsedBytes" => Some(256.),
            _ => None,
        });
        assert_eq!(apple.name, "Apple GPU");
        assert!(apple.shared);
        assert_eq!(
            (apple.load, apple.used, apple.total),
            (Some(27.), None, None)
        );
        let intel = adapter(52, None, Some(0x8086), false, |_| None);
        assert!(intel.shared);
        assert_eq!(intel.load, None);
    }
}
