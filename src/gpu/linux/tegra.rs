use super::{Gpu, entries, file_name, number, read, sleeping};
use std::collections::BTreeMap;
use std::path::Path;

fn gpu_name(name: &str) -> bool {
    name == "gpu.0"
        || matches!(
            name.rsplit('.').next(),
            Some("gpu" | "gk20a" | "gm20b" | "gp10b" | "gv11b" | "ga10b" | "gb10b")
        )
}

fn thermal(root: &Path) -> Option<f64> {
    entries(root.join("sys/class/thermal"))
        .filter_map(|zone| {
            let kind = read(zone.join("type")).to_ascii_lowercase();
            if kind != "gpu" && !kind.starts_with("gpu-therm") {
                return None;
            }
            number(zone.join("temp")).map(|n| n / 1000.)
        })
        .reduce(f64::max)
}

// Tegra exports a single integrated GPU through several aliases, sometimes alongside PCI GPUs.
pub(super) fn sample(root: &Path, gpus: &mut BTreeMap<String, Gpu>) {
    let tree = root.join("sys/firmware/devicetree/base");
    let tegra = read(tree.join("compatible")).contains("nvidia,tegra")
        || read(tree.join("model")).contains("Jetson")
        || read(root.join("proc/device-tree/model")).contains("Jetson")
        || root.join("etc/nv_tegra_release").exists()
        || root.join("dev/nvhost-gpu").exists();
    let mut device = None;
    let mut clock = None;
    for freq in entries(root.join("sys/class/devfreq")) {
        let path = freq.join("device");
        let name = read(path.join("of_node/name"));
        if !gpu_name(&file_name(&freq)) && !gpu_name(&name) {
            continue;
        }
        if !tegra && !read(path.join("of_node/compatible")).contains("nvidia,") {
            continue;
        }
        clock = Some(freq.join("cur_freq"));
        device = Some(path);
        break;
    }
    if tegra && !device.as_ref().is_some_and(|p| p.join("load").exists()) {
        // Some JetPack releases put the load counter outside the devfreq device.
        let platform = [
            "sys/bus/platform/devices",
            "sys/devices",
            "sys/devices/platform",
            "sys/devices/platform/host1x",
        ]
        .into_iter()
        .flat_map(|dir| entries(root.join(dir)))
        .find(|path| gpu_name(&file_name(path)) && path.join("load").exists());
        device = platform.or(device);
    }
    if tegra && clock.is_none() {
        if let Some(d) = &device {
            clock = entries(d.join("devfreq"))
                .map(|p| p.join("cur_freq"))
                .find(|p| p.exists());
        } else {
            clock = entries(root.join("sys/class/devfreq"))
                .filter(|p| file_name(p).starts_with("gpu-gpc-"))
                .map(|p| p.join("cur_freq"))
                .filter(|p| p.exists())
                .min();
        }
    }
    if device.is_none() && clock.is_none() {
        return;
    }

    let id = gpus
        .values()
        .find(|g| g.shared && g.name.starts_with("NVIDIA"))
        .map(|g| g.id.clone())
        .unwrap_or_else(|| "tegra".into());
    let gpu = gpus.entry(id.clone()).or_insert_with(|| Gpu {
        id,
        name: "NVIDIA Tegra GPU".into(),
        shared: true,
        ..Gpu::default()
    });
    super::mark_missing_clients(gpu);
    if device.as_ref().is_some_and(|d| sleeping(d)) {
        gpu.state = "Asleep".into();
        return;
    }
    gpu.temp = gpu.temp.or_else(|| thermal(root));
    gpu.clock = gpu.clock.or_else(|| number(clock?).map(|n| n / 1e6));
    gpu.load = gpu.load.or_else(|| {
        number(device?.join("load"))
            .filter(|n| *n <= 1000.)
            .map(|n| n / 10.)
    });
}
