use super::{Gpu, read};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

pub struct DrmFd {
    pid: u32,
    node: String,
    info: PathBuf,
}

pub fn drm_fds(pids: &[u32], mut other: impl FnMut(u32, &Path)) -> Vec<DrmFd> {
    let mut fds = Vec::new();
    for &pid in pids {
        let Ok(dir) = fs::read_dir(format!("/proc/{pid}/fd")) else {
            continue;
        };
        for file in dir.flatten() {
            let Ok(target) = fs::read_link(file.path()) else {
                continue;
            };
            if let Ok(node) = target.strip_prefix("/dev/dri") {
                fds.push(DrmFd {
                    pid,
                    node: node.to_string_lossy().into_owned(),
                    info: Path::new(&format!("/proc/{pid}/fdinfo")).join(file.file_name()),
                });
            } else {
                other(pid, &target);
            }
        }
    }
    fds
}

type Engines = HashMap<String, f64>;
type Counters = HashMap<String, u64>;

#[derive(Default)]
pub(super) struct Drm {
    prev: HashMap<(String, u64), Counters>,
}

#[derive(Default)]
struct Account {
    per_pid: HashMap<u32, Engines>,
    total: Engines,
}

fn busiest(engines: &Engines) -> Option<f64> {
    engines
        .values()
        .copied()
        .reduce(f64::max)
        .map(|n| n.min(100.0))
}

fn bytes(value: &str) -> Option<u64> {
    let mut fields = value.split_ascii_whitespace();
    let n: u64 = fields.next()?.parse().ok()?;
    n.checked_mul(match fields.next() {
        None | Some("B") => 1,
        Some("KiB") => 1024,
        Some("MiB") => 1024 * 1024,
        _ => return None,
    })
}

#[derive(Default)]
struct Stats {
    counters: Counters,
    vram: Option<u64>,
    intel: bool,
}

impl Stats {
    fn parse(text: &str, node_id: &str) -> Option<(u64, Self)> {
        let mut id = None;
        let mut stats = Self::default();
        let mut legacy = None;
        for (key, value) in text
            .lines()
            .filter_map(|s| s.strip_prefix("drm-")?.split_once(':'))
        {
            let value = value.trim();
            match key {
                "client-id" => id = value.parse().ok(),
                "driver" => stats.intel = matches!(value, "i915" | "xe"),
                "pdev" if !value.eq_ignore_ascii_case(node_id) => return None,
                "memory-vram" => legacy = bytes(value),
                k if k.starts_with("resident-vram") || k.starts_with("resident-local") => {
                    if let Some(n) = bytes(value) {
                        stats.vram = Some(stats.vram.unwrap_or_default().saturating_add(n));
                    }
                }
                k if k.starts_with("engine-")
                    || k.starts_with("cycles-")
                    || k.starts_with("total-cycles-") =>
                {
                    if let Some(n) = value
                        .split_ascii_whitespace()
                        .next()
                        .and_then(|v| v.parse().ok())
                    {
                        stats.counters.insert(k.to_owned(), n);
                    }
                }
                _ => {}
            }
        }
        // AMD also exposes drm-memory-vram as an alias for drm-resident-vram.
        stats.vram = stats.vram.or(legacy);
        Some((id?, stats))
    }

    fn add_load(&self, prev: &Counters, elapsed: f64, account: &mut Account, pid: u32) {
        let delta = |key: &str| -> Option<f64> {
            Some(self.counters.get(key)?.checked_sub(*prev.get(key)?)? as f64)
        };
        for k in self.counters.keys() {
            if k.starts_with("engine-capacity-") {
                continue;
            }
            let (engine, span) = if let Some(name) = k.strip_prefix("engine-") {
                (name, elapsed * 1e9)
            } else if let Some(name) = k.strip_prefix("cycles-") {
                // Xe reports ticks in the GPU clock domain. Never count both time and cycles.
                if self.counters.contains_key(&format!("engine-{name}")) {
                    continue;
                }
                let Some(total) = delta(&format!("total-cycles-{name}")) else {
                    continue;
                };
                (name, total)
            } else {
                continue;
            };
            let Some(busy) = delta(k) else { continue };
            if !span.is_finite() || span <= 0.0 {
                continue;
            }
            let capacity = *self
                .counters
                .get(&format!("engine-capacity-{engine}"))
                .unwrap_or(&1);
            let pct = busy * 100.0 / span / capacity.max(1) as f64;
            *account.total.entry(engine.to_owned()).or_default() += pct;
            *account
                .per_pid
                .entry(pid)
                .or_default()
                .entry(engine.to_owned())
                .or_default() += pct;
        }
    }
}

