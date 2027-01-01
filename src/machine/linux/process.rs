use super::*;
use std::os::unix::fs::MetadataExt;
use std::time::{Duration, Instant};

const PF_KTHREAD: u64 = 0x0020_0000;
const PSS_INTERVAL: u64 = 12;
const PSS_BUDGET: Duration = Duration::from_millis(20);

fn parse_stat(pid: u32, stat: &str, page_bytes: u64) -> Option<(Process, u64)> {
    let (_, rest) = stat.split_once('(')?;
    let (name, tail) = rest.rsplit_once(')')?;
    let mut fields = tail.split_whitespace();
    let state = fields.next()?.to_owned();
    let parent = fields.next()?.parse().ok()?;
    let flags = fields.nth(4)?.parse::<u64>().ok()?;
    if flags & PF_KTHREAD != 0 {
        return None;
    }
    let user = fields.nth(4)?.parse::<u64>().ok()?;
    let system = fields.next()?.parse::<u64>().ok()?;
    let threads = fields.nth(4)?.parse().ok();
    let start = fields.nth(1)?.parse().ok()?;
    let ram = fields.nth(1)?.parse::<u64>().ok()?.checked_mul(page_bytes);
    Some((
        Process {
            pid,
            parent,
            start,
            threads,
            state,
            ram,
            name: name.replace(char::is_control, " "),
            ..Default::default()
        },
        user.checked_add(system)?,
    ))
}

fn task(dir: &Path, pid: u32, page_bytes: u64) -> Option<(Process, u64)> {
    let stat = fs::read(dir.join("stat")).ok()?;
    let (mut p, ticks) = parse_stat(pid, &String::from_utf8_lossy(&stat), page_bytes)?;
    if p.ram.unwrap_or(0) == 0 {
        // Some procfs implementations zero the rss field but still export VmRSS in KiB.
        let status = read(dir.join("status"));
        p.ram = field(&status, "VmRSS")
            .and_then(|kb| kb.checked_mul(1024))
            .or(p.ram.filter(|_| page_bytes > 0));
    }
    p.owner = Some(dir.metadata().ok()?.uid().to_string());
    p.exe = fs::read_link(dir.join("exe")).unwrap_or_default();
    Some((p, ticks))
}

pub fn linux_identity(pid: u32) -> Option<(u64, String, PathBuf)> {
    let (p, _) = task(&PathBuf::from(format!("/proc/{pid}")), pid, 1)?;
    if p.exe.as_os_str().is_empty() {
        return None;
    }
    Some((p.start, p.owner?, p.exe))
}

#[derive(Default)]
pub(super) struct Tasks {
    last: HashMap<(u32, u64), Record>,
    epoch: u64,
}

#[derive(Default)]
struct Record {
    ticks: u64,
    read: Option<u64>,
    write: Option<u64>,
    pss: Option<u64>,
    rss: Option<u64>,
    due: u64,
}

fn refresh_pss(
    tasks: &mut [Process],
    records: &mut [Record],
    epoch: u64,
    budget: Duration,
    mut measure: impl FnMut(u32) -> Option<u64>,
) {
    let mut pending = Vec::new();
    for (i, (p, r)) in tasks.iter().zip(records.iter_mut()).enumerate() {
        if r.pss.is_some()
            && r.rss
                .zip(p.ram)
                .is_some_and(|(a, b)| a.abs_diff(b) >= (1 << 20).max(a / 100))
        {
            r.pss = None;
            r.due = r.due.min(epoch);
        }
        if r.due <= epoch {
            pending.push((r.due, i));
        }
    }
    // Oldest first so new processes and frequently changing RSS cannot
    // starve deferred readers. A single kernel page walk can exceed the budget.
    pending.sort_unstable();
    let start = Instant::now();
    for (_, i) in pending {
        let r = &mut records[i];
        r.rss = tasks[i].ram;
        r.pss = measure(tasks[i].pid);
        r.due = epoch + PSS_INTERVAL;
        if start.elapsed() >= budget {
            break;
        }
    }
    for (p, r) in tasks.iter_mut().zip(records) {
        p.rss = r.pss.is_none();
        p.ram = r.pss.or(p.ram);
    }
}

fn pss(pid: u32) -> Option<u64> {
    let dir = PathBuf::from(format!("/proc/{pid}"));
    match fs::read_to_string(dir.join("smaps_rollup")) {
        Ok(data) => field(&data, "Pss")?.checked_mul(1024),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            // Older kernels publish a separate Pss line for every mapping.
            use std::io::BufRead;
            let file = fs::File::open(dir.join("smaps")).ok()?;
            let mut total = None;
            for line in std::io::BufReader::new(file).split(b'\n') {
                let line = line.ok()?;
                if line.starts_with(b"Pss:") {
                    let kb = field(std::str::from_utf8(&line).ok()?, "Pss")?;
                    total = Some(kb.checked_add(total.unwrap_or_default())?);
                }
            }
            total?.checked_mul(1024)
        }
        _ => None,
    }
}

