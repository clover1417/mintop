use super::*;
use sysinfo::{Disks, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

#[cfg_attr(windows, path = "windows_energy.rs")]
#[cfg_attr(target_os = "macos", path = "macos_energy.rs")]
mod energy;

#[derive(Default)]
pub(super) struct Hardware {
    energy: std::cell::OnceCell<Option<energy::Meter>>,
    system: Option<System>,
    disks: Option<Disks>,
    io: HashMap<IoSource, [u64; 2]>,
    processes: HashMap<(u32, u64), [u64; 3]>,
    #[cfg(target_os = "macos")]
    sensors: Option<sysinfo::Components>,
    #[cfg(windows)]
    processors: super::windows_cpu::Processors,
    #[cfg(windows)]
    private: Option<PrivateSet>,
}

impl Hardware {
    pub(super) fn sample(&mut self, elapsed: f64) -> Snapshot {
        let mut s = Snapshot::default();
        self.storage(&mut s, elapsed);
        self.energy.get_or_init(energy::Meter::open);
        if let Some(Some(meter)) = self.energy.get_mut() {
            s.watts = meter.sample(elapsed);
        }
        if self.system.is_none() {
            self.system = System::new().ok();
        }
        let Some(system) = &mut self.system else {
            return s;
        };
        system.refresh_memory();
        let total = system.total_memory();
        let available = system.available_memory();
        s.memory = Memory {
            total,
            available,
            used: total.saturating_sub(available),
            swap_total: system.total_swap(),
            swap: system.used_swap(),
            ..Default::default()
        };
        let ready = elapsed >= sysinfo::MINIMUM_CPU_UPDATE_INTERVAL.as_secs_f64();
        #[cfg(windows)]
        self.processors.update(&mut s, system, ready);
        #[cfg(target_os = "macos")]
        {
            system.refresh_cpu_all();
            s.cpus = system
                .cpus()
                .iter()
                .enumerate()
                .map(|(id, c)| Cpu {
                    id: id as u32,
                    name: cpu_name(c.brand()),
                    load: ready.then(|| percentage(c.usage())).flatten(),
                    mhz: (c.frequency() > 0).then(|| c.frequency() as f64),
                    package: None,
                })
                .collect();
            if ready && !s.cpus.is_empty() {
                s.cpu = percentage(system.global_cpu_usage());
            }
            if self.sensors.is_none() {
                self.sensors = sysinfo::Components::new().ok();
            }
            if let Some(sensors) = &mut self.sensors {
                sensors.refresh(true);
                s.temp = sensors
                    .iter()
                    .filter(|sensor| sensor.label().to_ascii_lowercase().contains("cpu"))
                    .filter_map(|sensor| sensor.temperature())
                    .filter(|v| v.is_finite())
                    .max_by(f32::total_cmp)
                    .map(f64::from);
            }
        }

        system.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing()
                .with_cpu()
                .with_memory()
                .with_disk_usage()
                .with_user(UpdateKind::Always)
                .with_exe(UpdateKind::Always),
        );
        #[cfg(windows)]
        let counts = thread_counts();
        #[cfg(windows)]
        let private = self.private.get_or_insert_with(PrivateSet::new).read();
        let mut current = HashMap::with_capacity(system.processes().len());
        for (&pid, p) in system.processes() {
            let pid = pid.as_u32();
            if pid == 0 {
                continue;
            }
            let start = p.start_time();
            let key = (pid, start);
            let io = p.disk_usage();
            let totals = [
                p.accumulated_cpu_time(),
                io.total_read_bytes,
                io.total_written_bytes,
            ];
            let prev = self.processes.get(&key).filter(|_| start > 0);
            let per_sec = |i: usize| rate(totals[i], prev.map(|v| v[i]), elapsed);
            let cpu = per_sec(0)
                .filter(|_| !s.cpus.is_empty())
                .map(|ms| (ms / (10. * s.cpus.len() as f64)).min(100.));
            let name = p.name().to_string_lossy().replace(char::is_control, " ");
            let mut task = Process {
                pid,
                start,
                name,
                cpu,
                parent: p.parent().map_or(0, |id| id.as_u32()),
                owner: p.user_id().map(|id| id.to_string()),
                exe: p
                    .exe()
                    .unwrap_or_else(|| std::path::Path::new(""))
                    .to_owned(),
                state: p.status().to_string(),
                ram: (p.memory() > 0).then(|| p.memory()),
                rss: true,
                read: per_sec(1),
                write: per_sec(2),
                ..Default::default()
            };
            #[cfg(windows)]
            {
                task.threads = counts.get(&pid).copied();
                if let Some(&value) = private.get(&pid) {
                    task.ram = Some(value);
                    task.rss = false;
                }
            }
            #[cfg(target_os = "macos")]
            {
                task.threads = thread_count(pid);
                let (footprint, graphics) = crate::gpu::memory(pid);
                task.rss = footprint.is_none();
                task.ram = footprint.or(task.ram);
                task.graphics = graphics;
            }
            s.processes.push(task);
            current.insert(key, totals);
        }
        self.processes = current;
        s
    }

    fn storage(&mut self, s: &mut Snapshot, elapsed: f64) {
        if self.disks.is_none() {
            self.disks = Disks::new().ok();
        }
        let Some(disks) = &mut self.disks else { return };
        disks.refresh(true);
        let mut current = HashMap::new();
        let mut entries = disks
            .iter()
            .filter(|disk| disk.total_space() > 0)
            .collect::<Vec<_>>();
        entries.sort_unstable_by_key(|d| d.mount_point());
        for disk in entries {
            let path = disk.mount_point();
            let key =
                io_source(path).unwrap_or_else(|| IoSource::Mount(disk.id(), path.to_owned()));
            let usage = disk.usage();
            let volume = Volume {
                name: disk.name().to_string_lossy().into_owned(),
                mount: path.to_string_lossy().into_owned(),
                free: disk.available_space(),
                total: disk.total_space(),
            };
            add_volume(
                s,
                volume,
                &mut current,
                key,
                [usage.total_read_bytes, usage.total_written_bytes],
                &self.io,
                elapsed,
            );
        }
        self.io = current;
    }
}

