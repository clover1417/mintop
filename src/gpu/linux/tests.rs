use super::*;
use std::os::unix::fs::symlink;
use std::sync::atomic::{AtomicU32, Ordering};

pub(super) struct Fixture(pub(super) PathBuf);

impl Fixture {
    pub(super) fn new() -> Self {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "mintop-gpu-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }

    pub(super) fn write(&self, relative: &str, text: &str) {
        let file = self.0.join(relative);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }

    fn cards(&self) -> Cards {
        Cards::discover(&self.0, &mut HashMap::new())
    }

    fn tegra(&self) -> Vec<Gpu> {
        let mut gpus = BTreeMap::new();
        tegra::sample(&self.0, &mut gpus);
        gpus.into_values().collect()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn sparse_cards_and_suspended_nvidia() {
    let tree = Fixture::new();
    assert!(tree.cards().gpus.is_empty());
    for (name, slot, driver) in [
        ("card1", "0000:01:00.0", "amdgpu"),
        ("renderD141", "0000:01:00.0", "amdgpu"),
        ("card1-DP-3", "0000:03:00.0", "amdgpu"),
        ("card7", "0000:07:00.0", "nvidia"),
        ("card10", "0000:0a:00.0", "nvidia"),
    ] {
        tree.write(
            &format!("sys/class/drm/{name}/device/uevent"),
            &format!("DRIVER={driver}\nPCI_SLOT_NAME={slot}\n"),
        );
    }
    tree.write(
        "sys/class/drm/card7/device/power/runtime_status",
        "suspended",
    );
    for (file, value) in [
        ("gpu_busy_percent", "92"),
        ("mem_info_vram_used", "1024"),
        ("mem_info_vram_total", "4096"),
        ("hwmon/hwmon3/temp1_input", "75000"),
        ("hwmon/hwmon3/power1_average", "45000000"),
        ("hwmon/hwmon3/freq1_input", "1200000000"),
    ] {
        tree.write(&format!("sys/class/drm/card1/device/{file}"), value);
    }
    let cards = tree.cards();
    assert_eq!(cards.gpus.len(), 3);
    assert_eq!(cards.nodes["renderD141"], cards.nodes["card1"]);
    assert!(cards.nvidia_asleep);
    assert_eq!(cards.nvidia_active, ["0000:0a:00.0"]);
    assert_eq!(cards.gpus["0000:07:00.0"].state, "Asleep");
    let amd = &cards.gpus["0000:01:00.0"];
    assert_eq!(amd.load, Some(92.));
    assert_eq!(amd.clock, Some(1200.));
    assert_eq!(amd.temp, Some(75.));
    assert_eq!(amd.power, Some(45.));
    assert_eq!(amd.used, Some(1024));
    assert_eq!(amd.total, Some(4096));
    fs::remove_dir_all(tree.0.join("sys/class/drm/card10")).unwrap();
    assert_eq!(tree.cards().gpus.len(), 2);
}

#[test]
fn moore_threads_uses_awake_pci_slots_once_regardless_of_driver_name() {
    let tree = Fixture::new();
    for (node, slot, vendor) in [
        ("card1", "0000:0A:00.1", "1ED5"),
        ("renderD128", "0000:0A:00.1", "1ED5"),
        ("card2", "0000:02:00.0", "1ed5"),
        ("card3", "0000:03:00.0", "1234"),
    ] {
        tree.write(
            &format!("sys/class/drm/{node}/device/uevent"),
            &format!("DRIVER=mtgpu\nPCI_ID={vendor}:0100\nPCI_SLOT_NAME={slot}"),
        );
    }
    tree.write(
        "sys/class/drm/card2/device/power/runtime_status",
        "suspending",
    );
    let cards = tree.cards();
    assert_eq!(cards.gpus.len(), 3);
    assert_eq!(cards.moore_active, ["0000:0a:00.1"]);
    assert!(cards.moore_asleep);
    assert_eq!(cards.gpus["0000:02:00.0"].state, "Asleep");
    tree.write(
        "sys/class/drm/card1/device/power/runtime_status",
        "suspended",
    );
    assert!(tree.cards().moore_active.is_empty());
}

#[test]
fn missing_drm_counters_are_not_zero_clients() {
    let tree = Fixture::new();
    for (i, driver) in ["virtio-pci", "virtio-pci", "nvidia", "nvidia"]
        .iter()
        .enumerate()
    {
        tree.write(
            &format!("sys/class/drm/card{i}/device/uevent"),
            &format!("DRIVER={driver}\nPCI_SLOT_NAME=0000:0{i}:00.0"),
        );
    }
    tree.write(
        "sys/class/drm/card3/device/power/runtime_status",
        "suspended",
    );
    let mut cards = tree.cards();
    drm::Drm::default().update(&mut cards.gpus, &cards.nodes, &[], 1.);
    assert_eq!(cards.gpus.len(), 4);
    for gpu in cards.gpus.values() {
        assert_eq!(gpu.client_status, "No per-process counters reported");
    }
    let virtual_gpu = &cards.gpus["0000:00:00.0"];
    assert_eq!(virtual_gpu.name, "Virtio GPU");
    assert_eq!(virtual_gpu.state, "Virtual adapter");
    assert_eq!(cards.gpus["0000:02:00.0"].state, "NVML unavailable");
    assert_eq!(cards.gpus["0000:03:00.0"].state, "Asleep");
}

#[test]
fn jetson_sysfs_aliases_shared_memory_and_missing_counters() {
    let tree = Fixture::new();
    tree.write(
        "sys/firmware/devicetree/base/compatible",
        "nvidia,p3767\0nvidia,tegra234\0",
    );
    tree.write("sys/devices/platform/gpu.0/load", "348\n");
    tree.write("sys/devices/platform/gpu.0/of_node/name", "gpu\0");
    tree.write("sys/class/devfreq/17000000.ga10b/cur_freq", "624000000");
    symlink(
        tree.0.join("sys/devices/platform/gpu.0"),
        tree.0.join("sys/class/devfreq/17000000.ga10b/device"),
    )
    .unwrap();
    tree.write("sys/class/thermal/thermal_zone4/type", "GPU-therm");
    tree.write("sys/class/thermal/thermal_zone4/temp", "43500");
    let gpus = tree.tegra();
    assert_eq!(gpus.len(), 1);
    let g = &gpus[0];
    assert!(g.shared && g.total.is_none() && g.used.is_none());
    assert_eq!(g.load, Some(34.8));
    assert_eq!(g.clock, Some(624.));
    assert_eq!(g.temp, Some(43.5));
    for bad in ["", "-1", "NaN", "1001"] {
        tree.write("sys/devices/platform/gpu.0/load", bad);
        assert_eq!(tree.tegra()[0].load, None);
    }
}

#[test]
fn tegra_load_can_live_outside_devfreq_device() {
    let tree = Fixture::new();
    tree.write(
        "sys/firmware/devicetree/base/compatible",
        "nvidia,tegra234\0",
    );
    tree.write("sys/class/devfreq/17000000.ga10b/cur_freq", "600000000");
    tree.write("sys/devices/gpu.0/load", "999");
    let gpus = tree.tegra();
    assert_eq!(gpus.len(), 1);
    assert_eq!(gpus[0].load, Some(99.9));
    assert_eq!(gpus[0].clock, Some(600.));
}

#[test]
fn legacy_tegra_and_unrelated_arm() {
    let tree = Fixture::new();
    tree.write("sys/devices/platform/host1x/57000000.gpu/load", "0");
    tree.write(
        "sys/devices/platform/host1x/57000000.gpu/devfreq/57000000.gpu/cur_freq",
        "921600000",
    );
    assert!(tree.tegra().is_empty());
    tree.write(
        "proc/device-tree/model",
        "NVIDIA Jetson Nano Developer Kit\0",
    );
    let gpus = tree.tegra();
    assert_eq!(gpus[0].load, Some(0.));
    assert_eq!(gpus[0].clock, Some(921.6));
    tree.write(
        "sys/devices/platform/host1x/57000000.gpu/power/runtime_status",
        "suspended",
    );
    let gpus = tree.tegra();
    assert_eq!(gpus[0].state, "Asleep");
    assert!(gpus[0].load.is_none());
    assert_eq!(gpus[0].client_status, "No per-process counters reported");
}

#[test]
fn thor_supplements_shared_nvml_device_only() {
    let tree = Fixture::new();
    tree.write("sys/firmware/devicetree/base/model", "NVIDIA Jetson Thor\0");
    tree.write("sys/class/devfreq/gpu-gpc-0/cur_freq", "315000000");
    let mut cards = BTreeMap::from([
        (
            "00".into(),
            Gpu {
                id: "00".into(),
                name: "NVIDIA Thor".into(),
                shared: true,
                load: Some(15.),
                ..Gpu::default()
            },
        ),
        (
            "01".into(),
            Gpu {
                id: "01".into(),
                name: "NVIDIA Tesla".into(),
                shared: false,
                ..Gpu::default()
            },
        ),
    ]);
    tegra::sample(&tree.0, &mut cards);
    assert_eq!(cards.len(), 2);
    assert_eq!(cards["00"].load, Some(15.));
    assert_eq!(cards["00"].clock, Some(315.));
    assert_eq!(cards["01"].clock, None);
}

#[test]
fn amd_uma_and_intel_discrete_hwmon() {
    let tree = Fixture::new();
    tree.write(
        "sys/class/drm/card0/device/uevent",
        "DRIVER=amdgpu\nPCI_SLOT_NAME=0000:c1:00.0",
    );
    tree.write("sys/class/drm/card0/device/hwmon/hwmon1/in1_label", "vddnb");
    tree.write(
        "sys/class/drm/card0/device/mem_info_vram_total",
        "1073741824",
    );
    tree.write(
        "sys/class/drm/card1/device/uevent",
        "DRIVER=xe\nPCI_SLOT_NAME=0000:03:00.0",
    );
    tree.write("sys/class/drm/card1/device/hwmon/hwmon2/name", "xe");
    tree.write(
        "sys/class/drm/card1/device/tile0/gt0/freq0/act_freq",
        "1350",
    );
    let cards = tree.cards();
    assert!(cards.gpus["0000:c1:00.0"].shared);
    assert_eq!(cards.gpus["0000:c1:00.0"].total, None);
    assert!(!cards.gpus["0000:03:00.0"].shared);
    assert_eq!(cards.gpus["0000:03:00.0"].clock, Some(1350.));
}