impl Tasks {
    pub(super) fn sample(&mut self, total: Option<u64>, elapsed: f64) -> Vec<Process> {
        // SAFETY: sysconf takes only a constant selector and returns a value.
        let page_bytes = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
        let page_bytes = u64::try_from(page_bytes).unwrap_or(0);
        let mut tasks = Vec::with_capacity(self.last.len());
        let mut records = Vec::with_capacity(self.last.len());
        for entry in entries("/proc") {
            let Ok(pid) = entry.file_name().to_string_lossy().parse::<u32>() else {
                continue;
            };
            let dir = entry.path();
            let Some((mut p, ticks)) = task(&dir, pid, page_bytes) else {
                continue;
            };
            let io = read(dir.join("io"));
            let prev = self.last.get(&(pid, p.start));
            let cur = Record {
                ticks,
                read: field(&io, "read_bytes"),
                write: field(&io, "write_bytes"),
                pss: prev.and_then(|v| v.pss),
                rss: prev.and_then(|v| v.rss),
                due: prev.map_or(self.epoch, |v| v.due),
            };
            if let Some(prev) = prev {
                p.cpu = total.and_then(|t| {
                    let used = ticks.checked_sub(prev.ticks)?;
                    Some((used as f64 * 100. / t as f64).min(100.))
                });
                p.read = cur.read.and_then(|n| rate(n, prev.read, elapsed));
                p.write = cur.write.and_then(|n| rate(n, prev.write, elapsed));
            }
            records.push(cur);
            tasks.push(p);
        }
        refresh_pss(&mut tasks, &mut records, self.epoch, PSS_BUDGET, pss);
        self.last = tasks
            .iter()
            .map(|p| (p.pid, p.start))
            .zip(records)
            .collect();
        self.epoch += 1;
        tasks
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stat_preserves_identity_and_uses_host_page_size() {
        let stat = "17 (name ) (\n) S 15 0 0 0 0 4194304 0 0 0 0 11 9 0 0 20 0 8 0 345 1024 64";
        let (p, ticks) = parse_stat(17, stat, 65536).unwrap();
        assert_eq!(
            (p.pid, p.parent, p.start, p.threads),
            (17, 15, 345, Some(8))
        );
        assert_eq!(p.name, "name ) ( ");
        assert_eq!(p.ram, Some(65536 * 64));
        assert_eq!(ticks, 20);
        assert!(parse_stat(17, &stat.replace("4194304", "2097152"), 4096).is_none());
        assert!(parse_stat(17, "17 (dead) X", 4096).is_none());
    }

    #[test]
    fn status_supplies_resident_bytes_when_stat_omits_them() {
        let dir = std::env::temp_dir().join(format!("mintop-status-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        fs::write(
            dir.join("stat"),
            "17 (job) S 15 0 0 0 0 4194304 0 0 0 0 11 9 0 0 20 0 8 0 345 1024 0",
        )
        .unwrap();
        fs::write(dir.join("status"), "VmRSS:\t7892 kB\n").unwrap();
        let (p, _) = task(&dir, 17, 65536).unwrap();
        fs::remove_dir_all(dir).unwrap();
        assert_eq!(p.ram, Some(7892 * 1024));
    }

    #[test]
    fn smaps_pss_and_io_field_boundaries() {
        assert_eq!(field("Pss_Anon: 234 kB\nPss: 333 kB\n", "Pss"), Some(333));
        assert_eq!(field("cancelled_write_bytes: 100\n", "write_bytes"), None);
        assert_eq!(field("read_bytes: 1024\n", "read_bytes"), Some(1024));
    }

    #[test]
    fn deferred_pss_uses_current_marked_rss_and_keeps_oldest_first() {
        let mut records = [Record::default(), Record::default()];
        let mut sample = |epoch, mb: u64| {
            let mut tasks = [mb, 300].map(|rss| Process {
                ram: Some(rss << 20),
                ..Default::default()
            });
            let mut count = 0;
            refresh_pss(&mut tasks, &mut records, epoch, Duration::ZERO, |_| {
                count += 1;
                Some((epoch + 10) << 20)
            });
            assert!(count <= 1);
            tasks.map(|p| (p.ram.unwrap() >> 20, p.rss))
        };
        assert_eq!(sample(0, 200), [(10, false), (300, true)]);
        assert_eq!(sample(1, 202), [(202, true), (11, false)]);
        assert_eq!(sample(2, 202), [(12, false), (11, false)]);
        assert_eq!(sample(3, 203), [(12, false), (11, false)]);
        assert_eq!(sample(13, 202), [(12, false), (23, false)]);
    }

    #[test]
    fn unreadable_pss_reverts_to_resident_size() {
        let mut tasks = [Process {
            ram: Some(4096),
            ..Default::default()
        }];
        let mut records = [Record {
            pss: Some(2048),
            rss: Some(4096),
            ..Default::default()
        }];
        refresh_pss(&mut tasks, &mut records, 12, PSS_BUDGET, |_| None);
        assert!(tasks[0].rss);
        assert_eq!(tasks[0].ram, Some(4096));
    }
}
