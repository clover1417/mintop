mod drm;
mod tegra;

use super::{Gpu, mtml::MooreThreads, nvml::Nvidia};
pub use drm::{DrmFd, drm_fds};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

pub(crate) const DRM_ENGINE_STATUS: &str = "Busiest visible DRM engine";

fn mark_missing_clients(gpu: &mut Gpu) {
    if gpu.clients.is_empty() && gpu.client_status.is_empty() {
        gpu.client_status = "No per-process counters reported".into();
    }
}

fn read(path: impl AsRef<Path>) -> String {
    fs::read_to_string(path)
        .unwrap_or_default()
        .trim_matches(['\0', ' ', '\r', '\t', '\n'])
        .to_owned()
}

fn number(path: impl AsRef<Path>) -> Option<f64> {
    read(path)
        .parse::<f64>()
        .ok()
        .filter(|n| n.is_finite() && *n >= 0.)
}

fn entries(dir: PathBuf) -> impl Iterator<Item = PathBuf> {
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|item| item.path())
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

fn sleeping(device: &Path) -> bool {
    matches!(
        read(device.join("power/runtime_status")).as_str(),
        "suspended" | "suspending"
    )
}

fn pci_name(id: &str) -> Option<String> {
    let (vendor, device) = id.split_once(':')?;
    let db = [
        "/usr/share/hwdata/pci.ids",
        "/usr/share/misc/pci.ids",
        "/usr/share/pci.ids",
    ]
    .iter()
    .find_map(|file| fs::read_to_string(file).ok())?;
    let mut lines = db.lines();
    lines.find(|line| line.starts_with(vendor))?;
    for line in lines {
        if line.starts_with('#') || line.is_empty() {
            continue;
        }
        let suffix = line.strip_prefix('\t')?;
        if let Some(name) = suffix.strip_prefix(device) {
            let name = name.trim();
            let product = name
                .split_once('[')
                .and_then(|(_, tail)| tail.strip_suffix(']'))
                .unwrap_or(name);
            return Some(product.to_owned());
        }
    }
    None
}

fn virtual_adapter(driver: &str) -> Option<&'static str> {
    match driver {
        // The DRM node can belong to the virtio transport rather than its GPU child.
        "virtio-pci" | "virtio-mmio" | "virtio_gpu" => Some("Virtio GPU"),
        "bochs-drm" => Some("Bochs display"),
        "qxl" => Some("QXL display"),
        "vmwgfx" => Some("VMware SVGA"),
        "vboxvideo" => Some("VirtualBox display"),
        "hyperv_drm" => Some("Hyper-V display"),
        _ => None,
    }
}

fn device_name(path: &Path, driver: &str, pci: &str) -> String {
    let vendor = match driver {
        "i915" | "xe" => "Intel",
        "amdgpu" | "radeon" => "AMD",
        "nouveau" | "nvidia" => "NVIDIA",
        _ => driver,
    };
    let name = read(path.join("product_name"));
    let virtual_name = virtual_adapter(driver);
    let product = if name.is_empty() {
        pci_name(pci).unwrap_or_else(|| virtual_name.unwrap_or("GPU").into())
    } else {
        name
    };
    if virtual_name.is_some() || product.starts_with(vendor) {
        product
    } else {
        format!("{vendor} {product}")
    }
}

fn shared(driver: &str, path: &Path) -> bool {
    match driver {
        // i915 and Xe register hwmon only for discrete GPUs.
        "i915" | "xe" => !entries(path.join("hwmon")).any(|p| read(p.join("name")) == driver),
        // VDDNB and the UMA carveout control are specific to AMD APUs.
        "amdgpu" => {
            path.join("uma/carveout").exists()
                || entries(path.join("hwmon")).any(|p| read(p.join("in1_label")) == "vddnb")
        }
        "panfrost" | "panthor" | "v3d" | "vc4" | "msm" | "lima" => true,
        _ => false,
    }
}

fn sensors(gpu: &mut Gpu, path: &Path, card: &Path) {
    gpu.load = number(path.join("gpu_busy_percent")).filter(|n| *n <= 100.);
    if !gpu.shared {
        gpu.total = read(path.join("mem_info_vram_total"))
            .parse()
            .ok()
            .filter(|v| *v > 0);
        gpu.used = read(path.join("mem_info_vram_used")).parse().ok();
    }
    gpu.clock = number(card.join("gt_act_freq_mhz"))
        .or_else(|| {
            entries(path.to_owned())
                .filter(|p| file_name(p).starts_with("tile"))
                .flat_map(entries)
                .filter_map(|gt| number(gt.join("freq0/act_freq")))
                .reduce(f64::max)
        })
        .or_else(|| {
            entries(path.join("devfreq"))
                .find_map(|freq| number(freq.join("cur_freq")))
                .map(|hz| hz / 1e6)
        });
    for hw in entries(path.join("hwmon")) {
        let get = |name| number(hw.join(name));
        gpu.temp = gpu.temp.or_else(|| get("temp1_input").map(|n| n / 1000.));
        gpu.power = gpu.power.or_else(|| {
            get("power1_average")
                .or_else(|| get("power1_input"))
                .map(|n| n / 1e6)
        });
        gpu.limit = gpu.limit.or_else(|| get("power1_cap").map(|n| n / 1e6));
        gpu.clock = gpu.clock.or_else(|| get("freq1_input").map(|n| n / 1e6));
    }
}

