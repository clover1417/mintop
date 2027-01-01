use super::*;
use crate::gpu::Gpu;

pub(super) fn memory_label(g: &Gpu) -> String {
    if g.shared {
        return "Shared RAM".into();
    }
    match (g.used, g.total) {
        (Some(u), Some(t)) => format!("{} / {} MiB", mib(u), mib(t)),
        (None, Some(t)) => format!("{} MiB total", mib(t)),
        (Some(u), None) => format!("{} MiB used", mib(u)),
        _ => "Memory unavailable".into(),
    }
}

pub(super) fn frequency(s: &Snapshot) -> String {
    let mut count = 0;
    let mut sum = 0.;
    for mhz in s.cpus.iter().filter_map(|c| c.mhz) {
        count += 1;
        sum += mhz;
    }
    if count > 0 {
        format!("{:.2} GHz", sum / f64::from(count) / 1000.)
    } else {
        "-".into()
    }
}

pub(super) fn scale(values: &[Option<f64>; 60]) -> f64 {
    let peak = values.iter().flatten().copied().fold(1024., f64::max);
    2f64.powf(peak.log2().ceil())
}

pub(super) fn clients(g: &Gpu) -> String {
    match g.clients.len() {
        0 if !g.client_status.is_empty() => g.client_status.clone(),
        1 => "1 client".into(),
        n => format!("{n} clients"),
    }
}
fn short_name(name: &str) -> &str {
    name.trim_start_matches("NVIDIA GeForce ")
        .trim_start_matches("NVIDIA ")
        .trim_end_matches(" Laptop GPU")
        .trim_end_matches(" Graphics")
}

fn brand(g: &Gpu) -> &str {
    match g.name.split_whitespace().next() {
        Some(name @ ("Intel" | "NVIDIA" | "AMD" | "Apple")) => name,
        _ if g.shared => "iGPU",
        _ => "GPU",
    }
}

pub(super) struct Tile<'a> {
    pub label: String,
    pub now: String,
    pub detail: String,
    pub color: Color,
    pub metric: Metric<'a>,
}

