use super::*;

impl Canvas<'_> {
    pub(super) fn pill(
        &mut self,
        x: u16,
        y: u16,
        label: &str,
        fg: Color,
        fill: Color,
        base: Color,
    ) -> u16 {
        let w = width(label);
        let edge = Style::new().fg(fill).bg(base);
        self.put(x, y, 1, self.icon("\u{e0b6}", " "), edge);
        self.put(x + 1, y, w, label, Style::new().fg(fg).bg(fill).bold());
        self.put(x + 1 + w, y, 1, self.icon("\u{e0b4}", " "), edge);
        w + 2
    }

    pub(super) fn rule(&mut self, x: u16, y: u16, w: u16, base: Color) {
        self.put(
            x,
            y,
            w,
            &"─".repeat(w as usize),
            Style::new().fg(GRID).bg(base),
        );
        if w >= 9 {
            self.put(
                x + w / 2 - 3,
                y,
                7,
                "──╼◆╾──",
                Style::new().fg(MINT).bg(base),
            );
        }
    }

    pub(super) fn frame_box(&mut self, r: Rect, fg: Color, base: Color, top: bool, bottom: bool) {
        let style = Style::new().fg(fg).bg(base);
        let rail = "─".repeat((r.width - 2) as usize);
        if top {
            self.put(r.x, r.y, r.width, &format!("╭{rail}╮"), style);
        }
        if bottom {
            self.put(r.x, r.bottom() - 1, r.width, &format!("╰{rail}╯"), style);
        }
        for y in r.y + u16::from(top)..r.bottom() - u16::from(bottom) {
            self.put(r.x, y, 1, "│", style);
            self.put(r.right() - 1, y, 1, "│", style);
        }
    }

    pub(super) fn brand(&mut self) -> u16 {
        let name = env!("CARGO_PKG_NAME");
        let start = 5;
        self.leaf(2, 0, MINT);
        self.put(start, 0, width(name), name, Style::new().fg(TEXT).bold());
        start + width(name)
    }

    pub(super) fn header(&mut self, app: &App, host: &str) {
        let w = self.rect.width;
        let mut left = self.brand();
        let mut right = w - 1;
        if w >= 72 {
            let clock = format!("{}{}", self.icon("\u{f0150} ", ""), app.view().clock);
            right -= width(&clock);
            self.put(right, 0, width(&clock), &clock, TEXT);
            right -= 2;
        }
        let (status, color) = if app.frozen.is_some() {
            (self.icon("\u{f04c} PAUSED", "PAUSED"), GOLD)
        } else {
            (self.icon("\u{f469} LIVE", "LIVE"), MINT)
        };
        right -= width(status);
        self.put(
            right,
            0,
            width(status),
            status,
            Style::new().fg(color).bold(),
        );
        self.hits
            .push((Rect::new(right, 0, w - right, 1), Action::Key(' ')));
        let host = format!("{}{host}", self.icon("\u{f0322} ", ""));
        if !host.trim().is_empty() && right - left - 2 >= width(&host).saturating_add(41) {
            self.put(left + 2, 0, width(&host), &host, ICE);
            left += width(&host) + 2;
        }
        let space = right - left - 2;
        let gap = if space >= 39 { 2 } else { 1 };
        let tabs = [
            ("Tasks", Page::Tasks, "\u{f003b}"),
            ("System", Page::System, "\u{f0a07}"),
            ("GPU", Page::Gpu, "\u{f0fb2}"),
        ]
        .map(|(name, page, icon)| {
            let num = page as usize + 1;
            let label = if self.nerd && space >= 39 {
                format!("{num} {icon}  {name}")
            } else if self.nerd && space >= 34 {
                format!("{num} {icon} {name}")
            } else {
                format!("{num} {name}")
            };
            (label, page)
        });
        let total = tabs.iter().map(|(s, _)| width(s) + 2).sum::<u16>() + gap * 2;
        let mut x = left + 1 + space.saturating_sub(total) / 2;
        for (label, page) in tabs {
            let (fg, fill) = if app.page == page {
                (BG, MINT)
            } else {
                (SOFT, BAND)
            };
            let n = self.pill(x, 0, &label, fg, fill, BG);
            self.hits.push((Rect::new(x, 0, n, 1), Action::Page(page)));
            x += n + gap;
        }
    }

    pub(super) fn footer(&mut self, app: &App) {
        let (w, y) = (self.rect.width, self.rect.height - 1);
        self.fill(Rect::new(0, y, w, 1), PANEL);
        if app.filtering {
            self.put(1, y, 2, self.icon("\u{f002} ", "/ "), TEXT);
            let mut query = app.table.filter.as_str();
            while width(query) > w - 4 {
                query = &query[query.chars().next().unwrap().len_utf8()..];
            }
            self.put(3, y, w - 4, query, TEXT);
            return;
        }
        if !app.message.is_empty() {
            self.put(1, y, w - 2, &app.message, GOLD);
            return;
        }
        let pause = if app.frozen.is_some() {
            "Resume"
        } else {
            "Pause"
        };
        let mode = if app.table.flat { "Apps" } else { "PIDs" };
        let mut keys = if app.page == Page::System {
            vec![
                ("↑↓", "Scroll", 'j'),
                ("Space", pause, ' '),
                ("1", "Tasks", '1'),
                ("3", "GPU", '3'),
            ]
        } else {
            let mut keys = vec![
                ("/", if w >= 94 { "Search" } else { "Find" }, '/'),
                ("Tab", mode, '\t'),
                ("Enter", "Open", '\n'),
            ];
            let adapters = devices(&app.view().s, app.page, &app.device);
            if Field::Vram.available(adapters) {
                keys.push(("v", "VRAM", 'v'));
            } else if !adapters.is_empty() {
                keys.push(("g", "GPU", 'g'));
            } else {
                keys.push(("m", "RAM", 'm'));
            }
            if w >= 94 {
                keys.push(("Space", pause, ' '));
            }
            keys.push(("x", "End", 'x'));
            keys
        };
        keys.extend([("?", "Help", '?'), ("q", "Quit", 'q')]);
        let size = |keys: &[(&str, &str, char)]| {
            keys.iter()
                .map(|(k, a, _)| width(k) + width(a) + 3)
                .sum::<u16>()
        };
        if size(&keys) + keys.len() as u16 + 1 > w {
            if app.page == Page::System {
                keys[1].0 = "Spc";
            } else {
                keys[1].0 = self.icon("\u{ec3c}", "⇥");
                keys[2].0 = "↵";
            }
            let help = keys.len() - 2;
            keys[help].1 = "";
        }
        if size(&keys) + keys.len() as u16 + 1 > w {
            keys.remove(keys.len() - 3);
        }
        let spaces = keys.len() as u16 - 1;
        let gap = (w.saturating_sub(size(&keys) + 2) / spaces).clamp(1, 5);
        let mut x = (w.saturating_sub(size(&keys) + gap * spaces) / 2).max(1);
        for (key, label, action) in keys {
            let n = self.pill(x, y, key, MINT, BAND, PANEL);
            self.put(x + n + 1, y, width(label), label, TEXT);
            let len = n + 1 + width(label);
            self.hits
                .push((Rect::new(x, y, len, 1), Action::Key(action)));
            x += len + gap;
        }
    }

    fn wordmark(&mut self, r: Rect, compact: bool) {
        let shadow = !compact && env::var_os("NO_COLOR").is_none();
        let cols = LOGO.iter().map(|row| row.len()).max().unwrap() + usize::from(shadow);
        let left = r.x + (r.width - cols as u16) / 2;
        let top = r.y + if compact { 1 } else { 2 };
        let ink = |x: usize, y: usize| LOGO.get(y).and_then(|s| s.as_bytes().get(x)) == Some(&b'#');
        let stride = if compact { 2 } else { 1 };
        for y in (0..LOGO.len() + usize::from(shadow)).step_by(stride) {
            let row = top + (y / stride) as u16;
            let color = blend(ICE, MINT, y as f64 / (LOGO.len() - 1) as f64);
            for x in 0..cols {
                let upper = ink(x, y);
                let lower = ink(x, y + stride - 1);
                let (glyph, fg) = match (upper, lower) {
                    (true, true) => ('█', color),
                    (true, false) => ('▀', color),
                    (false, true) => ('▄', color),
                    _ if shadow && x > 0 && ink(x - 1, y) => ('▌', GRID),
                    _ if shadow && y > 0 && ink(x, y - 1) => ('▀', GRID),
                    _ => continue,
                };
                self.b[(left + x as u16, row)].set_char(glyph).set_fg(fg);
            }
        }
    }

    pub(super) fn dialog(&mut self, app: &App) {
        let (w, h) = (self.rect.width, self.rect.height);
        let (title, lines, hint, color) = if let Some(prompt) = &app.confirm {
            let action = if prompt.force {
                "Force kill"
            } else if cfg!(windows) {
                "Close windows"
            } else {
                "End task"
            };
            let limit = ((w - 4).min(76) - 4) as usize;
            let mut lines = vec![format!("Processes: {}    PIDs:", prompt.targets.len())];
            let mut ids = String::new();
            for (i, p) in prompt.targets.iter().enumerate() {
                let next = p.pid.to_string();
                if ids.len() + next.len() + 2 > limit {
                    lines.push(std::mem::take(&mut ids));
                    if lines.len() + 8 >= h as usize {
                        ids = format!("+ {} more", prompt.targets.len() - i);
                        break;
                    }
                }
                if !ids.is_empty() {
                    ids.push_str(", ");
                }
                ids.push_str(&next);
            }
            lines.push(ids);
            lines.push("Unsaved changes may be lost.".into());
            (
                format!("{action}  ·  {}", prompt.title),
                lines,
                if cfg!(windows) {
                    "Ctrl+y Confirm    Any other key cancels"
                } else {
                    "y Confirm    Any other key cancels"
                },
                ROSE,
            )
        } else if let Some(p) = &app.inspect {
            let s = &app.view().s;
            let live = s.processes.iter().find(|q| q.id() == p.id());
            let p = live.unwrap_or(p);
            let state = live.map_or("exited", |q| q.state.as_str());
            let mut lines = vec![
                if p.exe.as_os_str().is_empty() {
                    "Path unavailable".into()
                } else {
                    p.exe.display().to_string()
                },
                format!(
                    "State {state}    Parent {}    Threads {}",
                    p.parent,
                    p.threads.map_or("-".into(), |n| n.to_string())
                ),
                format!("Owner  {}", p.owner.as_deref().unwrap_or("-")),
                format!(
                    "CPU  {:<10}  RAM  {}  {}",
                    pct(p.cpu),
                    bytes(p.ram),
                    if p.rss { "resident" } else { "PSS" }
                ),
                format!("Read {:<10}  Write  {}", rate(p.read), rate(p.write)),
            ];
            if cfg!(target_os = "linux") {
                lines.push(format!("TCP  ↓ {}    ↑ {}", rate(p.rx), rate(p.tx)));
            }
            for g in &s.gpus {
                if live.is_some()
                    && let Some(c) = g.clients.get(&p.pid)
                {
                    let mem = if g.shared {
                        "shared RAM".into()
                    } else {
                        bytes(c.memory)
                    };
                    lines.push(format!("{}   {mem}   {}", pct(c.load), g.name));
                }
            }
            (
                format!("{}   /   PID {}", p.name, p.pid),
                lines,
                if live.is_some() && crate::actions::allowed(p) {
                    "x  End task    X  Force kill    Esc  Back"
                } else {
                    "Esc  Back"
                },
                GOLD,
            )
        } else {
            let adapters = devices(&app.view().s, app.page, &app.device);
            let mut sorts = String::from("Sort:  c CPU   m RAM");
            for field in [Field::GpuLoad, Field::Vram, Field::Shared] {
                if field.available(adapters) {
                    sorts += &format!("   {} {}", field.key(), field.label());
                }
            }
            let mut lines = vec![
                "1 Tasks   2 System   3 GPU   Space Pause   q Quit".into(),
                "↑↓ Move    PgUp/PgDn Page    Home/End First/last".into(),
                "Tab Apps/PIDs    Enter Expand/inspect    / Search".into(),
                if app.view().s.gpus.len() > 1 {
                    "[ ] Change GPU   3 All GPU clients   Esc Back"
                } else {
                    "Esc Clear filter or return to Tasks"
                }
                .into(),
                sorts,
                if cfg!(target_os = "linux") {
                    "       d Read  w Write  n TCP    a Name  p PID"
                } else {
                    "       d Read  w Write    a Name  p PID"
                }
                .into(),
                if cfg!(windows) {
                    "x Close window    X Force kill    Ctrl+y Confirm"
                } else {
                    "x End task    X Force kill    y Confirm"
                }
                .into(),
                "Click a heading or repeat its key to reverse.".into(),
                String::new(),
                "RAM: ~ includes resident memory estimates.".into(),
            ];
            if cfg!(target_os = "linux") {
                lines.push("TCP: non-loopback sent + received bytes/s.".into());
            }
            lines.push("Graphs: 60s peaks. A dash means no reading.".into());
            (
                "Controls".to_string(),
                lines,
                "Press any key to return",
                MINT,
            )
        };

        use ratatui::widgets::{Clear, Widget};
        let width = (w - 4).min(76);
        let compact_logo = h < 20;
        let content = if !app.help {
            2
        } else if compact_logo {
            4
        } else {
            8
        };
        let height = (lines.len() as u16 + content + 3).min(h - 2);
        let r = Rect::new((w - width) / 2, (h - height) / 2, width, height);
        let margin = Rect::new(r.x - 1, r.y - 1, width + 2, height + 2);
        self.plots.retain(|image| !image.area().intersects(margin));
        Clear.render(margin, self.b);
        self.fill(margin, BG);
        self.fill(r, PANEL);
        self.frame_box(r, color, PANEL, true, true);
        let icon = if app.confirm.is_some() {
            "\u{f071}"
        } else if let Some(p) = &app.inspect {
            table::app_icon(&p.name).0
        } else {
            MARK
        };
        let title = if self.nerd {
            format!("{icon}  {title}")
        } else {
            title
        };
        self.pill(r.x + 2, r.y, &fit(&title, width - 6), BG, color, PANEL);
        if self.nerd && icon == MARK {
            self.leaf(r.x + 3, r.y, BG);
        }
        if app.help {
            self.wordmark(r, compact_logo);
        }
        for (i, line) in lines
            .iter()
            .take((height - content - 2) as usize)
            .enumerate()
        {
            self.put(r.x + 2, r.y + content + i as u16, width - 4, line, TEXT);
        }
        self.put(r.x + 2, r.bottom() - 2, width - 4, hint, color);
    }
}
