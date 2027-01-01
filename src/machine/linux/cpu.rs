use super::*;

#[derive(Clone, Copy, Default)]
struct Ticks {
    total: u64,
    idle: u64,
}

impl Ticks {
    fn parse(mut fields: std::str::SplitWhitespace<'_>) -> Option<Self> {
        // The ninth and tenth counters (guest time) already contribute to user and nice.
        let mut ticks = Self::default();
        for i in 0..8 {
            let value = fields.next()?.parse().ok()?;
            ticks.total = ticks.total.checked_add(value)?;
            if i == 3 || i == 4 {
                ticks.idle += value;
            }
        }
        Some(ticks)
    }

    fn delta(self, prev: Self) -> Option<(u64, f64)> {
        let total = self.total.checked_sub(prev.total)?;
        let idle = self.idle.saturating_sub(prev.idle);
        (total > 0).then(|| {
            (
                total,
                100.0 * total.saturating_sub(idle) as f64 / total as f64,
            )
        })
    }
}

#[derive(Default)]
pub(super) struct Processors {
    last: HashMap<Option<u32>, Ticks>,
    energy: HashMap<PathBuf, u64>,
}

impl Processors {
    pub(super) fn sample(&mut self, s: &mut Snapshot, elapsed: f64) -> Option<u64> {
        let delta = self.loads(s, &read("/proc/stat"));
        let models = models(&read("/proc/cpuinfo"));
        let board = read("/sys/firmware/devicetree/base/model");
        for c in &mut s.cpus {
            if let Some(meta) = models.get(&c.id) {
                c.name.clone_from(&meta.name);
                c.mhz = meta.mhz;
                c.package = meta.package;
            }
            if c.name.is_empty() {
                c.name = cpu_name(&board);
            }
            let base = PathBuf::from(format!("/sys/devices/system/cpu/cpu{}", c.id));
            if c.package.is_none() {
                c.package = number(base.join("topology/physical_package_id"))
                    .and_then(|id| u32::try_from(id).ok());
            }
            if let Some(khz) = number(base.join("cpufreq/scaling_cur_freq")).filter(|n| *n > 0) {
                c.mhz = Some(khz as f64 / 1000.0);
            }
        }
        s.temp = hottest();
        s.watts = self.package_watts(elapsed);
        delta
    }

    fn loads(&mut self, s: &mut Snapshot, stat: &str) -> Option<u64> {
        let mut total = None;
        let mut next = HashMap::new();
        for line in stat.lines() {
            let Some(line) = line.strip_prefix("cpu") else {
                break;
            };
            let mut fields = line.split_whitespace();
            let id = if line.starts_with(char::is_whitespace) {
                None
            } else if let Some(id) = fields.next().and_then(|s| s.parse::<u32>().ok()) {
                Some(id)
            } else {
                continue;
            };
            let Some(now) = Ticks::parse(fields) else {
                continue;
            };
            let delta = self.last.get(&id).and_then(|prev| now.delta(*prev));
            let load = delta.map(|(_, pct)| pct);
            if let Some(id) = id {
                s.cpus.push(Cpu {
                    id,
                    load,
                    ..Default::default()
                });
            } else {
                s.cpu = load;
                total = delta.map(|(ticks, _)| ticks);
            }
            next.insert(id, now);
        }
        self.last = next;
        total
    }

    fn package_watts(&mut self, elapsed: f64) -> Option<f64> {
        // RAPL may expose the same package through both MMIO and MSR.
        let mut zones = entries("/sys/class/powercap")
            .map(|e| e.path())
            .collect::<Vec<_>>();
        zones.sort();
        let mut packages = HashMap::new();
        for path in zones {
            let label = read(path.join("name"));
            if label.starts_with("package-")
                && let Some(uj) = number(path.join("energy_uj"))
            {
                packages.entry(label).or_insert((path, uj));
            }
        }
        let now: HashMap<_, _> = packages.into_values().collect();
        let prev = std::mem::replace(&mut self.energy, now);
        if self.energy.is_empty() {
            // The AMD family 15h driver publishes current package power directly.
            return entries("/sys/class/hwmon")
                .filter(|d| read(d.path().join("name")).trim() == "fam15h_power")
                .filter_map(|d| number(d.path().join("power1_input")))
                .map(|uw| uw as f64 / 1e6)
                .reduce(|a, b| a + b);
        }
        if prev.len() != self.energy.len() {
            return None;
        }
        self.energy
            .iter()
            .map(|(path, &uj)| rate(uj, prev.get(path).copied(), elapsed).map(|uw| uw / 1e6))
            .sum()
    }
}

