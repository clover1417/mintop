use crate::gpu::Gpu;
use std::path::PathBuf;

#[derive(Clone, Default, Debug)]
pub struct Snapshot {
    pub cpu: Option<f64>,
    pub cpus: Vec<Cpu>,
    pub temp: Option<f64>,
    pub watts: Option<f64>,
    pub memory: Memory,
    pub drives: Vec<Drive>,
    pub volumes: Vec<Volume>,
    pub networks: Vec<Network>,
    pub iface: String,
    pub processes: Vec<Process>,
    pub net: bool,
    pub gpus: Vec<Gpu>,
}

#[derive(Clone, Default, Debug)]
pub struct Cpu {
    pub id: u32,
    pub package: Option<u32>,
    pub name: String,
    pub load: Option<f64>,
    pub mhz: Option<f64>,
}

#[derive(Clone, Default, Debug)]
pub struct Memory {
    pub total: u64,
    pub used: u64,
    pub available: u64,
    pub cached: Option<u64>,
    pub swap: u64,
    pub swap_total: u64,
    pub zram: Option<u64>,
    pub compressed: Option<u64>,
}

#[derive(Clone, Default, Debug)]
pub struct Drive {
    pub name: String,
    pub model: String,
    pub size: Option<u64>,
    pub temp: Option<f64>,
    pub read: Option<f64>,
    pub write: Option<f64>,
    pub busy: Option<f64>,
}

#[derive(Clone, Default, Debug)]
pub struct Volume {
    pub name: String,
    pub mount: String,
    pub free: u64,
    pub total: u64,
}

#[derive(Clone, Default, Debug)]
pub struct Network {
    pub name: String,
    pub physical: Option<bool>,
    pub rx: Option<f64>,
    pub tx: Option<f64>,
}

#[derive(Clone, Default, Debug)]
pub struct Process {
    pub pid: u32,
    pub start: u64,
    pub parent: u32,
    pub owner: Option<String>,
    pub name: String,
    pub exe: PathBuf,
    pub state: String,
    pub threads: Option<u32>,
    pub cpu: Option<f64>,
    pub ram: Option<u64>,
    pub rss: bool,
    #[cfg(target_os = "macos")]
    pub graphics: Option<u64>,
    pub read: Option<f64>,
    pub write: Option<f64>,
    pub rx: Option<f64>,
    pub tx: Option<f64>,
}
