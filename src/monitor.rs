use crate::{gpu, machine::Machine, model::Snapshot};
use std::time::Instant;

#[derive(Default)]
pub struct Monitor {
    machine: Machine,
    previous: Option<Instant>,
    #[cfg(target_os = "linux")]
    gpus: gpu::linux::Linux,
    #[cfg(target_os = "linux")]
    tcp: crate::tcp::Tcp,
    #[cfg(any(windows, target_os = "macos"))]
    gpus: gpu::Native,
}

impl Monitor {
    pub fn sample(&mut self) -> Snapshot {
        let now = Instant::now();
        let elapsed = self
            .previous
            .replace(now)
            .map_or(0., |t| now.duration_since(t).as_secs_f64());
        let mut sample = self.machine.sample(elapsed);
        #[cfg(target_os = "linux")]
        {
            use std::collections::HashMap;
            let mut rates = self.tcp.sample(elapsed);
            let pids: Vec<_> = sample.processes.iter().map(|p| p.pid).collect();
            let mut by_pid: HashMap<_, _> =
                sample.processes.iter_mut().map(|p| (p.pid, p)).collect();
            let fds = gpu::linux::drm_fds(&pids, |pid, path| {
                if !rates.is_empty()
                    && let Some(p) = by_pid.get_mut(&pid)
                {
                    crate::tcp::attribute(p, path, &mut rates);
                }
            });
            sample.gpus = self.gpus.sample(&fds, elapsed);
        }
        #[cfg(any(windows, target_os = "macos"))]
        {
            sample.gpus = self.gpus.sample();
        }
        sample
            .gpus
            .sort_by(|a, b| a.shared.cmp(&b.shared).then(a.id.cmp(&b.id)));
        sample
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "reads local GPU drivers and process counters"]
    fn live_devices() {
        let mut monitor = Monitor::default();
        let first = monitor.sample();
        std::thread::sleep(std::time::Duration::from_secs(1));
        let second = monitor.sample();
        for s in [first, second] {
            let mut ids = std::collections::HashSet::new();
            assert!(s.memory.total > 0);
            assert!(s.processes.iter().any(|p| p.pid == std::process::id()));
            for g in &s.gpus {
                assert!(!g.id.is_empty() && ids.insert(&g.id), "{g:?}");
                if g.shared {
                    assert!(g.total.is_none() && g.used.is_none());
                    assert!(g.clients.values().all(|c| c.memory.is_none()));
                }
                for load in [g.load, g.encoder, g.decoder]
                    .into_iter()
                    .flatten()
                    .chain(g.clients.values().filter_map(|c| c.load))
                {
                    assert!((0.0..=100.0).contains(&load));
                }
            }
            eprintln!("{}", crate::ui::summary(&s));
        }
    }
}
