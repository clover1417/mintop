use super::Gpu;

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