impl Drm {
    pub(super) fn update(
        &mut self,
        gpus: &mut BTreeMap<String, Gpu>,
        nodes: &HashMap<String, String>,
        fds: &[DrmFd],
        elapsed: f64,
    ) {
        let mut next = HashMap::new();
        let mut accounts = HashMap::new();
        for fd in fds {
            let Some(id) = nodes.get(&fd.node) else {
                continue;
            };
            let Some(gpu) = gpus.get_mut(id) else {
                continue;
            };
            if gpu.state == "Asleep" {
                continue;
            }
            let Some((client_id, mut stats)) = Stats::parse(&read(&fd.info), id) else {
                continue;
            };
            let key = (id.clone(), client_id);
            if next.contains_key(&key) {
                continue;
            }
            let client = gpu.clients.entry(fd.pid).or_default();
            if stats.intel && stats.vram.is_some() {
                gpu.shared = false;
            }
            if !gpu.shared
                && let Some(vram) = stats.vram
            {
                client.memory = Some(client.memory.unwrap_or_default().saturating_add(vram));
            }
            if let Some(prev) = self.prev.get(&key) {
                stats.add_load(prev, elapsed, accounts.entry(id).or_default(), fd.pid);
                // DRM busy counters may temporarily move backwards. Retain the high-water mark.
                for (k, n) in &mut stats.counters {
                    if !k.starts_with("engine-capacity-") && !k.starts_with("total-cycles-") {
                        *n = (*n).max(prev.get(k).copied().unwrap_or_default());
                    }
                }
            }
            next.insert(key, stats.counters);
        }
        self.prev = next;
        for (id, account) in accounts {
            let gpu = gpus.get_mut(id).unwrap();
            if gpu.load.is_none() {
                gpu.load = busiest(&account.total);
                if gpu.load.is_some() {
                    gpu.client_status = super::DRM_ENGINE_STATUS.into();
                }
            }
            for (pid, engines) in account.per_pid {
                gpu.clients.entry(pid).or_default().load = busiest(&engines);
            }
        }
        // An empty scan can also mean inaccessible fdinfo or a driver without DRM client IDs.
        gpus.values_mut().for_each(super::mark_missing_clients);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drm_file_without_client_id_does_not_measure_zero_clients() {
        let fixture = super::super::tests::Fixture::new();
        let fd = DrmFd {
            pid: 7,
            node: "renderD128".into(),
            info: fixture.0.join("fdinfo"),
        };
        let nodes = HashMap::from([("renderD128".into(), "pci".into())]);
        let mut drm = Drm::default();
        let mut sample = |info| {
            fixture.write("fdinfo", info);
            let mut gpus = BTreeMap::from([("pci".into(), Gpu::default())]);
            drm.update(&mut gpus, &nodes, std::slice::from_ref(&fd), 1.);
            gpus.remove("pci").unwrap()
        };
        let unknown = sample("pos: 0\nflags: 0100000\nmnt_id: 24\nino: 997");
        assert!(unknown.clients.is_empty());
        assert_eq!(unknown.client_status, "No per-process counters reported");
        let known = sample("drm-driver: virtio_gpu\ndrm-client-id: 42");
        assert!(known.clients.contains_key(&7));
        assert!(known.client_status.is_empty());
    }

    #[test]
    fn mtgpu_uses_standard_fdinfo_when_present() {
        let tree = super::super::tests::Fixture::new();
        let fd = DrmFd {
            pid: 17,
            node: "renderD128".into(),
            info: tree.0.join("fdinfo"),
        };
        let slot = "0000:0a:00.1";
        let nodes = HashMap::from([(fd.node.clone(), slot.into())]);
        let mut drm = Drm::default();
        let mut sample = |fields: &str| {
            tree.write(
                "fdinfo",
                &format!("drm-driver: mtgpu\ndrm-pdev: {slot}\n{fields}"),
            );
            let gpu = Gpu {
                load: Some(77.),
                ..Gpu::default()
            };
            let mut cards = BTreeMap::from([(slot.to_owned(), gpu)]);
            drm.update(&mut cards, &nodes, std::slice::from_ref(&fd), 1.);
            cards.remove(slot).unwrap()
        };
        assert_eq!(sample("").client_status, "No per-process counters reported");
        sample("drm-client-id: 16\ndrm-engine-3d: 0 ns");
        let gpu =
            sample("drm-client-id: 16\ndrm-engine-3d: 350000000 ns\ndrm-resident-vram: 5 MiB");
        assert_eq!(gpu.clients[&17].load, Some(35.));
        assert_eq!(gpu.clients[&17].memory, Some(5 << 20));
        assert_eq!(gpu.load, Some(77.));
        assert!(gpu.client_status.is_empty());
    }

    #[test]
    fn same_client_on_different_devices_and_duplicated_fd() {
        let fixture = super::super::tests::Fixture::new();
        let one = |node: &str| DrmFd {
            pid: 10,
            node: node.to_owned(),
            info: fixture.0.join(node),
        };
        let fds = [one("card1"), one("card1"), one("card2")];
        let nodes = HashMap::from([("card1".into(), "a".into()), ("card2".into(), "b".into())]);
        let mut drm = Drm::default();
        let mut sample = |a, b| {
            let stats = |driver, n| {
                format!(
                    "drm-driver: {driver}\ndrm-client-id: 42\ndrm-engine-render: {n} ns\ndrm-resident-vram0: 1 MiB"
                )
            };
            fixture.write("card1", &stats("xe", a));
            fixture.write("card2", &stats("amdgpu", b));
            let gpu = || Gpu {
                shared: true,
                ..Gpu::default()
            };
            let mut gpus = BTreeMap::from([("a".into(), gpu()), ("b".into(), gpu())]);
            drm.update(&mut gpus, &nodes, &fds, 1.);
            gpus
        };
        assert_eq!(sample(0, 0)["a"].load, None);
        let gpus = sample(100_000_000, 200_000_000);
        assert_eq!(gpus["a"].load, Some(10.));
        assert_eq!(gpus["b"].load, Some(20.));
        assert!(!gpus["a"].shared && gpus["b"].shared);
        assert_eq!(gpus["a"].clients[&10].memory, Some(1 << 20));
        assert_eq!(gpus["b"].clients[&10].memory, None);
        assert_eq!(sample(0, 200_000_000)["a"].load, None);
        assert_eq!(sample(150_000_000, 250_000_000)["a"].load, Some(5.));
    }

    #[test]
    fn forwards_non_drm_fds_for_tcp() {
        use std::os::fd::AsRawFd;
        use std::os::unix::net::UnixStream;
        let (a, _b) = UnixStream::pair().unwrap();
        let target = fs::read_link(format!("/proc/self/fd/{}", a.as_raw_fd())).unwrap();
        let pid = std::process::id();
        let mut found = false;
        drm_fds(&[pid], |p, path| found |= p == pid && path == target);
        assert!(found);
    }

    #[test]
    fn drm_accounting() {
        let text = "drm-driver: amdgpu\ndrm-client-id: 7\ndrm-pdev: 0000:05:00.0\ndrm-resident-vram: 4 MiB\ndrm-memory-vram: 4096 KiB\ndrm-resident-gtt: 2048 KiB\ndrm-engine-gfx: 300000000 ns\ndrm-engine-capacity-gfx: 2";
        assert!(Stats::parse(text, "0000:06:00.0").is_none());
        let (id, stats) = Stats::parse(text, "0000:05:00.0").unwrap();
        assert_eq!(id, 7);
        assert_eq!(stats.vram, Some(4 << 20));
        let prev = HashMap::from([("engine-gfx".into(), 100_000_000)]);
        let mut account = Account::default();
        stats.add_load(&prev, 2.0, &mut account, 1);
        assert_eq!(busiest(&account.total), Some(5.0));
    }

    #[test]
    fn xe_clock_domain() {
        let text = "drm-client-id: 10\ndrm-cycles-vcs: 300\ndrm-total-cycles-vcs: 900\ndrm-engine-capacity-vcs: 2\ndrm-resident-vram0: 500 KiB\ndrm-resident-vram1: 250 KiB";
        let (_, stats) = Stats::parse(text, "").unwrap();
        assert_eq!(stats.vram, Some(750 * 1024));
        let prev = HashMap::from([("cycles-vcs".into(), 100), ("total-cycles-vcs".into(), 500)]);
        let mut account = Account::default();
        stats.add_load(&prev, 1.0, &mut account, 1);
        assert_eq!(busiest(&account.total), Some(25.0));
    }
}