#[derive(Hash, Eq, PartialEq)]
enum IoSource {
    #[cfg(windows)]
    Guid(Vec<u16>),
    #[cfg(target_os = "macos")]
    Driver(u64),
    Mount(Option<u64>, std::path::PathBuf),
}

fn add_volume(
    s: &mut Snapshot,
    volume: Volume,
    current: &mut HashMap<IoSource, [u64; 2]>,
    key: IoSource,
    totals: [u64; 2],
    previous: &HashMap<IoSource, [u64; 2]>,
    elapsed: f64,
) {
    // Multiple mount points can be backed by the same cumulative counters.
    if let std::collections::hash_map::Entry::Vacant(entry) = current.entry(key) {
        let prev = previous.get(entry.key());
        s.drives.push(Drive {
            name: volume.mount.clone(),
            model: volume.name.clone(),
            size: Some(volume.total),
            read: rate(totals[0], prev.map(|v| v[0]), elapsed),
            write: rate(totals[1], prev.map(|v| v[1]), elapsed),
            ..Default::default()
        });
        entry.insert(totals);
    }
    s.volumes.push(volume);
}

#[cfg(windows)]
fn io_source(path: &std::path::Path) -> Option<IoSource> {
    use std::os::windows::ffi::OsStrExt;
    use windows::{Win32::Storage::FileSystem::GetVolumeNameForVolumeMountPointW, core::PCWSTR};
    let mut mount: Vec<u16> = path.as_os_str().encode_wide().collect();
    if !mount.ends_with(&[b'\\' as u16]) {
        mount.push(b'\\' as u16);
    }
    mount.push(0);
    let mut guid = [0u16; 50];
    // SAFETY: mount is NUL-terminated and the binding supplies the output length.
    unsafe { GetVolumeNameForVolumeMountPointW(PCWSTR(mount.as_ptr()), &mut guid) }.ok()?;
    let end = guid.iter().position(|&v| v == 0)?;
    (end > 0).then(|| IoSource::Guid(guid[..end].to_vec()))
}

#[cfg(target_os = "macos")]
fn io_source(path: &std::path::Path) -> Option<IoSource> {
    use crate::iokit::Entry;
    use objc2_core_foundation::CFRetained;
    use objc2_io_kit::{IOBSDNameMatching, IOServiceGetMatchingService};
    use std::{
        ffi::{CStr, CString},
        os::unix::ffi::OsStrExt,
    };
    let mount = CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut data = std::mem::MaybeUninit::<libc::statfs>::uninit();
    // SAFETY: statfs initializes the record on success, including a NUL-terminated device name.
    let data = unsafe {
        if libc::statfs(mount.as_ptr(), data.as_mut_ptr()) != 0 {
            return None;
        }
        data.assume_init()
    };
    let device = unsafe { CStr::from_ptr(data.f_mntfromname.as_ptr()) };
    let bsd = CStr::from_bytes_with_nul(device.to_bytes_with_nul().strip_prefix(b"/dev/")?).ok()?;
    let matching = unsafe { IOBSDNameMatching(0, 0, bsd.as_ptr()) }?;
    let service = unsafe { IOServiceGetMatchingService(0, Some(CFRetained::from(&matching))) };
    if service == 0 {
        return None;
    }
    let mut entry = Entry(service);
    while !entry.conforms_to(c"IOBlockStorageDriver") {
        entry = entry.parent()?;
    }
    entry.id().map(IoSource::Driver)
}

