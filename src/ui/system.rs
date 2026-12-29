use super::*;
use crate::model::Cpu;
use std::collections::BTreeMap;

pub(super) fn packages(s: &Snapshot) -> Vec<(String, Vec<&Cpu>)> {
    let mut map = BTreeMap::<Option<u32>, Vec<&Cpu>>::new();
    for cpu in &s.cpus {
        map.entry(cpu.package).or_default().push(cpu);
    }
    map.into_iter()
        .map(|(id, cores)| {
            let name = cores[0].name.as_str();
            let label = match id {
                Some(n) => format!("Package {n}  ·  {name}"),
                None if name.is_empty() => "Logical processors".into(),
                None => name.to_owned(),
            };
            (label, cores)
        })
        .collect()
}

enum Line<'a> {
    Section(&'static str, String, Color),
    Text(String, Color),
    Cores(Vec<&'a Cpu>),
    Space,
    Graph([(Metric<'a>, &'static str, Color); 2], u16),
}

impl Line<'_> {
    fn height(&self) -> usize {
        match self {
            Self::Graph(_, h) => usize::from(*h),
            _ => 1,
        }
    }
}

impl Canvas<'_> {
    pub(super) fn system(
        &mut self,
        r: Rect,
        view: &View,
        scroll: &mut usize,
        max_scroll: &mut usize,
    ) {
        use Line::*;
        let s = &view.s;
        let id_width = s
            .cpus
            .iter()
            .map(|c| c.id.to_string().len())
            .max()
            .unwrap_or(0)
            .max(2);
        let columns = ((usize::from(r.width) - 1) / (id_width + 16)).max(1);
        let packages = packages(s);
        let multiple = packages.len() > 1;
        let model = if multiple {
            format!("{} packages", packages.len())
        } else {
            s.cpus
                .first()
                .map(|cpu| cpu.name.clone())
                .unwrap_or_default()
        };
        let mut lines = vec![Section("CPU", format!("{model}    {}", pct(s.cpu)), ICE)];
        if s.cpus.is_empty() {
            lines.push(Text("No logical processor readings".into(), SOFT));
        } else {
            let power = s.watts.map_or_else(
                || "Package power unavailable".into(),
                |w| format!("{w:.1} W package"),
            );
            lines.push(Text(
                format!(
                    "{} avg   {}   {power}",
                    charts::frequency(s),
                    reading(s.temp, "°C")
                ),
                SOFT,
            ));
        }
        for (label, cores) in packages {
            if multiple {
                lines.push(Text(label, ICE));
            }
            for group in cores.chunks(columns) {
                lines.push(Cores(group.to_vec()));
            }
        }
        lines.push(Space);

        let m = &s.memory;
        lines.push(Section(
            "Memory",
            format!(
                "{} / {}    {}",
                bytes(Some(m.used)),
                bytes(Some(m.total)),
                pct(fraction(m.used, m.total))
            ),
            LILAC,
        ));
        lines.push(Text(
            format!(
                "Available  {}    Cache  {}",
                bytes(Some(m.available)),
                bytes(m.cached)
            ),
            TEXT,
        ));
        let mut swap = format!(
            "Swap  {} / {}",
            bytes(Some(m.swap)),
            bytes(Some(m.swap_total))
        );
        if m.zram.is_some() {
            swap += &format!("    zram  {} in {}", bytes(m.zram), bytes(m.compressed));
        }
        lines.push(Text(swap, LILAC));
        lines.push(Space);

        lines.push(Section(
            "Storage",
            if cfg!(target_os = "linux") {
                "Physical drives   ·   active time".into()
            } else {
                "I/O by source   ·   space by volume".into()
            },
            GOLD,
        ));
        if s.drives.is_empty() && s.volumes.is_empty() {
            lines.push(Text("No drives reported".into(), SOFT));
        }
        for d in &s.drives {
            if !cfg!(target_os = "linux") {
                lines.push(Text(
                    format!(
                        "{}    Read {:<12}  Write {}",
                        d.name,
                        rate(d.read),
                        rate(d.write)
                    ),
                    TEXT,
                ));
                continue;
            }
            lines.push(Text(
                format!(
                    "{}    {}    {}    {}",
                    d.name,
                    d.model,
                    bytes(d.size),
                    reading(d.temp, "°C")
                ),
                GOLD,
            ));
            lines.push(Text(
                format!(
                    "Busy {:<7}   Read {:<12}  Write {}",
                    pct(d.busy),
                    rate(d.read),
                    rate(d.write)
                ),
                TEXT,
            ));
        }
        for v in &s.volumes {
            lines.push(Text(
                format!(
                    "{}  {:<9}   {} available / {}",
                    v.name,
                    v.mount,
                    bytes(Some(v.free)),
                    bytes(Some(v.total))
                ),
                SOFT,
            ));
        }
        lines.push(Space);

        lines.push(Section(
            "Network",
            "Per interface   ·   RX / TX".into(),
            MINT,
        ));
        if s.networks.is_empty() {
            lines.push(Text("No active network interfaces".into(), SOFT));
        }
        for n in &s.networks {
            let mark = if n.name == s.iface {
                self.icon("\u{eab6} ", "› ")
            } else {
                "  "
            };
            let kind = match n.physical {
                Some(true) => "physical",
                Some(false) => "virtual",
                None => "",
            };
            lines.push(Text(
                format!(
                    "{mark}{:<16} ↓ {:<12} ↑ {:<12} {kind}",
                    fit(&n.name, 16),
                    rate(n.rx),
                    rate(n.tx)
                ),
                TEXT,
            ));
        }
        lines.push(Space);

        if !s.drives.is_empty() || !s.networks.is_empty() {
            lines.push(Section(
                "Transfer history",
                "60s    ·    top scale per graph".into(),
                GOLD,
            ));
            lines.push(Space);
            let remaining = usize::from(r.height).saturating_sub(lines.len());
            let h = if (10..12).contains(&remaining) { 5 } else { 6 };
            if !s.drives.is_empty() {
                lines.push(Graph(
                    [(Metric::Read, "Read", ICE), (Metric::Write, "Write", LILAC)],
                    h,
                ));
            }
            if !s.networks.is_empty() {
                lines.push(Graph(
                    [
                        (Metric::Rx(&s.iface), "Download", MINT),
                        (Metric::Tx(&s.iface), "Upload", GOLD),
                    ],
                    h,
                ));
            }
        }
        if !s.gpus.is_empty() {
            lines.push(Space);
            let count = match s.gpus.len() {
                1 => "1 adapter".into(),
                n => format!("{n} adapters"),
            };
            lines.push(Section("GPU", count, MINT));
            for (i, g) in s.gpus.iter().enumerate() {
                lines.push(Text(format!("{}   {}   {}", i + 1, g.name, g.id), MINT));
                lines.push(Text(
                    format!(
                        "    {}    {}   {}   {}",
                        pct(g.load),
                        charts::memory_label(g),
                        reading(g.temp, "°C"),
                        g.state
                    ),
                    SOFT,
                ));
            }
        }
        *max_scroll = lines
            .iter()
            .map(Line::height)
            .sum::<usize>()
            .saturating_sub(r.height as usize);
        *scroll = (*scroll).min(*max_scroll);
        let mut y = i32::from(r.y) - *scroll as i32;
        for line in lines {
            let top = y;
            y += line.height() as i32;
            if y <= i32::from(r.y) {
                continue;
            }
            if top >= i32::from(r.bottom()) {
                break;
            }
            let row = top.max(i32::from(r.y)) as u16;
            match line {
                Section(name, info, color) => {
                    self.fill(Rect::new(r.x, row, r.width, 1), BAND);
                    let icon = self.metric_icon(name);
                    let label = if icon.is_empty() {
                        name.to_owned()
                    } else {
                        format!("{icon}  {name}")
                    };
                    let n = self.pill(r.x + 1, row, &label, BG, color, BAND);
                    let room = r.width.saturating_sub(n + 4);
                    self.right(r.right() - 1, row, room, &fit(&info, room), TEXT);
                }
                Text(label, color) => {
                    self.put(r.x + 1, row, r.width - 2, &fit(&label, r.width - 2), color)
                }
                Cores(items) => {
                    let stride = (r.width - 1) / columns as u16;
                    for (i, c) in items.iter().enumerate() {
                        let x = r.x + 1 + i as u16 * stride;
                        self.put(
                            x,
                            row,
                            id_width as u16,
                            &format!("{:>id_width$}", c.id),
                            SOFT,
                        );
                        let bar = x + id_width as u16 + 1;
                        let n = (c.load.unwrap_or(0.).clamp(0., 100.) * 0.08).round() as u16;
                        self.put(bar, row, 8, "▮▮▮▮▮▮▮▮", GRID);
                        self.put(bar, row, n, &"▮".repeat(n as usize), ICE);
                        self.right(bar + 14, row, 6, &pct(c.load), TEXT);
                    }
                }
                Graph(pair, h) => {
                    let split = r.x + r.width.div_ceil(2);
                    let bounds = [(r.x, split - r.x - 1), (split, r.right() - split)];
                    for ((metric, name, color), (x, w)) in pair.into_iter().zip(bounds) {
                        let values = view.history.trace(metric);
                        let tile = charts::Tile {
                            label: name.into(),
                            now: rate(values[59]),
                            detail: format!("0 to {}", rate(Some(charts::scale(&values)))),
                            color,
                            metric,
                        };
                        self.tile(x, top, w, h, &tile, view);
                    }
                }
                Space => {}
            }
        }
    }
}
