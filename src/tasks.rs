use crate::{
    gpu::Gpu,
    model::{Process, Snapshot},
};
use std::{
    cmp::Ordering,
    collections::{HashMap, HashSet},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Field {
    Name,
    Pid,
    #[default]
    Cpu,
    Ram,
    GpuLoad,
    Vram,
    Shared,
    Read,
    Write,
    Tcp,
    Graphics,
}
use Field::*;

impl Field {
    pub const ALL: [Self; 11] = [
        Name, Pid, Cpu, Ram, GpuLoad, Vram, Shared, Read, Write, Tcp, Graphics,
    ];

    pub fn key(self) -> char {
        b"apcmgvidwnu"[self as usize] as char
    }

    pub fn label(self) -> &'static str {
        match self {
            Name => "App",
            Pid => "PID",
            Cpu => "CPU",
            Ram => "RAM",
            GpuLoad => "GPU",
            Vram => "VRAM",
            Shared => "iGPU",
            Read if cfg!(windows) => "I/O Read",
            Write if cfg!(windows) => "I/O Write",
            Read => "Read",
            Write => "Write",
            Tcp => {
                if cfg!(target_os = "linux") {
                    "TCP"
                } else {
                    "NET"
                }
            }
            Graphics => "GPU RAM",
        }
    }

    pub fn heading(self, s: &Snapshot) -> &'static str {
        if self == Tcp && s.net {
            "NET"
        } else {
            self.label()
        }
    }

    pub fn available(self, devices: &[Gpu]) -> bool {
        match self {
            Shared => devices.iter().any(|g| g.shared) && devices.iter().any(|g| !g.shared),
            GpuLoad => !devices.is_empty(),
            Vram => devices.iter().any(|g| {
                !g.shared && (g.total.is_some() || g.clients.values().any(|c| c.memory.is_some()))
            }),
            Tcp => !cfg!(windows) || crate::actions::privileged(),
            Graphics => devices.iter().any(|g| g.shared_counters),
            _ => true,
        }
    }
}

pub type Id = (u32, u64);

