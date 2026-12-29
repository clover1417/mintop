use crate::model::Snapshot;
use std::{
    collections::{HashMap, VecDeque},
    time::Instant,
};

#[derive(Clone, Copy)]
pub enum Metric<'a> {
    Cpu,
    Ram,
    Gpu(&'a str),
    Vram(&'a str),
    Encode(&'a str),
    Decode(&'a str),
    Read,
    Write,
    Rx(&'a str),
    Tx(&'a str),
}

#[derive(Clone)]
struct Point {
    at: Instant,
    cpu: Option<f64>,
    ram: Option<f64>,
    gpus: HashMap<String, [Option<f64>; 4]>,
    read: Option<f64>,
    write: Option<f64>,
    iface: String,
    rx: Option<f64>,
    tx: Option<f64>,
}

#[derive(Default, Clone)]
pub struct History {
    points: VecDeque<Point>,
    pub peaks: HashMap<String, u64>,
}

pub fn fraction(used: u64, total: u64) -> Option<f64> {
    (total > 0).then(|| 100. * used.min(total) as f64 / total as f64)
}

impl History {
    pub fn push(&mut self, at: Instant, s: &Snapshot) {
        let mut gpus = HashMap::new();
        for g in &s.gpus {
            if let Some(used) = g.used {
                let peak = self.peaks.entry(g.id.clone()).or_default();
                *peak = (*peak).max(used);
            }
            let vram = g.used.zip(g.total).and_then(|(u, t)| fraction(u, t));
            gpus.insert(g.id.clone(), [g.load, vram, g.encoder, g.decoder]);
        }
        let net = s.networks.iter().find(|n| n.name == s.iface);
        self.points.push_back(Point {
            at,
            cpu: s.cpu,
            ram: fraction(s.memory.used, s.memory.total),
            gpus,
            read: s.drives.iter().filter_map(|d| d.read).reduce(|a, b| a + b),
            write: s.drives.iter().filter_map(|d| d.write).reduce(|a, b| a + b),
            iface: s.iface.clone(),
            rx: net.and_then(|n| n.rx),
            tx: net.and_then(|n| n.tx),
        });
        while self
            .points
            .front()
            .is_some_and(|p| at.duration_since(p.at).as_secs() >= 60)
        {
            self.points.pop_front();
        }
    }
    pub fn trace(&self, metric: Metric<'_>) -> [Option<f64>; 60] {
        let mut values: [Option<f64>; 60] = [None; 60];
        let Some(end) = self.points.back() else {
            return values;
        };
        for p in &self.points {
            let val = match metric {
                Metric::Cpu => p.cpu,
                Metric::Ram => p.ram,
                Metric::Gpu(id) => p.gpus.get(id).and_then(|v| v[0]),
                Metric::Vram(id) => p.gpus.get(id).and_then(|v| v[1]),
                Metric::Encode(id) => p.gpus.get(id).and_then(|v| v[2]),
                Metric::Decode(id) => p.gpus.get(id).and_then(|v| v[3]),
                Metric::Read => p.read,
                Metric::Write => p.write,
                Metric::Rx(id) if id == p.iface => p.rx,
                Metric::Tx(id) if id == p.iface => p.tx,
                _ => None,
            };
            if let Some(n) = val.filter(|v| v.is_finite() && *v >= 0.) {
                let age = end.at.duration_since(p.at).as_secs_f64().round() as usize;
                let dst = &mut values[59usize.saturating_sub(age)];
                *dst = Some(n.max(dst.unwrap_or(0.)));
            }
        }
        values
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gpu::Gpu;
    use std::time::Duration;
    #[test]
    fn history_follows_device_not_position() {
        let now = Instant::now();
        let mut h = History::default();
        let mut s = Snapshot {
            gpus: vec![
                Gpu {
                    id: "A".into(),
                    load: Some(40.),
                    ..Default::default()
                },
                Gpu {
                    id: "B".into(),
                    load: Some(81.),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        h.push(now, &s);
        s.gpus.remove(0);
        s.gpus[0].load = Some(0.);
        h.push(now + Duration::from_secs(2), &s);
        assert_eq!(h.trace(Metric::Gpu("A"))[57..], [Some(40.), None, None]);
        assert_eq!(h.trace(Metric::Gpu("B"))[57..], [Some(81.), None, Some(0.)]);
        h.push(now + Duration::from_secs(62), &s);
        assert_eq!(h.points.len(), 1);
    }
}