impl Canvas<'_> {
    pub(super) fn metric_icon(&self, label: &str) -> &'static str {
        if !self.nerd {
            return "";
        }
        match label {
            "CPU" => "\u{f4bc}",
            "RAM" | "Memory" => "\u{efc5}",
            "VRAM" => "\u{f061a}",
            "Read" | "Storage" => "\u{f02ca}",
            "Write" => "\u{f040}",
            "Network" => "\u{f06f3}",
            "Download" => "\u{f019}",
            "Upload" => "\u{f093}",
            "Transfer history" => "\u{f012a}",
            "Encode" => "\u{f03d}",
            "Decode" => "\u{f008}",
            "Intel" => "\u{f035b}",
            _ => "\u{f0fb2}",
        }
    }

    pub(super) fn tile(&mut self, x: u16, y: i32, w: u16, h: u16, t: &Tile, view: &View) {
        let top = i32::from(CONTENT_TOP);
        let bottom = i32::from(self.rect.height - 1);
        let end = y + i32::from(h);
        if end <= top || y >= bottom {
            return;
        }
        let visible = Rect::new(
            x,
            y.max(top) as u16,
            w,
            (end.min(bottom) - y.max(top)) as u16,
        );
        self.fill(visible, self.surface(self.theme.panel));
        self.frame_box(
            visible,
            self.theme.edge(t.color, self.transparent),
            self.surface(self.theme.background),
            y >= top,
            end <= bottom,
        );
        let values = view.history.trace(t.metric);
        let transfer = matches!(
            t.metric,
            Metric::Read | Metric::Write | Metric::Rx(_) | Metric::Tx(_)
        );
        if y >= top {
            let row = y as u16;
            let mut label = if self.nerd {
                format!("{}  {}", self.metric_icon(&t.label), t.label)
            } else {
                t.label.clone()
            };
            let mut now = t.now.clone();
            if width(&label) + width(&now) + 7 > w {
                now = now.replace(" / ", "/");
            }
            let now = fit(&now, w - 8);
            let room = w - 7 - width(&now);
            if width(&label) > room {
                label = fit(&t.label, room);
            }
            let (fg, fill) = if self.theme.multicolor || matches!(t.metric, Metric::Vram(_)) {
                (self.theme.background, t.color)
            } else {
                (self.theme.accent, self.theme.header)
            };
            let start = x
                + 2
                + self.pill(
                    x + 2,
                    row,
                    &label,
                    fg,
                    fill,
                    self.surface(self.theme.background),
                );
            let right = x + w - 2 - width(&now);
            self.put(
                right - 1,
                row,
                width(&now) + 2,
                &format!(" {now} "),
                Style::new()
                    .fg(self.theme.text)
                    .bg(self.surface(self.theme.background))
                    .bold(),
            );
            if !transfer
                && right > start + 3
                && let Some(v) = values[59]
            {
                let n = (v.min(100.) * f64::from(right - start - 1) / 100.).round() as u16;
                self.put(
                    start,
                    row,
                    n,
                    &"━".repeat(n as usize),
                    Style::new()
                        .fg(t.color)
                        .bg(self.surface(self.theme.background)),
                );
            }
        }
        if (top..bottom).contains(&(y + 1)) {
            let detail = if width(&t.detail) > w - 4 {
                t.detail.replace("  ", " ")
            } else {
                t.detail.clone()
            };
            self.put(x + 2, (y + 1) as u16, w - 4, &detail, self.theme.quiet);
        }
        let graph_top = y + 2;
        let graph_end = end - 1;
        if h <= 3 || graph_top >= bottom || graph_end <= top {
            return;
        }
        let mut plot = Plot {
            area: Rect::new(x + 1, graph_top.max(top) as u16, w - 2, h - 3),
            color: t.color,
            panel: self.surface(self.theme.panel),
            scale: if transfer { scale(&values) } else { 100. },
            values,
        };
        if graph_top >= top && graph_end <= bottom {
            self.graph(plot);
        } else {
            plot.area.y = 0;
            let mut buf = Buffer::empty(plot.area);
            plot.blocks(&mut buf, &self.theme);
            for row in graph_top.max(top)..graph_end.min(bottom) {
                for col in plot.area.x..plot.area.right() {
                    self.b[(col, row as u16)] = buf[(col, (row - graph_top) as u16)].clone();
                }
            }
        }
    }

    fn tiles(
        &mut self,
        y: u16,
        cols: u16,
        h: u16,
        tiles: &[Tile],
        view: &View,
        tasks: bool,
    ) -> u16 {
        let span = u32::from(self.rect.width - 1);
        for (i, tile) in tiles.iter().enumerate() {
            let col = i as u16 % cols;
            let count = cols.min(tiles.len() as u16 - i as u16 + col);
            let boundary = |n: u16| (u32::from(n) * span / u32::from(count)) as u16;
            let x = 1 + boundary(col);
            let w = boundary(col + 1) - x;
            let row = y + i as u16 / cols * h;
            self.tile(x, i32::from(row), w, h, tile, view);
            if tasks {
                let page = if i < 2 { Page::System } else { Page::Gpu };
                self.hits
                    .push((Rect::new(x, row, w, h), Action::Page(page)));
            }
        }
        y + (tiles.len() as u16).div_ceil(cols) * h
    }

    fn metrics<'a>(&self, view: &'a View, i: usize, inner: u16, gpu_only: bool) -> Vec<Tile<'a>> {
        let s = &view.s;
        let full = inner >= 33;
        let icons = full && self.nerd;
        let (temp, power, clock) = if icons {
            ("\u{f050f}  ", "\u{f0e7}  ", "\u{f0150}  ")
        } else {
            ("", "", "")
        };
        let mut tiles = Vec::new();
        if !gpu_only {
            let mut detail = format!("{clock}{}  {temp}{}", frequency(s), reading(s.temp, "°C"));
            if let Some(w) = s.watts {
                detail += &format!("  {power}{w:.1} W");
            } else if !s.cpus.is_empty() {
                let count = s.cpus.len();
                if inner < 27 {
                    detail += &format!("  {count}T");
                } else if count == 1 {
                    detail += "  1 thread";
                } else {
                    detail += &format!("  {count} threads");
                }
            }
            tiles.push(Tile {
                label: "CPU".into(),
                now: pct(s.cpu),
                detail,
                color: self.theme.cpu,
                metric: Metric::Cpu,
            });
            let m = &s.memory;
            let gib = |n: u64| n as f64 / (1u64 << 30) as f64;
            let (used, total, free) = (gib(m.used), gib(m.total), gib(m.available));
            let mut ram = format!("{used:.1} / {total:.1} GiB   {free:.1} GiB avail");
            if !full || width(&ram) > inner {
                ram = format!("{used:.1}/{total:.1} GiB  {free:.1} avail");
            }
            if width(&ram) > inner {
                ram = format!("{used:.1}/{total:.1} GiB {free:.1} avail");
            }
            if width(&ram) > inner {
                ram = format!("{used:.0}/{total:.0} GiB {free:.0} avail");
            }
            if m.total == 0 {
                ram = "Memory unavailable".into();
            }
            tiles.push(Tile {
                label: "RAM".into(),
                now: pct(fraction(m.used, m.total)),
                detail: ram,
                color: self.theme.memory,
                metric: Metric::Ram,
            });
        }
        let Some(g) = s.gpus.get(i) else {
            return tiles;
        };
        let mut stats = Vec::new();
        if !g.state.is_empty() {
            stats.push(g.state.clone());
        }
        if g.shared {
            stats.push("Shared RAM".into());
        }
        if let Some(v) = g.temp {
            stats.push(format!("{temp}{v:.0}°C"));
        }
        if let Some(v) = g.power {
            let mut label = format!("{power}{v:.1} W");
            if let Some(limit) = g.limit {
                label += &format!(" / {limit:.0} W");
            }
            stats.push(label);
        } else if let Some(mhz) = g.clock {
            stats.push(format!("{clock}{mhz:.0} MHz"));
        }
        if stats.is_empty() {
            let label = clients(g);
            stats.push(if width(&label) > inner && g.clients.is_empty() {
                "No process data".into()
            } else {
                label
            });
        }
        let name = short_name(&g.name);
        let label = if name.is_empty() { "GPU" } else { name };
        tiles.push(Tile {
            label: label.into(),
            now: pct(g.load),
            detail: stats.join("  "),
            color: self.theme.accent,
            metric: Metric::Gpu(&g.id),
        });
        if !g.shared && (g.total.is_some() || g.used.is_some()) {
            let mut info = Vec::new();
            let unit = if full { " MiB" } else { "" };
            if let Some((total, used)) = g.total.zip(g.used) {
                let free = total
                    .saturating_sub(used)
                    .saturating_sub(g.reserved.unwrap_or(0));
                info.push(format!("{}{unit} free", mib(free)));
            }
            if let Some(r) = g.reserved {
                info.push(format!("{}{unit} reserved", mib(r)));
            }
            if gpu_only
                && self.rect.width >= 112
                && let Some(peak) = view.history.peaks.get(&g.id)
            {
                info.push(format!("peak {} MiB", mib(*peak)));
            }
            tiles.push(Tile {
                label: "VRAM".into(),
                now: memory_label(g),
                detail: info.join(if full { "   " } else { "  " }),
                color: self.theme.vram,
                metric: Metric::Vram(&g.id),
            });
        }
        tiles
    }

    fn stats(&mut self, y: u16, view: &View, i: usize) {
        let s = &view.s;
        let w = self.rect.width;
        let speed = |m| rate(view.history.trace(m)[59]);
        let (read, write) = (speed(Metric::Read), speed(Metric::Write));
        let (rx, tx) = (speed(Metric::Rx(&s.iface)), speed(Metric::Tx(&s.iface)));
        let mut stats = Vec::new();
        if s.gpus.len() > 1 {
            let next = &s.gpus[(i + 1) % s.gpus.len()];
            let load = pct(next.load);
            let label = if s.gpus.len() == 2 && brand(&s.gpus[i]) != brand(next) {
                let name = brand(next);
                let icon = if self.nerd {
                    format!("{}  ", self.metric_icon(name))
                } else {
                    String::new()
                };
                format!("{icon}{name} {load}")
            } else {
                format!("[ {}/{} ]", i + 1, s.gpus.len())
            };
            let short = if next.shared {
                format!("iGPU {load}")
            } else {
                format!("[{}/{}]", i + 1, s.gpus.len())
            };
            stats.push((label, short, self.theme.cpu));
        }
        let disk = self.icon("\u{f02ca}  ", "");
        let net = self.icon("\u{f06f3}  ", "");
        let iface = if w >= 106 && !s.iface.is_empty() {
            format!("{}  ", fit(&s.iface, 20))
        } else {
            String::new()
        };
        stats.push((
            format!("{disk}R {read}  W {write}"),
            format!("R{read} W{write}"),
            self.theme.memory,
        ));
        stats.push((
            format!("{net}{iface}↓ {rx}  ↑ {tx}"),
            format!("↓{rx} ↑{tx}"),
            self.theme.download,
        ));
        if w >= 106 {
            let swap = format!(
                "{}Swap {}",
                self.icon("\u{f04e2} ", ""),
                bytes(Some(s.memory.swap))
            );
            stats.push((swap.clone(), swap, self.theme.vram));
        }
        let gaps = stats.len() as u16 - 1;
        let mut n = stats.iter().map(|(s, _, _)| width(s)).sum::<u16>();
        if n + gaps + 2 > w {
            n = 0;
            for (label, short, _) in &mut stats {
                std::mem::swap(label, short);
                n += width(label);
            }
        }
        let gap = (w.saturating_sub(n + 2) / gaps).clamp(1, 8);
        let mut x = (w.saturating_sub(n + gap * gaps) / 2).max(1);
        for (idx, (label, _, color)) in stats.iter().enumerate() {
            if idx > 0 && gap >= 3 {
                self.put(x - gap / 2 - 1, y, 1, "│", self.theme.line);
            }
            self.put(x, y, width(label), label, self.theme.reading(*color));
            if idx == 0 && s.gpus.len() > 1 {
                self.device_hits(x, y, label);
            }
            x += width(label) + gap;
        }
    }

    fn device_hits(&mut self, x: u16, y: u16, label: &str) {
        let w = width(label);
        let prev = if label.starts_with('[') { w / 2 } else { 0 };
        if prev > 0 {
            self.hits
                .push((Rect::new(x, y, prev, 1), Action::Device(-1)));
        }
        self.hits
            .push((Rect::new(x + prev, y, w - prev, 1), Action::Device(1)));
    }

    fn gpu_overview(&mut self, view: &View, id: &str) -> u16 {
        let s = &view.s;
        let i = selected(s, id);
        let (w, h) = (self.rect.width, self.rect.height);
        let Some(g) = s.gpus.get(i) else {
            self.put(
                2,
                CONTENT_TOP,
                w - 4,
                "No GPU reported by the operating system",
                self.theme.quiet,
            );
            return CONTENT_TOP + 2;
        };
        let tiles = self.metrics(view, i, (w - 1) / 2 - 5, true);
        let height = (h.saturating_sub(16) / 2).clamp(3, 10) + 1;
        let mut y = self.tiles(CONTENT_TOP, 2, height, &tiles, view, false);
        let other = (s.gpus.len() > 1).then(|| &s.gpus[(i + 1) % s.gpus.len()]);
        let name = brand(g);
        let clock = reading(g.clock, " MHz");
        let enc = pct(g.encoder);
        let dec = pct(g.decoder);
        let mut prefix = String::new();
        if let Some(next) = other {
            prefix = if id.is_empty() && s.gpus.len() == 2 && brand(next) != name {
                let mut label = format!("{} {}   ", brand(next), pct(next.load));
                if w >= 86 {
                    label += &format!("{}     ", reading(next.clock, " MHz"));
                }
                label
            } else {
                format!("[ {}/{} ]   ", i + 1, s.gpus.len())
            };
        }
        let mut details = format!("{name} {clock}");
        if g.encoder.is_some() || g.decoder.is_some() {
            if w >= 86 {
                details += &format!("   Encode {enc}   Decode {dec}");
            } else {
                details += &format!("   Enc {enc}  Dec {dec}");
            }
            if width(&prefix) + width(&details) > w - 7 {
                details = format!("{clock}  Enc {enc}  Dec {dec}");
            }
        }
        for (label, mhz) in [("VRAM", g.memory_clock), ("Video", g.video_clock)] {
            if let Some(value) = mhz {
                let extra = format!("   {label} {value:.0} MHz");
                if width(&prefix) + width(&details) + width(&extra) <= w - 7 {
                    details += &extra;
                }
            }
        }
        let icon = self.icon("\u{f0fb2}  ", "");
        self.put(
            2,
            y,
            w - 4,
            &format!("{icon}{prefix}{details}"),
            self.theme.reading(self.theme.cpu),
        );
        if other.is_some() {
            self.device_hits(2 + width(icon), y, &prefix);
        }
        y += 1;
        let clients = if g.client_status.is_empty() {
            format!("{name} clients: {}", g.clients.len())
        } else {
            g.client_status.clone()
        };
        let peak = view
            .history
            .peaks
            .get(&g.id)
            .map(|&v| format!("Peak {} MiB", mib(v)));
        let mut status = clients.clone();
        #[cfg(target_os = "linux")]
        let intel_engine = other.is_some_and(|next| {
            next.shared
                && brand(next) == "Intel"
                && next.load.is_some()
                && next.client_status == crate::gpu::linux::DRM_ENGINE_STATUS
        });
        #[cfg(not(target_os = "linux"))]
        let intel_engine = false;
        if id.is_empty() && intel_engine {
            status += "   ·   Intel: busiest visible engine";
        }
        if w < 112
            && let Some(peak) = &peak
        {
            status = format!("{peak}   ·   {status}");
        }
        if width(&status) > w - 7 {
            status = clients;
            if let Some(peak) = peak {
                if width(&status) + width(&peak) + 7 <= w - 7 {
                    status += &format!("   ·   {peak}");
                } else {
                    status = format!("{} · {peak}", fit(&status, w - 10 - width(&peak)));
                }
            }
        }
        self.put(
            2,
            y,
            w - 4,
            &format!("{}{status}", self.icon("\u{f469}  ", "")),
            self.theme.quiet,
        );
        if h >= 31 {
            let mut extra = Vec::new();
            if let Some(next) = other {
                let label = if brand(next) == name {
                    short_name(&next.name)
                } else {
                    brand(next)
                };
                let detail = if intel_engine {
                    "Busiest engine".into()
                } else {
                    reading(next.clock, " MHz")
                };
                extra.push(Tile {
                    label: label.into(),
                    now: pct(next.load),
                    detail,
                    color: self.theme.memory,
                    metric: Metric::Gpu(&next.id),
                });
            }
            for (label, load, metric, color) in [
                ("Encode", g.encoder, Metric::Encode(&g.id), self.theme.cpu),
                (
                    "Decode",
                    g.decoder,
                    Metric::Decode(&g.id),
                    self.theme.accent,
                ),
            ] {
                if load.is_some() {
                    extra.push(Tile {
                        label: label.into(),
                        now: pct(load),
                        detail: name.into(),
                        color,
                        metric,
                    });
                }
            }
            if !extra.is_empty() {
                return self.tiles(y + 2, 3, ((h - 18) / 4).min(6) + 1, &extra, view, false);
            }
        }
        y + 1
    }

    pub(super) fn overview(&mut self, body: Rect, view: &View, page: Page, id: &str) -> u16 {
        if page == Page::Gpu {
            return self.gpu_overview(view, id);
        }
        let (w, h) = (self.rect.width, self.rect.height);
        let i = selected(&view.s, id);
        let cols = if w < 116 { 2 } else { 4 };
        let height = if h < 21 {
            2
        } else if cols == 2 {
            (h.saturating_sub(16) / 2).clamp(3, 6)
        } else {
            (h / 6).clamp(4, 8)
        };
        let tiles = self.metrics(view, i, (w - 1) / cols - 5, false);
        let y = self.tiles(body.y, cols, height + 1, &tiles, view, true);
        self.stats(y, view, i);
        y + 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn canvas(b: &mut Buffer) -> Canvas<'_> {
        Canvas {
            rect: b.area,
            theme: MINT,
            transparent: false,
            b,
            nerd: false,
            hits: vec![],
            plots: vec![],
            raster: false,
            overlay: false,
        }
    }

    #[test]
    fn single_cpu_uses_singular_thread_count() {
        let mut view = View::default();
        view.s.cpus.push(Default::default());
        let mut buf = Buffer::empty(Rect::new(0, 0, 80, 24));
        let detail = &canvas(&mut buf).metrics(&view, 0, 33, false)[0].detail;
        assert!(detail.ends_with("1 thread"), "{detail}");
    }

    #[test]
    fn gpu_clocks_leave_room_for_the_codec_readings() {
        let mut view = View::default();
        view.s.gpus.push(Gpu {
            name: "MTT S80".into(),
            clock: Some(1800.),
            memory_clock: Some(1400.),
            video_clock: Some(720.),
            encoder: Some(12.),
            decoder: Some(37.),
            client_status: "No per-process counters reported".into(),
            ..Gpu::default()
        });
        for w in [58, 100] {
            let mut buf = Buffer::empty(Rect::new(0, 0, w, 15));
            canvas(&mut buf).gpu_overview(&view, "");
            let text: String = buf.content.iter().map(|c| c.symbol()).collect();
            for reading in ["1800 MHz", "12%", "37%", "No per-process counters reported"] {
                assert!(text.contains(reading), "{text}");
            }
            if w == 100 {
                assert!(
                    text.contains("VRAM 1400 MHz") && text.contains("Video 720 MHz"),
                    "{text}"
                );
            }
        }
    }

    #[test]
    fn compact_gpu_peak_keeps_units_without_process_counters() {
        let mut view = View::default();
        view.s.gpus.push(Gpu {
            id: "a".into(),
            name: "AMD GPU".into(),
            used: Some(30000 << 20),
            total: Some(49152 << 20),
            client_status: "No per-process counters reported".into(),
            ..Default::default()
        });
        view.history.push(std::time::Instant::now(), &view.s);
        let mut buf = Buffer::empty(Rect::new(0, 0, 58, 15));
        let mut c = canvas(&mut buf);
        c.nerd = true;
        c.gpu_overview(&view, "");
        let screen: String = buf.content.iter().map(|c| c.symbol()).collect();
        assert!(screen.contains("Peak 30000 MiB"));
        assert!(screen.contains("No per-process counters reported"));
        assert!(!screen.contains('…'));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn intel_engine_annotation_requires_an_engine_sample() {
        let render = |load, status: &str| {
            let mut view = View::default();
            view.s.gpus = vec![
                Gpu {
                    name: "NVIDIA GPU".into(),
                    ..Default::default()
                },
                Gpu {
                    name: "Intel GPU".into(),
                    shared: true,
                    load,
                    client_status: status.into(),
                    ..Default::default()
                },
            ];
            let mut buf = Buffer::empty(Rect::new(0, 0, 80, 31));
            canvas(&mut buf).gpu_overview(&view, "");
            buf.content.iter().map(|c| c.symbol()).collect::<String>()
        };
        let missing = render(None, "No per-process counters reported");
        assert!(!missing.to_lowercase().contains("busiest"));
        let measured = render(Some(0.), crate::gpu::linux::DRM_ENGINE_STATUS);
        assert!(measured.contains("Intel: busiest visible engine"));
        assert!(measured.contains("Busiest engine"));
    }
}
