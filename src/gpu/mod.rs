use std::collections::HashMap;

#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(any(test, target_os = "macos"))]
mod macos;
#[cfg(any(target_os = "linux", windows))]
mod nvml;
#[cfg(windows)]
mod windows;
#[cfg(target_os = "macos")]
pub use macos::Native;
#[cfg(windows)]
pub use windows::Native;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Client {
    pub memory: Option<u64>,
    pub load: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Gpu {
    pub id: String,
    pub name: String,
    pub state: String,
    pub shared: bool,
    pub total: Option<u64>,
    pub used: Option<u64>,
    pub reserved: Option<u64>,
    pub load: Option<f64>,
    pub temp: Option<f64>,
    pub power: Option<f64>,
    pub limit: Option<f64>,
    pub clock: Option<f64>,
    pub encoder: Option<f64>,
    pub decoder: Option<f64>,
    pub clients: HashMap<u32, Client>,
    pub client_status: String,
}

#[cfg(all(test, not(windows)))]
#[path = "windows/counters.rs"]
mod windows_counters;
