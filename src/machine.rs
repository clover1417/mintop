use crate::model::*;
use std::collections::HashMap;
use sysinfo::{InterfaceOperationalState as State, Networks};

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux::Hardware;
#[cfg(target_os = "linux")]
pub use linux::linux_identity;
#[cfg(not(target_os = "linux"))]
mod portable;
#[cfg(not(target_os = "linux"))]
use portable::Hardware;
#[cfg(windows)]
mod windows_cpu;

#[derive(Default)]
pub struct Machine {
    hardware: Hardware,
    networks: Option<Networks>,
    links: HashMap<std::ffi::OsString, [u64; 2]>,
}

fn rate(current: u64, previous: Option<u64>, elapsed: f64) -> Option<f64> {
    if !elapsed.is_finite() || elapsed <= 0.0 {
        return None;
    }
    Some(current.checked_sub(previous?)? as f64 / elapsed)
}

fn cpu_name(raw: &str) -> String {
    let name = raw
        .trim_matches('\0')
        .replace("(R)", "")
        .replace("(TM)", "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if name.is_empty() {
        std::env::consts::ARCH.to_owned()
    } else {
        name
    }
}

impl Machine {
    pub fn sample(&mut self, elapsed: f64) -> Snapshot {
        if self.networks.is_none() {
            self.networks = Networks::new().ok();
        }
        if let Some(networks) = &mut self.networks {
            networks.refresh(true);
        }
        let mut s = self.hardware.sample(elapsed);
        let Some(networks) = &self.networks else {
            return s;
        };
        let mut links = HashMap::new();
        #[cfg(target_os = "linux")]
        let route = linux::default_route();
        #[cfg(not(target_os = "linux"))]
        let route = None::<String>;
        let mut priority = None;
        let mut entries = networks.iter().collect::<Vec<_>>();
        entries.sort_unstable_by_key(|(name, _)| *name);
        for (name, link) in entries {
            if matches!(
                link.operational_state(),
                State::Down | State::LowerLayerDown | State::Testing | State::NotPresent
            ) || name == "lo"
                || name == "lo0"
                || (!link.ip_networks().is_empty()
                    && link.ip_networks().iter().all(|net| net.addr.is_loopback()))
            {
                continue;
            }
            #[cfg(target_os = "linux")]
            let physical = std::path::Path::new("/sys/class/net")
                .join(name)
                .join("device")
                .try_exists()
                .ok();
            #[cfg(not(target_os = "linux"))]
            let physical = None;
            let totals = [link.total_received(), link.total_transmitted()];
            let prev = self.links.get(name);
            let rx = rate(totals[0], prev.map(|v| v[0]), elapsed);
            let tx = rate(totals[1], prev.map(|v| v[1]), elapsed);
            let display = name.to_string_lossy();
            let rank = (
                physical == Some(true),
                route.as_deref() == Some(display.as_ref()),
                link.operational_state() == State::Up,
                !link.ip_networks().is_empty(),
                totals[0].saturating_add(totals[1]),
            );
            if priority.is_none_or(|old| old < rank) {
                priority = Some(rank);
                s.iface = display.to_string();
            }
            links.insert(name.clone(), totals);
            s.networks.push(Network {
                name: display.into_owned(),
                physical,
                rx,
                tx,
            });
        }
        self.links = links;
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counter_gaps_and_resets_are_not_zeroes() {
        assert_eq!(rate(3, None, 1.), None);
        assert_eq!(rate(3, Some(4), 1.), None);
        assert_eq!(rate(3, Some(3), 0.), None);
        assert_eq!(rate(3, Some(3), 1.), Some(0.));
        assert_eq!(rate(1024, Some(512), 2.), Some(256.));
    }

    #[test]
    #[ignore = "reads local hardware and process counters"]
    fn live_machine() {
        use std::time::{Duration, Instant};
        let mut machine = Machine::default();
        let start = Instant::now();
        let first = machine.sample(0.);
        assert_eq!(first.cpu, None);
        assert!(
            first
                .drives
                .iter()
                .all(|d| d.read.is_none() && d.write.is_none())
        );
        assert!(
            first
                .networks
                .iter()
                .all(|n| n.rx.is_none() && n.tx.is_none())
        );
        assert!(first.processes.iter().all(|p| p.cpu.is_none()));
        std::thread::sleep(Duration::from_secs(1));
        let next = Instant::now();
        let s = machine.sample(next.duration_since(start).as_secs_f64());
        eprintln!(
            "{} logical CPUs, CPU {:?}%, {} processes, {} drives, {} filesystems, {} interfaces, second sample took {:?}",
            s.cpus.len(),
            s.cpu,
            s.processes.len(),
            s.drives.len(),
            s.volumes.len(),
            s.networks.len(),
            next.elapsed()
        );
        assert!(s.cpu.is_some_and(|v| (0.0..=100.0).contains(&v)));
        assert!(!s.cpus.is_empty());
        let ids: std::collections::HashSet<_> = s.cpus.iter().map(|c| c.id).collect();
        assert_eq!(ids.len(), s.cpus.len());
        assert!(s.memory.total > 0);
        assert_eq!(s.memory.total, s.memory.used + s.memory.available);
        let me = s
            .processes
            .iter()
            .find(|p| p.pid == std::process::id())
            .unwrap();
        assert!(me.ram.is_some_and(|n| n > 0));
        assert!(me.cpu.is_some());
        #[cfg(target_os = "linux")]
        assert_eq!(
            linux_identity(me.pid),
            Some((me.start, me.owner.clone().unwrap(), me.exe.clone()))
        );
    }
}
