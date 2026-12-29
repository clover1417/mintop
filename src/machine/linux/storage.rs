use super::*;
use std::collections::HashSet;
use std::ffi::CString;

#[derive(Default)]
pub(super) struct Storage(HashMap<String, [u64; 3]>);

fn counters(stat: &str) -> Option<[u64; 3]> {
    let mut fields = stat.split_whitespace();
    let read = fields.nth(2)?.parse::<u64>().ok()?.checked_mul(512)?;
    let write = fields.nth(3)?.parse::<u64>().ok()?.checked_mul(512)?;
    let busy = fields.nth(2)?.parse().ok()?;
    Some([read, write, busy])
}

impl Storage {
    pub(super) fn sample(&mut self, s: &mut Snapshot, elapsed: f64) {
        let mut now = HashMap::new();
        for entry in entries("/sys/block") {
            let name = entry.file_name().to_string_lossy().into_owned();
            let base = entry.path();
            let device = base.join("device");
            if !device.exists()
                || name.starts_with("sr")
                || name.contains("boot")
                || name.ends_with("rpmb")
            {
                continue;
            }
            let mut d = Drive {
                name: name.clone(),
                model: read(device.join("model")).trim().to_owned(),
                size: number(base.join("size")).and_then(|n| n.checked_mul(512)),
                ..Default::default()
            };
            if d.model.is_empty() {
                d.model = read(device.join("name")).trim().to_owned();
            }
            d.temp = entries(&device)
                .chain(entries(device.join("hwmon")))
                .filter(|e| e.file_name().as_encoded_bytes().starts_with(b"hwmon"))
                .find_map(|e| number(e.path().join("temp1_input")))
                .map(|v| v as f64 / 1000.);
            if let Some(cur) = counters(&read(base.join("stat"))) {
                if let Some(prev) = self.0.get(&name) {
                    d.read = rate(cur[0], Some(prev[0]), elapsed);
                    d.write = rate(cur[1], Some(prev[1]), elapsed);
                    d.busy = rate(cur[2], Some(prev[2]), elapsed).map(|ms| (ms / 10.).min(100.));
                }
                now.insert(name, cur);
            }
            s.drives.push(d);
        }
        self.0 = now;
        s.drives.sort_unstable_by(|a, b| a.name.cmp(&b.name));
        let mut seen = HashSet::new();
        for line in read("/proc/self/mounts").lines() {
            let mut fields = line.split_whitespace();
            let (Some(source), Some(path)) = (fields.next(), fields.next()) else {
                continue;
            };
            let Some(name) = source.strip_prefix("/dev/") else {
                continue;
            };
            if !seen.contains(name)
                && let Some(v) = volume(name, path)
            {
                seen.insert(name);
                s.volumes.push(v);
            }
        }
    }
}

fn unescape(path: &str) -> String {
    path.replace("\\040", " ")
        .replace("\\011", "\t")
        .replace("\\012", "\n")
        .replace("\\134", "\\")
}

fn volume(name: &str, path: &str) -> Option<Volume> {
    let mount = unescape(path);
    let c_path = CString::new(mount.as_str()).ok()?;
    let mut stats = std::mem::MaybeUninit::uninit();
    // SAFETY: the mount path is null terminated. A successful statvfs initializes stats.
    let stats = unsafe {
        if libc::statvfs(c_path.as_ptr(), stats.as_mut_ptr()) != 0 {
            return None;
        }
        stats.assume_init()
    };
    if stats.f_blocks == 0 {
        return None;
    }
    fn bytes(block: impl Into<u64>, count: impl Into<u64>) -> Option<u64> {
        block.into().checked_mul(count.into())
    }
    Some(Volume {
        name: unescape(name),
        mount,
        total: bytes(stats.f_frsize, stats.f_blocks)?,
        free: bytes(stats.f_frsize, stats.f_bavail)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn block_stats_and_escaped_mounts() {
        assert_eq!(
            counters("1 0 8 0 3 0 15 0 4 500 30"),
            Some([4096, 7680, 500])
        );
        assert_eq!(counters("1 2 3 4"), None);
        assert_eq!(
            unescape(r"/mnt/Backup\040SSD\134040"),
            r"/mnt/Backup SSD\040"
        );
    }
}