impl Process {
    pub fn id(&self) -> Id {
        (self.pid, self.start)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct Key(pub Id, pub bool);

#[derive(Debug)]
pub struct Row {
    pub key: Key,
    pub title: String,
    pub members: Vec<usize>,
    pub child: bool,
    pub rss: bool,
    values: [Option<f64>; Field::ALL.len()],
}

impl Row {
    pub fn get(&self, field: Field) -> Option<f64> {
        self.values[field as usize]
    }

    fn new(ps: &[Process], key: Key, members: Vec<usize>, devices: &[Gpu], child: bool) -> Self {
        let p = members
            .iter()
            .map(|&i| &ps[i])
            .find(|p| p.id() == key.0)
            .unwrap_or(&ps[members[0]]);
        let mut title = p.name.clone();
        if let Some(name) = p.exe.file_name().and_then(|s| s.to_str())
            && name.starts_with(&title)
        {
            title = name.to_string();
        }
        let mut values = [None; Field::ALL.len()];
        let mut add = |field: Field, value: Option<f64>| {
            if let Some(v) = value {
                *values[field as usize].get_or_insert(0.) += v;
            }
        };
        let mut rss = false;
        add(Pid, Some(p.pid as f64));
        for &idx in &members {
            let m = &ps[idx];
            rss |= m.rss;
            add(Cpu, m.cpu);
            add(Ram, m.ram.map(|v| v as f64));
            add(Read, m.read);
            add(Write, m.write);
            add(Tcp, m.rx);
            add(Tcp, m.tx);
        }
        let separate = Shared.available(devices);
        for g in devices {
            let field = if separate && g.shared {
                Shared
            } else {
                GpuLoad
            };
            if g.shared_counters {
                for value in members
                    .iter()
                    .filter_map(|&i| g.shared_bytes.get(&ps[i].pid))
                {
                    *values[Graphics as usize].get_or_insert(0.) += *value as f64;
                }
            }
            let mut sum = None;
            for client in members.iter().filter_map(|&i| g.clients.get(&ps[i].pid)) {
                if let Some(load) = client.load {
                    *sum.get_or_insert(0.) += load;
                }
                if !g.shared
                    && let Some(bytes) = client.memory
                {
                    *values[Vram as usize].get_or_insert(0.) += bytes as f64;
                }
            }
            if let Some(load) = sum {
                let value = &mut values[field as usize];
                *value = Some(value.unwrap_or(0.).max(load).min(100.));
            }
        }
        values[Cpu as usize] = values[Cpu as usize].map(|c| c.min(100.));
        Self {
            key,
            title,
            members,
            child,
            rss,
            values,
        }
    }
}

#[derive(Default)]
pub struct Table {
    pub flat: bool,
    pub filter: String,
    pub sort: Field,
    pub asc: bool,
    pub expanded: HashSet<Id>,
    pub rows: Vec<Row>,
    pub cursor: usize,
    pub offset: usize,
    pub visible: usize,
    pub selected: Option<Key>,
}

impl Table {
    pub fn reset(&mut self) {
        self.cursor = 0;
        self.offset = 0;
        self.selected = None;
    }
    pub fn choose(&mut self, field: Field) {
        self.asc = if self.sort == field {
            !self.asc
        } else {
            matches!(field, Name | Pid)
        };
        self.sort = field;
        self.reset();
    }
    pub fn move_to(&mut self, pos: usize) {
        self.cursor = pos.min(self.rows.len().saturating_sub(1));
        self.selected = self.rows.get(self.cursor).map(|r| r.key);
        self.follow();
    }
    pub fn follow(&mut self) {
        let count = self.visible.max(1);
        self.cursor = self.cursor.min(self.rows.len().saturating_sub(1));
        self.offset = self
            .offset
            .min(self.rows.len().saturating_sub(count))
            .min(self.cursor)
            .max((self.cursor + 1).saturating_sub(count));
    }

    pub fn rebuild(&mut self, s: &Snapshot, devices: &[Gpu], gpu_only: bool) {
        let ps = &s.processes;
        let by_pid: HashMap<_, _> = ps.iter().map(|p| (p.pid, p)).collect();
        self.expanded
            .retain(|&(pid, start)| by_pid.get(&pid).is_some_and(|p| p.start == start));
        let query = self.filter.to_lowercase();
        let target = query.parse::<u32>().ok();
        let grouped = !self.flat && target.is_none();
        let mut groups: HashMap<Id, Vec<usize>> = HashMap::new();
        for (index, p) in ps.iter().enumerate() {
            if target.is_some_and(|id| id != p.pid)
                || gpu_only && !devices.iter().any(|g| g.clients.contains_key(&p.pid))
            {
                continue;
            }
            let mut root = p;
            if grouped && !p.exe.as_os_str().is_empty() && p.owner.is_some() {
                for _ in 0..ps.len() {
                    let Some(&parent) = by_pid.get(&root.parent) else {
                        break;
                    };
                    if parent.pid == root.pid
                        || parent.exe != p.exe
                        || parent.owner != p.owner
                        || parent.start > root.start
                    {
                        break;
                    }
                    root = parent;
                }
            }
            groups.entry(root.id()).or_default().push(index);
        }

        let compare = |a: &Row, b: &Row| {
            let order = if self.sort == Name {
                a.title.cmp(&b.title)
            } else {
                match (a.get(self.sort), b.get(self.sort)) {
                    (Some(x), Some(y)) => x.total_cmp(&y),
                    (None, None) => Ordering::Equal,
                    (Some(_), None) => return Ordering::Less,
                    (None, Some(_)) => return Ordering::Greater,
                }
            };
            (if self.asc { order } else { order.reverse() })
                .then_with(|| {
                    b.get(Ram)
                        .partial_cmp(&a.get(Ram))
                        .unwrap_or(Ordering::Equal)
                })
                .then(a.key.0.cmp(&b.key.0))
        };
        let mut rows: Vec<_> = groups
            .into_iter()
            .map(|(root, members)| Row::new(ps, Key(root, grouped), members, devices, false))
            .filter(|row| {
                query.is_empty()
                    || target.is_some()
                    || row.title.to_lowercase().contains(&query)
                    || row.members.iter().any(|&i| {
                        let p = &ps[i];
                        p.name.to_lowercase().contains(&query)
                            || p.exe.file_name().is_some_and(|file| {
                                file.to_string_lossy().to_lowercase().contains(&query)
                            })
                    })
            })
            .collect();
        rows.sort_unstable_by(compare);
        self.rows.clear();
        for row in rows {
            if row.members.len() > 1 && self.expanded.contains(&row.key.0) {
                let mut children: Vec<_> = row
                    .members
                    .iter()
                    .map(|&i| Row::new(ps, Key(ps[i].id(), false), vec![i], devices, true))
                    .collect();
                children.sort_unstable_by(compare);
                self.rows.push(row);
                self.rows.extend(children);
            } else {
                self.rows.push(row);
            }
        }
        if let Some(key) = self.selected {
            self.cursor = self
                .rows
                .iter()
                .position(|r| r.key == key)
                .unwrap_or(self.cursor);
        }
        self.follow();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gpu::Client;
    fn jobs() -> Snapshot {
        let processes = [(10, 0), (20, 0), (21, 20)]
            .into_iter()
            .map(|(pid, parent)| Process {
                pid,
                parent,
                owner: Some("42".into()),
                exe: "worker".into(),
                name: "worker".into(),
                start: pid as u64,
                ..Default::default()
            })
            .collect();
        let gpus = [(20, 12, 85.), (21, 20, 40.)]
            .into_iter()
            .map(|(pid, memory, load)| Gpu {
                clients: HashMap::from([(
                    pid,
                    Client {
                        memory: Some(memory),
                        load: Some(load),
                    },
                )]),
                ..Default::default()
            })
            .collect();
        Snapshot {
            processes,
            gpus,
            ..Default::default()
        }
    }
    #[test]
    fn separate_jobs_expand_and_filter_exact_pid() {
        let s = jobs();
        let mut t = Table::default();
        t.choose(Vram);
        t.rebuild(&s, &s.gpus, false);
        assert_eq!(t.rows.len(), 2);
        assert_eq!(t.rows[0].get(Vram), Some(32.));
        assert_eq!(t.rows[0].get(GpuLoad), Some(85.));
        t.expanded.insert((20, 20));
        t.rebuild(&s, &s.gpus, false);
        assert_eq!(t.rows.len(), 4);
        assert_eq!(t.rows[1].members, [2]);
        assert!(t.rows[1].child);
        t.filter = "21".into();
        t.rebuild(&s, &s.gpus, false);
        assert_eq!(t.rows.len(), 1);
        assert_eq!(t.rows[0].members, [2]);
    }
    #[test]
    fn selected_adapter_only_and_no_dedicated_ram_for_shared() {
        let mut s = jobs();
        s.gpus[1].shared = true;
        let mut t = Table::default();
        t.rebuild(&s, &s.gpus[1..], true);
        assert_eq!(t.rows.len(), 1);
        assert_eq!(t.rows[0].members, [2]);
        assert_eq!(t.rows[0].get(Pid), Some(21.));
        assert_eq!(t.rows[0].get(Vram), None);
        assert_eq!(t.rows[0].get(GpuLoad), Some(40.));
        t.rebuild(&s, &[], true);
        assert!(t.rows.is_empty());
    }
}
