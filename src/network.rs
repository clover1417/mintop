#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::Network;
#[cfg(any(test, target_os = "macos"))]
mod nstat;
#[cfg(target_os = "macos")]
pub use nstat::Network;
#[cfg(any(test, windows))]
mod etw;
#[cfg(windows)]
pub use etw::Network;

#[cfg(any(test, windows, target_os = "macos"))]
type Traffic = std::collections::HashMap<u32, [u64; 2]>;

#[cfg(any(windows, target_os = "macos"))]
pub fn attribute(tasks: &mut [crate::model::Process], bytes: Traffic, elapsed: f64) {
    if elapsed <= 0. {
        return;
    }
    for task in tasks {
        if let Some([rx, tx]) = bytes.get(&task.pid) {
            task.rx = Some(*rx as f64 / elapsed);
            task.tx = Some(*tx as f64 / elapsed);
        }
    }
}

#[cfg(test)]
mod tests;
