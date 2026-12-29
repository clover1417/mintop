use super::*;
use crate::pdh::Query;
use std::mem::offset_of;
use windows::Win32::System::{
    Performance::PDH_HCOUNTER,
    SystemInformation::{
        GROUP_AFFINITY, GetLogicalProcessorInformationEx, PROCESSOR_RELATIONSHIP,
        RelationProcessorPackage, SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX as Info,
    },
    Threading::{GetActiveProcessorCount, GetActiveProcessorGroupCount, GetSystemTimes},
};

#[derive(Default)]
pub(super) struct Processors {
    groups: Vec<u32>,
    times: Option<(u64, u64)>,
    packages: HashMap<(u16, u32), u32>,
    counter: Option<(Query, PDH_HCOUNTER)>,
}

impl Processors {
    pub(super) fn update(&mut self, s: &mut Snapshot, system: &mut sysinfo::System, ready: bool) {
        // SAFETY: every index is below the active processor group count.
        let groups = unsafe {
            (0..GetActiveProcessorGroupCount())
                .map(|group| GetActiveProcessorCount(group))
                .collect::<Vec<_>>()
        };
        let refresh = sysinfo::CpuRefreshKind::nothing().with_frequency();
        let changed = groups != self.groups;
        if changed {
            self.groups = groups;
            self.packages = packages().unwrap_or_default();
            self.counter = None;
            self.times = None;
            system.refresh_cpu_list(refresh);
        } else {
            system.refresh_cpu_specifics(refresh);
        }
        let cpus = system.cpus();
        if self.groups.is_empty() || self.groups.contains(&0) {
            s.cpus = cpus
                .iter()
                .enumerate()
                .map(|(id, c)| Cpu {
                    id: id as u32,
                    name: cpu_name(c.brand()),
                    ..Default::default()
                })
                .collect();
            return;
        }
        let ready = ready && !changed;
        // GetSystemTimes covers just the calling group on large systems.
        let times = (self.groups.len() == 1).then(system_times).flatten();
        let fallback = self
            .times
            .zip(times)
            .and_then(|(old, new)| busy_fraction(old, new));
        self.times = times;
        let mut loads = HashMap::new();
        let warming = self.counter.is_none();
        if warming
            && let Some(q) = Query::new()
            && let Some(counter) = q.add(r"\Processor Information(*)\% Processor Time")
        {
            self.counter = Some((q, counter));
        }
        if let Some((query, counter)) = &self.counter {
            if !query.collect() {
                self.counter = None;
            } else if !warming && ready {
                if let Some(values) = query.try_values(*counter) {
                    for (instance, value) in values {
                        if let Some(key) = instance_key(&instance) {
                            loads.insert(key, value.clamp(0., 100.));
                        }
                    }
                }
                if loads.is_empty() {
                    self.counter = None;
                }
            }
        }
        let name = cpu_name(cpus.first().map_or("", |c| c.brand()));
        let aligned = self.groups.len() == 1 && self.groups[0] as usize == cpus.len();
        for (group, &count) in self.groups.iter().enumerate() {
            for number in 0..count {
                let key = (group as u16, number);
                let cpu = aligned.then(|| &cpus[number as usize]);
                s.cpus.push(Cpu {
                    id: group as u32 * 64 + number,
                    package: self.packages.get(&key).copied(),
                    load: loads.get(&key).copied(),
                    name: cpu.map_or_else(|| name.clone(), |c| cpu_name(c.brand())),
                    mhz: cpu.map(|c| c.frequency() as f64).filter(|mhz| *mhz > 0.),
                });
            }
        }
        if ready {
            s.cpu = s
                .cpus
                .iter()
                .map(|c| c.load)
                .sum::<Option<f64>>()
                .map(|total| total / s.cpus.len() as f64)
                .or(fallback);
        }
    }
}

fn system_times() -> Option<(u64, u64)> {
    use windows::Win32::Foundation::FILETIME;
    let [mut idle, mut kernel, mut user] = [FILETIME::default(); 3];
    // SAFETY: each output points to separate live FILETIME storage.
    unsafe {
        GetSystemTimes(
            Some(&raw mut idle),
            Some(&raw mut kernel),
            Some(&raw mut user),
        )
    }
    .ok()?;
    let ticks = |t: FILETIME| u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime);
    Some((ticks(idle), ticks(kernel).checked_add(ticks(user))?))
}

fn busy_fraction((old_idle, old_total): (u64, u64), (idle, total): (u64, u64)) -> Option<f64> {
    let elapsed = total.checked_sub(old_total)?;
    let active = elapsed.checked_sub(idle.checked_sub(old_idle)?)?;
    (elapsed > 0).then_some(100. * active as f64 / elapsed as f64)
}

fn instance_key(name: &str) -> Option<(u16, u32)> {
    let (group, number) = name.split_once(',')?;
    Some((group.parse().ok()?, number.parse().ok()?))
}

// Each record has its own byte length and a variable number of affinity masks.
fn packages() -> Option<HashMap<(u16, u32), u32>> {
    let mut size = 0;
    // SAFETY: the size query takes a null buffer. The second call gets at least
    // the requested bytes, aligned for Info. No references outlive the storage.
    let mut data = unsafe {
        let _ = GetLogicalProcessorInformationEx(RelationProcessorPackage, None, &mut size);
        if size == 0 {
            return None;
        }
        let mut data = vec![Info::default(); (size as usize).div_ceil(size_of::<Info>())];
        GetLogicalProcessorInformationEx(
            RelationProcessorPackage,
            Some(data.as_mut_ptr()),
            &mut size,
        )
        .ok()?;
        data
    };
    let base = data.as_mut_ptr().cast::<u8>();
    let mut offset = 0;
    let mut package = 0;
    let mut result = HashMap::new();
    const MASKS: usize =
        offset_of!(Info, Anonymous) + offset_of!(PROCESSOR_RELATIONSHIP, GroupMask);
    while offset + MASKS <= size as usize {
        // SAFETY: only read the fixed header until the variable part has been validated.
        let (length, count) = unsafe {
            let record = base.add(offset).cast::<Info>();
            let len = (&raw const (*record).Size).read_unaligned();
            let count = (&raw const (*record).Anonymous.Processor.GroupCount).read_unaligned();
            (len as usize, count as usize)
        };
        if length > size as usize - offset || length < MASKS + count * size_of::<GROUP_AFFINITY>() {
            return None;
        }
        for i in 0..count {
            // SAFETY: the complete mask is within this validated record.
            let mask = unsafe {
                base.add(offset + MASKS)
                    .cast::<GROUP_AFFINITY>()
                    .add(i)
                    .read_unaligned()
            };
            for cpu in 0..usize::BITS {
                if mask.Mask & (1 << cpu) != 0 {
                    result.insert((mask.Group, cpu), package);
                }
            }
        }
        offset += length;
        package += 1;
    }
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_group_fallback_uses_real_time_and_rejects_resets() {
        assert_eq!(busy_fraction((50, 100), (60, 140)), Some(75.));
        assert_eq!(busy_fraction((50, 100), (50, 100)), None);
        assert_eq!(busy_fraction((50, 100), (10, 110)), None);
        assert_eq!(busy_fraction((50, 100), (80, 120)), None);
    }

    #[test]
    fn aggregate_pdh_instances_are_excluded() {
        assert_eq!(instance_key("0,0"), Some((0, 0)));
        assert_eq!(instance_key("1,23"), Some((1, 23)));
        assert_eq!(instance_key("0,_Total"), None);
        assert_eq!(instance_key("_Total"), None);
    }
}
