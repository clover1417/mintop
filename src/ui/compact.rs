use super::*;
use crate::tasks::Row;

pub(super) fn short(value: Option<u64>) -> String {
    let Some(n) = value else { return "-".into() };
    let mut v = n as f64;
    let mut unit = "B";
    for u in ["K", "M", "G", "T", "P", "E"] {
        if v < 1024. {
            break;
        }
        v /= 1024.;
        unit = u;
    }
    if v < 10. && v.fract() > 0. {
        format!("{v:.1}{unit}")
    } else {
        format!("{v:.0}{unit}")
    }
}

pub(super) fn value(row: &Row, key: Field) -> String {
    use Field::*;
    let v = row.get(key);
    let size = short(v.map(|n| n as u64));
    match key {
        Vram | Graphics => size,
        Ram if row.rss && v.is_some() => format!("~{size}"),
        Ram => size,
        Read | Write | Tcp if v.is_some() => format!("{size}/s"),
        Pid if row.members.len() > 1 => String::new(),
        Pid => reading(v, ""),
        _ => pct(v),
    }
}

impl Canvas<'_> {
    pub(super) fn small(&mut self, app: &mut App) {
        let (w, h) = (self.rect.width, self.rect.height);
        let t = self.theme;
        if app.overlay() {
            self.fill(self.rect, t.panel);
            self.small_dialog(app);
            return;
        }
        let view = app.frozen.as_ref().unwrap_or(&app.live);
        let s = &view.s;
        let g = s.gpus.get(selected(s, &app.device));
        let cpu = reading(s.cpu, "%");
        let ram = reading(fraction(s.memory.used, s.memory.total), "%");
        let gpu = match g {
            Some(g) if !g.shared && g.total.is_some() => {
                format!("V{}/{}", short(g.used), short(g.total))
            }
            Some(g) => format!("GPU {}", reading(g.load, "%")),
            None => String::new(),
        };
        let prefix = format!("C{cpu} R{ram} ");
        self.put(0, 0, w, &prefix, t.text);
        self.put(width(&prefix), 0, w, &gpu, t.highlight());
        if app.frozen.is_some() {
            self.right(w, 0, 2, "Ⅱ", t.accent);
        }
        let body = Rect::new(0, 1, w, h - 2);
        app.height = body.height.into();
        if app.page == Page::System {
            self.system(body, view, &mut app.scroll, &mut app.max_scroll);
        } else {
            self.table(body, view, app.page, &app.device, &mut app.table);
        }
        if app.filtering || !app.message.is_empty() {
            self.footer(app);
        } else {
            let text = if !app.table.filter.is_empty() && app.page != Page::System {
                format!("/{}  Esc Clear", app.table.filter)
            } else if app.page == Page::System {
                "↑↓ Scroll  1 Tasks  ?  q".into()
            } else if w >= 40 {
                let devs = devices(s, app.page, &app.device);
                let mut keys = String::from("/ Find");
                if Field::Vram.available(devs) {
                    keys += "  v VRAM";
                }
                if Field::Tcp.available(devs) {
                    keys += &format!("  n {}", Field::Tcp.heading(s));
                }
                keys + "  x End  ? Help  q"
            } else {
                "/ Find  x End  ? Help  q".into()
            };
            self.put(0, h - 1, w, &text, t.accent);
        }
    }

    fn small_dialog(&mut self, app: &App) {
        let (w, h) = (self.rect.width, self.rect.height);
        let t = self.theme;
        if app.appearance.open() {
            let a = &app.appearance;
            let rows = (h - 3) as usize;
            let first = a
                .index
                .saturating_sub(rows / 2)
                .min(a.themes.len().saturating_sub(rows));
            self.put(1, 0, w - 2, "Themes", t.accent);
            for (i, (name, palette)) in a.themes.iter().enumerate().skip(first).take(rows) {
                let y = 1 + (i - first) as u16;
                let row = Rect::new(0, y, w, 1);
                if i == a.index {
                    self.fill(row, t.selected);
                    self.put(0, y, 1, "▌", t.highlight());
                }
                self.put(
                    1,
                    y,
                    w - 8,
                    name.trim_end_matches(".theme"),
                    if i == a.index {
                        t.selected_text
                    } else {
                        t.text
                    },
                );
                for (j, c) in palette.strip().into_iter().enumerate() {
                    self.put(w - 6 + j as u16, y, 1, "▄", c);
                }
                self.hits.push((row, Action::Theme(i)));
            }
            self.put(
                1,
                h - 2,
                w - 1,
                &format!("b Transparent: {}", a.mode.name()),
                t.accent,
            );
            self.hits
                .push((Rect::new(0, h - 2, w, 1), Action::Background));
            self.put(
                1,
                h - 1,
                w - 1,
                if a.borrowed {
                    "Enter Use   Esc Back"
                } else {
                    "Enter Save  Esc Back"
                },
                t.quiet,
            );
            return;
        }
        let lines = if let Some(c) = &app.confirm {
            let action = if c.force { "Force kill" } else { "End task" };
            let confirm = if cfg!(windows) { "Ctrl+y" } else { "y" };
            vec![
                format!("{action}?"),
                c.title.clone(),
                format!("PID {}  ({} total)", c.targets[0].pid, c.targets.len()),
                c.foreign_owner
                    .as_deref()
                    .map_or_else(String::new, |o| format!("Owner {o}")),
                "Unsaved work may be lost".into(),
                format!("{confirm} Confirm Esc Back"),
            ]
        } else if let Some(p) = &app.inspect {
            let live = app.view().s.processes.iter().find(|q| q.id() == p.id());
            let p = live.unwrap_or(p);
            vec![
                p.name.clone(),
                format!(
                    "PID {}  {}",
                    p.pid,
                    if live.is_some() { &p.state } else { "exited" }
                ),
                format!(
                    "CPU {}  RAM {}{}",
                    pct(p.cpu),
                    if p.rss && p.ram.is_some() { "~" } else { "" },
                    short(p.ram)
                ),
                if Field::Tcp.available(&[]) {
                    format!("↓{} ↑{}", rate(p.rx), rate(p.tx))
                } else {
                    format!("Read {}", rate(p.read))
                },
                p.exe.display().to_string(),
                if !app.message.is_empty() {
                    app.message.clone()
                } else if live.is_some() && crate::actions::allowed(p) {
                    "x End  X Kill  Esc Back".into()
                } else {
                    "Esc Back".into()
                },
            ]
        } else {
            vec![
                "1 Tasks 2 System 3 GPU".into(),
                if Field::Graphics.available(&app.view().s.gpus) {
                    "c CPU m RAM u GPU RAM"
                } else {
                    "c CPU m RAM v VRAM g GPU"
                }
                .into(),
                if !Field::Tcp.available(&[]) {
                    "n NET: run as admin"
                } else if cfg!(target_os = "linux") && !app.view().s.net {
                    if crate::actions::privileged() {
                        "n TCP  BPF unavailable"
                    } else {
                        "n TCP   sudo adds UDP"
                    }
                } else {
                    "n NET (TCP + UDP)"
                }
                .into(),
                "Tab PIDs  / Find  x End".into(),
                "t Themes  b Transparent".into(),
                "Space Pause  q Quit".into(),
            ]
        };
        for (i, s) in lines.iter().enumerate() {
            let ink = if app.confirm.is_some() && i == 0 {
                t.danger
            } else if i == 0 || i == lines.len() - 1 {
                t.accent
            } else {
                t.text
            };
            self.put(0, i as u16, w, s, ink);
        }
    }
}