#[cfg(test)]
#[test]
fn identical_counters_on_different_sources_are_preserved_but_aliases_are_not_summed() {
    let mut s = Snapshot::default();
    let mut current = HashMap::new();
    let source = |n| IoSource::Mount(Some(n), "source".into());
    let old = HashMap::from([(source(1), [0, 0]), (source(2), [0, 0])]);
    for (id, mount) in [(1, "one"), (1, "alias"), (2, "two")] {
        add_volume(
            &mut s,
            Volume {
                mount: mount.into(),
                ..Default::default()
            },
            &mut current,
            source(id),
            [32, 16],
            &old,
            2.,
        );
    }
    assert_eq!(s.volumes.len(), 3);
    assert_eq!(s.drives.len(), 2);
    assert_eq!(s.drives.iter().filter_map(|d| d.read).sum::<f64>(), 32.);
    assert_eq!(s.drives.iter().filter_map(|d| d.write).sum::<f64>(), 16.);
}

#[cfg(target_os = "macos")]
fn percentage(pct: f32) -> Option<f64> {
    pct.is_finite().then(|| f64::from(pct).clamp(0., 100.))
}

#[cfg(windows)]
fn thread_counts() -> HashMap<u32, u32> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::*;
    let mut counts = HashMap::new();
    // SAFETY: TOOLHELP fills a sized entry while the snapshot handle is open.
    unsafe {
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return counts;
        };
        let mut row = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        if Process32FirstW(snapshot, &mut row).is_ok() {
            loop {
                counts.insert(row.th32ProcessID, row.cntThreads);
                if Process32NextW(snapshot, &mut row).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snapshot);
    }
    counts
}

#[cfg(target_os = "macos")]
fn thread_count(pid: u32) -> Option<u32> {
    let mut info = std::mem::MaybeUninit::<libc::proc_taskinfo>::uninit();
    let size = size_of::<libc::proc_taskinfo>() as i32;
    // SAFETY: proc_pidinfo writes exactly PROC_PIDTASKINFO when the full record is returned.
    unsafe {
        if libc::proc_pidinfo(
            pid as i32,
            libc::PROC_PIDTASKINFO,
            0,
            info.as_mut_ptr().cast(),
            size,
        ) == size
        {
            return u32::try_from(info.assume_init().pti_threadnum).ok();
        }
    }
    None
}

#[cfg(windows)]
struct PrivateSet(
    Option<(
        crate::pdh::Query,
        windows::Win32::System::Performance::PDH_HCOUNTER,
        windows::Win32::System::Performance::PDH_HCOUNTER,
    )>,
);

#[cfg(windows)]
impl PrivateSet {
    fn new() -> Self {
        let counters = || {
            let query = crate::pdh::Query::new()?;
            let pid = query.add(r"\Process(*)\ID Process")?;
            let bytes = query.add(r"\Process(*)\Working Set - Private")?;
            Some((query, pid, bytes))
        };
        Self(counters())
    }
    fn read(&self) -> HashMap<u32, u64> {
        #[cfg(test)]
        let start = std::time::Instant::now();
        let mut result = HashMap::new();
        // Copies of a program share one instance name, so match the two arrays
        // by position. Both come from the same collection, in the same order.
        if let Some((query, pids, bytes)) = &self.0
            && query.collect()
            && let Some(pids) = query.try_values(*pids)
            && let Some(bytes) = query.try_values(*bytes)
            && pids.len() == bytes.len()
        {
            for ((name, pid), (other, value)) in pids.into_iter().zip(bytes) {
                if name == other && pid > 0. && value >= 0. {
                    result.insert(pid as u32, value as u64);
                }
            }
        }
        #[cfg(test)]
        eprintln!(
            "{} private working sets: {:?}",
            result.len(),
            start.elapsed()
        );
        result
    }
}

#[cfg(all(test, windows))]
#[test]
#[ignore = "reads live Windows performance counters"]
fn every_copy_of_a_program_has_its_own_ram() {
    let mut copies: Vec<_> = (0..3)
        .map(|_| {
            std::process::Command::new("ping")
                .args(["-n", "20", "127.0.0.1"])
                .stdout(std::process::Stdio::null())
                .spawn()
                .unwrap()
        })
        .collect();
    std::thread::sleep(std::time::Duration::from_millis(500));
    let ram = PrivateSet::new().read();
    for child in &mut copies {
        let _ = child.kill();
        child.wait().unwrap();
    }
    for child in &copies {
        assert!(ram.get(&child.id()).is_some_and(|&n| n > 0), "{ram:?}");
    }
}