#[derive(Default)]
struct Cards {
    gpus: BTreeMap<String, Gpu>,
    nodes: HashMap<String, String>,
    nvidia_active: Vec<String>,
    nvidia_asleep: bool,
    moore_active: Vec<String>,
    moore_asleep: bool,
}

impl Cards {
    fn discover(root: &Path, names: &mut HashMap<String, String>) -> Self {
        let mut cards = Cards::default();
        let node = |s: &str| {
            ["card", "renderD"].iter().any(|prefix| {
                s.strip_prefix(prefix)
                    .is_some_and(|suffix| suffix.parse::<u32>().is_ok())
            })
        };
        // Process card nodes before render nodes for i915's card-local clock.
        let mut paths: Vec<_> = entries(root.join("sys/class/drm"))
            .filter(|p| node(&file_name(p)))
            .collect();
        paths.sort();
        // A compute-only NVIDIA installation need not register a DRM node.
        paths.extend(
            entries(root.join("sys/bus/pci/drivers/nvidia")).filter(|p| file_name(p).contains(':')),
        );
        for path in paths {
            let name = file_name(&path);
            let is_drm = node(&name);
            let device = if is_drm {
                path.join("device")
            } else {
                path.clone()
            };
            let info = read(device.join("uevent"));
            let field = |key| info.lines().find_map(|s| s.strip_prefix(key));
            let driver = field("DRIVER=").unwrap_or_default();
            if matches!(
                driver,
                "" | "simple-framebuffer"
                    | "simpledrm"
                    | "vkms"
                    | "evdi"
                    | "tegra"
                    | "tegra-drm"
                    | "nvgpu"
            ) {
                continue;
            }
            let id = field("PCI_SLOT_NAME=")
                .map(str::to_ascii_lowercase)
                .unwrap_or_else(|| {
                    format!(
                        "{driver}:{}",
                        file_name(&device.canonicalize().unwrap_or_else(|_| path.clone()))
                    )
                });
            if is_drm {
                cards.nodes.insert(name, id.clone());
            }
            if cards.gpus.contains_key(&id) {
                continue;
            }
            let pci = field("PCI_ID=").unwrap_or_default().to_ascii_lowercase();
            let mut gpu = Gpu {
                name: names
                    .entry(format!("{id}:{pci}:{driver}"))
                    .or_insert_with(|| device_name(&device, driver, &pci))
                    .clone(),
                shared: shared(driver, &device),
                id: id.clone(),
                ..Gpu::default()
            };
            let moore = pci.starts_with("1ed5:");
            if sleeping(&device) {
                cards.moore_asleep |= moore;
                gpu.state = "Asleep".into();
                cards.nvidia_asleep |= driver == "nvidia";
            } else if driver == "nvidia" {
                cards.nvidia_active.push(id.clone());
                gpu.state = "NVML unavailable".into();
            } else {
                if moore && field("PCI_SLOT_NAME=").is_some() {
                    cards.moore_active.push(id.clone());
                }
                if virtual_adapter(driver).is_some() {
                    gpu.state = "Virtual adapter".into();
                }
                sensors(&mut gpu, &device, &path);
            }
            cards.gpus.insert(id, gpu);
        }
        cards
    }
}

#[derive(Default)]
pub struct Linux {
    nvidia: Nvidia,
    moore: MooreThreads,
    drm: drm::Drm,
    names: HashMap<String, String>,
}

impl Linux {
    pub fn sample(&mut self, fds: &[DrmFd], elapsed: f64) -> Vec<Gpu> {
        let root = Path::new("/");
        let mut cards = Cards::discover(root, &mut self.names);
        if let Some(session) = self.moore.session(!cards.moore_active.is_empty(), || {
            ["libmtml.so.2", "libmtml.so"]
                .into_iter()
                .find_map(|name| unsafe { libloading::Library::new(name).ok() })
        }) {
            for id in &cards.moore_active {
                if let Some(card) = cards.gpus.get_mut(id) {
                    session.update(card, cards.moore_asleep);
                }
            }
        }
        self.drm.update(&mut cards.gpus, &cards.nodes, fds, elapsed);
        let active = cards
            .nvidia_asleep
            .then_some(cards.nvidia_active.as_slice());
        for gpu in self.nvidia.sample(active) {
            cards.gpus.insert(gpu.id.clone(), gpu);
        }
        tegra::sample(root, &mut cards.gpus);
        cards.gpus.into_values().collect()
    }
}

#[cfg(test)]
mod tests;