fn models(cpuinfo: &str) -> HashMap<u32, Cpu> {
    let mut models = HashMap::new();
    let mut id = None;
    for (key, value) in cpuinfo.lines().filter_map(|line| line.split_once(':')) {
        let value = value.trim();
        if key.trim() == "processor" {
            id = value.parse::<u32>().ok();
            continue;
        }
        let Some(id) = id else { continue };
        let cpu: &mut Cpu = models.entry(id).or_default();
        match key.trim() {
            "physical id" => cpu.package = value.parse().ok(),
            "model name" | "cpu" => cpu.name = cpu_name(value),
            "cpu MHz" => {
                cpu.mhz = value
                    .parse::<f64>()
                    .ok()
                    .filter(|v| v.is_finite() && *v > 0.0)
            }
            _ => {}
        }
    }
    models
}

fn hottest() -> Option<f64> {
    let zones = entries("/sys/class/thermal").filter_map(|entry| {
        let zone = entry.path();
        if !zone
            .file_name()?
            .as_encoded_bytes()
            .starts_with(b"thermal_zone")
        {
            return None;
        }
        let name = read(zone.join("type")).trim().to_ascii_lowercase();
        if name.starts_with("cpu") || name == "x86_pkg_temp" {
            number(zone.join("temp"))
        } else {
            None
        }
    });
    let packages = entries("/sys/class/hwmon").flat_map(|hw| {
        entries(hw.path()).filter_map(|entry| {
            let file = entry.file_name();
            let sensor = file.to_str()?.strip_suffix("_label")?;
            if !sensor.starts_with("temp") {
                return None;
            }
            let name = read(entry.path());
            if name.starts_with("Package id ") || matches!(name.trim(), "Tctl" | "Tdie") {
                number(entry.path().with_file_name(format!("{sensor}_input")))
            } else {
                None
            }
        })
    });
    zones
        .chain(packages)
        .filter(|v| *v < 200_000)
        .max()
        .map(|temp| temp as f64 / 1000.)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sparse_cpus_and_hotplug_never_shift_histories() {
        let mut reader = Processors::default();
        let mut first = Snapshot::default();
        reader.loads(
            &mut first,
            "cpu 1 2 3 4 5 6 7 8 9 10\ncpu1 8 0 0 2 0 0 0 0\ncpu5 2 0 0 8 0 0 0 0",
        );
        assert_eq!(first.cpu, None);
        assert_eq!(first.cpus[1].id, 5);
        let mut next = Snapshot::default();
        let total = reader.loads(
            &mut next,
            "cpu 11 2 3 84 15 6 7 8 14 20\ncpu5 3 0 0 11 0 0 0 0\ncpu300 3 0 0 11 0 0 0 0",
        );
        assert_eq!(total, Some(100));
        assert_eq!(next.cpu, Some(10.0));
        assert_eq!((next.cpus[0].id, next.cpus[0].load), (5, Some(25.0)));
        assert_eq!((next.cpus[1].id, next.cpus[1].load), (300, None));
        let mut last = Snapshot::default();
        reader.loads(&mut last, "cpu1 18 0 0 12 0 0 0 0");
        assert_eq!(last.cpus[0].load, None);
        assert_eq!(last.cpu, None);
    }

    #[test]
    fn cpu_metadata_and_multiple_packages() {
        let data = models(
            "processor: 1\nmodel name: Xeon(R) A\nphysical id: 2\nprocessor: 7\nmodel name: Xeon B\nphysical id: 4\ncpu MHz: 2025.50",
        );
        assert_eq!(data[&1].name, "Xeon A");
        assert_eq!(data[&1].package, Some(2));
        assert_eq!(data[&7].package, Some(4));
        assert_eq!(data[&7].mhz, Some(2025.5));
        assert_eq!(
            cpu_name("NVIDIA Jetson AGX Orin\0"),
            "NVIDIA Jetson AGX Orin"
        );
        assert_eq!(cpu_name(""), std::env::consts::ARCH);
    }

    #[test]
    fn empty_or_corrupt_cpu_statistics() {
        let mut reader = Processors::default();
        for line in ["", "cpu 1", "cpu0 1 2 3 bad 5 6 7 8"] {
            let mut s = Snapshot::default();
            assert_eq!(reader.loads(&mut s, line), None);
            assert!(s.cpus.is_empty());
        }
    }
}
