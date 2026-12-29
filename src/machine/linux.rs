use super::*;
use std::fs;
use std::path::{Path, PathBuf};

mod cpu;
mod process;
mod storage;
pub use process::linux_identity;

#[derive(Default)]
pub(super) struct Hardware {
    cpu: cpu::Processors,
    tasks: process::Tasks,
    storage: storage::Storage,
}

impl Hardware {
    pub(super) fn sample(&mut self, elapsed: f64) -> Snapshot {
        let mut s = Snapshot::default();
        let total_ticks = self.cpu.sample(&mut s, elapsed);
        s.memory = memory();
        self.storage.sample(&mut s, elapsed);
        s.processes = self.tasks.sample(total_ticks, elapsed);
        s
    }
}

fn entries(path: impl AsRef<Path>) -> impl Iterator<Item = fs::DirEntry> {
    fs::read_dir(path).into_iter().flatten().flatten()
}

fn read(path: impl AsRef<Path>) -> String {
    fs::read_to_string(path).unwrap_or_default()
}

fn number(path: impl AsRef<Path>) -> Option<u64> {
    read(path).trim().parse().ok()
}

fn field(text: &str, name: &str) -> Option<u64> {
    text.lines().find_map(|line| {
        let (key, value) = line.split_once(':')?;
        if key != name {
            return None;
        }
        value.split_whitespace().next()?.parse().ok()
    })
}

pub(super) fn default_route() -> Option<String> {
    read("/proc/net/route")
        .lines()
        .filter_map(|line| {
            let mut parts = line.split_whitespace();
            let iface = parts.next()?;
            if parts.next()? != "00000000" {
                return None;
            }
            let metric = parts.nth(4)?.parse::<u32>().ok()?;
            Some((metric, iface.to_owned()))
        })
        .min()
        .map(|(_, iface)| iface)
}

fn memory() -> Memory {
    let info = read("/proc/meminfo");
    let bytes = |name| field(&info, name).and_then(|v| v.checked_mul(1024));
    let cached = bytes("Cached").map(|v| {
        v.saturating_add(bytes("SReclaimable").unwrap_or(0))
            .saturating_sub(bytes("Shmem").unwrap_or(0))
    });
    let total = bytes("MemTotal").unwrap_or(0);
    let available = bytes("MemAvailable")
        .unwrap_or_else(|| {
            bytes("MemFree")
                .unwrap_or(0)
                .saturating_add(cached.unwrap_or(0))
                .saturating_add(bytes("Buffers").unwrap_or(0))
        })
        .min(total);
    let swap_total = bytes("SwapTotal").unwrap_or(0);
    let mut memory = Memory {
        total,
        available,
        used: total - available,
        cached,
        swap_total,
        swap: swap_total.saturating_sub(bytes("SwapFree").unwrap_or(0)),
        ..Default::default()
    };
    for entry in entries("/sys/block") {
        if !entry.file_name().as_encoded_bytes().starts_with(b"zram") {
            continue;
        }
        let text = read(entry.path().join("mm_stat"));
        let mut fields = text.split_whitespace();
        if let (Some(orig), Some(allocated)) = (
            fields.next().and_then(|v| v.parse::<u64>().ok()),
            fields.nth(1).and_then(|v| v.parse::<u64>().ok()),
        ) {
            *memory.zram.get_or_insert(0) += orig;
            *memory.compressed.get_or_insert(0) += allocated;
        }
    }
    memory
}
