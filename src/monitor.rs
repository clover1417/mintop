use crate::{gpu, machine::Machine, model::Snapshot};
use std::time::Instant;

#[derive(Default)]
pub struct Monitor {
    machine: Machine,
    previous: Option<Instant>,
    #[cfg(target_os = "linux")]
    gpus: gpu::linux::Linux,
    network: crate::network::Network,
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
        #[cfg(test)]
        let hardware = now.elapsed();
        #[cfg(test)]
        let network;
        #[cfg(target_os = "linux")]
        {
            let (fds, net) = self.network.sample(&mut sample.processes, elapsed);
            sample.net = net;
            #[cfg(test)]
            {
                network = now.elapsed() - hardware;
            }
            sample.gpus = self.gpus.sample(&fds, elapsed);
        }
        #[cfg(any(windows, target_os = "macos"))]
        {
            #[cfg(windows)]
            {
                sample.gpus = self.gpus.sample();
            }
            #[cfg(target_os = "macos")]
            {
                sample.gpus = self.gpus.sample(&sample.processes, elapsed);
            }
            sample.net = true;
            #[cfg(test)]
            let start = Instant::now();
            if let Some(bytes) = self.network.sample() {
                crate::network::attribute(&mut sample.processes, bytes, elapsed);
            }
            #[cfg(test)]
            {
                network = start.elapsed();
            }
        }
        #[cfg(test)]
        eprintln!(
            "{} tasks: machine {hardware:?}, network + FD scan {network:?}, GPU {:?}",
            sample.processes.len(),
            now.elapsed() - hardware - network
        );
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
