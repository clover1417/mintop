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
            Style::new().fg(self.theme.line).bg(base),
        );
        if w >= 9 {
            self.put(
                x + w / 2 - 3,
                y,
                7,
                "──╼◆╾──",
                Style::new().fg(self.theme.accent).bg(base),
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
        self.leaf(2, 0, self.theme.accent);
        self.put(
            start,
            0,
            width(name),
            name,
            Style::new().fg(self.theme.title).bold(),
        );
        start + width(name)
    }

    pub(super) fn header(&mut self, app: &App, host: &str) {
        let w = self.rect.width;
        let mut left = self.brand();
        let mut right = w - 1;
        if w >= 72 {
            let clock = format!("{}{}", self.icon("\u{f0150} ", ""), app.view().clock);
            right -= width(&clock);
            self.put(right, 0, width(&clock), &clock, self.theme.text);
            right -= 2;
        }
        let (status, color) = if app.frozen.is_some() {
            (self.icon("\u{f04c} PAUSED", "PAUSED"), self.theme.vram)
        } else {
            (self.icon("\u{f469} LIVE", "LIVE"), self.theme.accent)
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
            self.put(
                left + 2,
                0,
                width(&host),
                &host,
                self.theme.reading(self.theme.cpu),
            );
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
                (self.theme.background, self.theme.accent)
            } else {
                (self.theme.quiet, self.theme.header)
            };
            let n = self.pill(x, 0, &label, fg, fill, self.surface(self.theme.background));
            self.hits.push((Rect::new(x, 0, n, 1), Action::Page(page)));
            x += n + gap;
        }
    }

    pub(super) fn footer(&mut self, app: &App) {
        let (w, y) = (self.rect.width, self.rect.height - 1);
        self.fill(Rect::new(0, y, w, 1), self.surface(self.theme.panel));
        if app.filtering {
            self.put(1, y, 2, self.icon("\u{f002} ", "/ "), self.theme.text);
            let mut query = app.table.filter.as_str();
            while width(query) > w - 4 {
                query = &query[query.chars().next().unwrap().len_utf8()..];
            }
            self.put(3, y, w - 4, query, self.theme.text);
            return;
        }
        if !app.message.is_empty() {
            self.put(1, y, w - 2, &app.message, self.theme.highlight());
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
            } else if Field::Graphics.available(adapters) {
                keys.push(("v", "GPU RAM", 'v'));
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
            let n = self.pill(
                x,
                y,
                key,
                self.theme.accent,
                self.theme.header,
                self.surface(self.theme.panel),
            );
            self.put(x + n + 1, y, width(label), label, self.theme.text);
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
            let color = blend(
                self.theme.cpu,
                self.theme.accent,
                y as f64 / (LOGO.len() - 1) as f64,
            );
            for x in 0..cols {
                let upper = ink(x, y);
                let lower = ink(x, y + stride - 1);
                let (glyph, fg) = match (upper, lower) {
                    (true, true) => ('█', color),
                    (true, false) => ('▀', color),
                    (false, true) => ('▄', color),
                    _ if shadow && x > 0 && ink(x - 1, y) => ('▌', self.theme.line),
                    _ if shadow && y > 0 && ink(x, y - 1) => ('▀', self.theme.line),
                    _ => continue,
                };
                self.b[(left + x as u16, row)].set_char(glyph).set_fg(fg);
            }
        }
    }

    fn popup(&mut self, r: Rect, color: Color) {
        use ratatui::widgets::{Clear, Widget};
        let margin = Rect::new(r.x - 1, r.y - 1, r.width + 2, r.height + 2);
        self.plots.retain(|image| {
            if !image.area().intersects(margin) {
                return true;
            }
            if let Graphic::Chart(plot) = image {
                plot.blocks(self.b, &self.theme);
            }
            false
        });
        Clear.render(margin, self.b);
        self.fill(margin, self.theme.background);
        self.fill(r, self.theme.panel);
        self.frame_box(r, color, self.theme.panel, true, true);
    }

    pub(super) fn picker(&mut self, a: &crate::config::Appearance) {
        let t = self.theme;
        let count = a.themes.len();
        let rows = (self.rect.height - 7).min(count.min(u16::MAX as usize) as u16);
        let h = rows + 5;
        let w = (self.rect.width / 2).clamp(36, 44);
        let r = Rect::new(self.rect.width - w - 2, (self.rect.height - h) / 2, w, h);
        let x = r.x + 2;
        self.hits.clear();
        self.popup(r, t.accent);
        self.pill(x, r.y, "Themes", t.background, t.accent, t.panel);
        let counter = format!(" {} / {} ", a.index + 1, count);
        self.right(r.right() - 2, r.y, w - 14, &counter, t.text);
        let first = a
            .index
            .saturating_sub(usize::from(rows) / 2)
            .min(count - usize::from(rows));
        for offset in 0..rows {
            let i = first + usize::from(offset);
            let (name, theme) = &a.themes[i];
            let y = r.y + 1 + offset;
            let row = Rect::new(r.x + 1, y, w - 2, 1);
            let style = if i == a.index {
                self.fill(row, t.selected);
                self.put(r.x + 1, y, 1, "▌", t.accent);
                Style::new().fg(t.selected_text).bold()
            } else {
                Style::new().fg(t.text)
            };
            let label = name.strip_suffix(".theme").unwrap_or(name);
            self.put(x + 1, y, w - 20, label, style);
            for (j, color) in theme.strip().into_iter().enumerate() {
                self.put(r.right() - 14 + j as u16 * 2, y, 2, "▄▄", color);
            }
            self.hits.push((row, Action::Theme(i)));
        }
        let y = r.bottom() - 3;
        if a.warning.is_empty() {
            self.rule(x, y - 1, w - 4, t.panel);
        } else {
            self.put(x, y - 1, w - 4, &a.warning, t.danger);
        }
        self.pill(x, y, "b", t.accent, t.header, t.panel);
        self.put(x + 4, y, 14, "Transparent", t.text);
        let mode = match a.mode {
            crate::theme::Background::Auto if a.transparent => "auto (on)",
            crate::theme::Background::Auto => "auto (off)",
            mode => mode.name(),
        };
        self.right(r.right() - 2, y, 12, mode, t.accent);
        self.hits
            .push((Rect::new(x, y, w - 4, 1), Action::Background));
        self.put(
            x,
            y + 1,
            w - 4,
            if a.borrowed {
                "↑↓ Move    Enter Use    Esc Back"
            } else {
                "↑↓ Move    Enter Save   Esc Back"
            },
            t.quiet,
        );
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
            if let Some(owner) = prompt.foreign_owner.as_deref() {
                lines.insert(0, format!("Owner: {owner}"));
            }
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
                self.theme.danger,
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
                    if p.rss {
                        "resident"
                    } else if cfg!(windows) {
                        "private"
                    } else if cfg!(target_os = "macos") {
                        "footprint"
                    } else {
                        "PSS"
                    }
                ),
                format!("Read {:<10}  Write  {}", rate(p.read), rate(p.write)),
            ];
            if Field::Tcp.available(&s.gpus) {
                lines.push(format!(
                    "{}  ↓ {}    ↑ {}",
                    Field::Tcp.heading(s),
                    rate(p.rx),
                    rate(p.tx)
                ));
            }
            for g in &s.gpus {
                if live.is_some()
                    && (g.clients.contains_key(&p.pid) || g.shared_bytes.contains_key(&p.pid))
                {
                    let load = g.clients.get(&p.pid).and_then(|c| c.load);
                    let mem = if g.shared_counters {
                        format!("{} shared", bytes(g.shared_bytes.get(&p.pid).copied()))
                    } else if g.shared {
                        "shared RAM".into()
                    } else {
                        bytes(g.clients.get(&p.pid).and_then(|c| c.memory))
                    };
                    lines.push(format!("{}   {mem}   {}", pct(load), g.name));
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
                self.theme.highlight(),
            )
        } else {
            let adapters = devices(&app.view().s, app.page, &app.device);
            let mut sorts = String::from("Sort:  c CPU   m RAM");
            for field in [Field::GpuLoad, Field::Vram, Field::Shared, Field::Graphics] {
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
                if !Field::Tcp.available(adapters) {
                    "d Read  w Write  a Name  p PID  n NET (admin)".into()
                } else {
                    format!(
                        "       d Read  w Write  n {}    a Name  p PID",
                        Field::Tcp.heading(&app.view().s)
                    )
                },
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
            if cfg!(windows) && !crate::actions::privileged() {
                lines[1] = "n NET needs mintop running as administrator".into();
                lines[8] = "↑↓ Move   PgUp/PgDn Page   Home/End First/last".into();
            } else if cfg!(target_os = "linux")
                && !app.view().s.net
                && !crate::actions::privileged()
            {
                lines[5] = "d Read w Write n TCP a Name p PID   sudo adds UDP".into();
                lines.push("sudo: short connections, power, all users' tasks".into());
            } else if cfg!(target_os = "macos") && !crate::actions::privileged() {
                lines[5] = "d Read w Write n NET a Name p PID  sudo: all users".into();
                lines.push("sudo: read and end more users' tasks.".into());
            } else if cfg!(target_os = "linux") && !app.view().s.net {
                lines.push("TCP only: kernel network hooks unavailable.".into());
            } else {
                lines.push("NET: TCP + UDP bytes/s, excluding loopback.".into());
            }
            lines.push("Graphs: 60s peaks. A dash means no reading.".into());
            (
                "Controls".to_string(),
                lines,
                "Press any key to return",
                self.theme.accent,
            )
        };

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
        self.popup(r, color);
        let icon = if app.confirm.is_some() {
            "\u{f071}"
        } else if let Some(p) = &app.inspect {
            table::app_icon(&self.theme, &p.name).0
        } else {
            MARK
        };
        let title = if self.nerd {
            format!("{icon}  {title}")
        } else {
            title
        };
        self.pill(
            r.x + 2,
            r.y,
            &fit(&title, width - 6),
            self.theme.background,
            color,
            self.theme.panel,
        );
        if self.nerd && icon == MARK {
            self.leaf(r.x + 3, r.y, self.theme.background);
        }
        if app.help {
            self.right(
                r.right() - 2,
                r.y,
                width - 17,
                " t Themes → b Transparent background ",
                self.theme.text,
            );
            self.wordmark(r, compact_logo);
        }
        for (i, line) in lines
            .iter()
            .take((height - content - 2) as usize)
            .enumerate()
        {
            self.put(
                r.x + 2,
                r.y + content + i as u16,
                width - 4,
                line,
                self.theme.text,
            );
        }
        self.put(r.x + 2, r.bottom() - 2, width - 4, hint, color);
    }
}
