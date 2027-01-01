use super::*;
use crate::{gpu::Gpu, tasks::Row};
use Field::*;

fn columns(w: u16, sort: Field, devs: &[Gpu]) -> Vec<(Field, u16)> {
    if w < 54 {
        let mut room = w;
        let mut cols = vec![];
        for field in [
            sort, Vram, Graphics, Cpu, Ram, GpuLoad, Pid, Tcp, Read, Write, Shared,
        ] {
            if field == Name || !field.available(devs) || cols.iter().any(|&(f, _)| f == field) {
                continue;
            }
            let size = match field {
                Pid => 8,
                Read | Write | Tcp | Ram => 7,
                _ => 6,
            };
            if room >= size + 8 {
                cols.push((field, size));
                room -= size;
            }
        }
        cols.insert(0, (Name, room));
        return cols;
    }
    let dedicated = Vram.available(devs);
    let required =
        |key| matches!(key, Cpu | Ram | Vram) || key == sort || key == Graphics && !dedicated;
    let mut occupied = 0;
    let mut fields = Vec::new();
    for key in [
        Name, Pid, Cpu, Ram, GpuLoad, Vram, Graphics, Shared, Read, Write, Tcp,
    ] {
        if key == Name || !key.available(devs) {
            continue;
        }
        let size = match key {
            Pid | Shared => 9,
            Cpu | GpuLoad => 8,
            Ram => 11,
            Vram | Graphics => 10,
            _ => 12,
        };
        if occupied + size + 16 <= w || required(key) {
            fields.push((key, size));
            occupied += size;
        }
    }
    while occupied + 14 > w {
        let Some(i) = fields.iter().rposition(|&(key, _)| !required(key)) else {
            break;
        };
        occupied -= fields.remove(i).1;
    }
    fields.insert(0, (Name, w - occupied));
    fields
}

fn tint(theme: &Theme, field: Field, vram: Color) -> Color {
    match field {
        Cpu | Read | Write => theme.reading(theme.cpu),
        Ram | Shared => theme.reading(theme.memory),
        GpuLoad => theme.reading(theme.accent),
        Tcp => theme.reading(theme.download),
        Vram | Graphics => vram,
        Name => theme.text,
        Pid => theme.quiet,
    }
}
fn cell(row: &Row, key: Field) -> String {
    let v = row.get(key);
    match key {
        Pid if row.members.len() > 1 => String::new(),
        Pid => reading(v, ""),
        Cpu | GpuLoad | Shared => pct(v),
        Ram => {
            let s = bytes(v.map(|n| n as u64));
            if row.rss && v.is_some() {
                format!("~{s}")
            } else {
                s
            }
        }
        Vram | Graphics => v.map_or_else(|| "-".into(), |n| format!("{} MiB", mib(n as u64))),
        _ => rate(v),
    }
}

const FALLBACK: &str = "\u{f1b2}";

pub(super) fn app_icon(theme: &Theme, name: &str) -> (&'static str, Color) {
    let lower = name.to_ascii_lowercase();
    match lower.trim_end_matches(".exe") {
        "mintop" => (MARK, theme.accent),
        "chatgpt" | "codex" | "codex-cli" | "codex-code-mode-host" => ("\u{ec81}", theme.accent),
        "claude" | "claude-desktop" => ("\u{ec82}", theme.icon_accent),
        "chrome"
        | "google-chrome"
        | "chromium"
        | "chrome_crashpad_handler"
        | "msedge"
        | "safari" => ("\u{f268}", theme.cpu),
        "firefox" | "firefox-bin" => ("\u{f269}", theme.icon_accent),
        "kitty" | "kitten" => ("\u{f489}", theme.vram),
        "fish" => ("\u{ee41}", theme.accent),
        "zsh" | "bash" | "sh" | "tmux" | "wezterm-gui" | "alacritty" | "terminal"
        | "windowsterminal" | "cmd" | "powershell" | "pwsh" => ("\u{f489}", theme.cpu),
        "vim" | "nvim" => ("\u{e7c5}", theme.accent),
        "code" | "code-insiders" | "agy" | "xcode" => ("\u{f0a1e}", theme.cpu),
        "node" | "node_repl" | "npm" | "bun" => ("\u{e719}", theme.accent),
        "rustc" | "cargo" | "rust-analyzer" => ("\u{f1617}", theme.icon_accent),
        "go" | "gopls" => ("\u{e627}", theme.cpu),
        "qs" | "quickshell" => ("\u{f003b}", theme.cpu),
        "mpv" | "mpvpaper" | "vlc" | "ffmpeg" => ("\u{f008}", theme.memory),
        "discord" | "discordcanary" => ("\u{f1ff}", theme.memory),
        "spotify" => ("\u{f1bc}", theme.accent),
        "steam" | "steamwebhelper" => ("\u{f1b6}", theme.cpu),
        "warp-svc" => ("\u{e792}", theme.icon_accent),
        "rclone" | "syncthing" => ("\u{f063f}", theme.cpu),
        "pipewire" | "wireplumber" | "pipewire-pulse" | "pulseaudio" | "coreaudiod" => {
            ("\u{f025}", theme.danger)
        }
        "fcitx5" | "ibus-daemon" => ("\u{f030c}", theme.memory),
        "networkmanager" | "tailscaled" | "tailremote" | "iwd" | "wpa_supplicant" => {
            ("\u{f06f3}", theme.download)
        }
        "dolphin" | "thunar" | "nautilus" | "yazi" | "finder" | "explorer" => {
            ("\u{f07b}", theme.vram)
        }
        "kwin_wayland" | "xwayland" | "xorg" | "windowserver" | "dwm" => ("\u{f0a07}", theme.cpu),
        "btop" | "htop" | "ananicy-cpp" => ("\u{f469}", theme.accent),
        "svchost" | "services" | "launchd" => ("\u{f013}", theme.quiet),
        n if n.starts_with("nvidia") => ("\u{f0fb2}", theme.accent),
        n if n.starts_with("python") || n.starts_with("fastmcp") => ("\u{e73c}", theme.vram),
        n if n.starts_with("systemd") => ("\u{f17c}", theme.cpu),
        n if n.starts_with("docker") || n.starts_with("containerd") => ("\u{f21f}", theme.cpu),
        n if n.starts_with("hypr") => ("\u{f359}", theme.cpu),
        n if n.starts_with("bluetooth") => ("\u{f293}", theme.cpu),
        n if n.starts_with("dbus") => ("\u{f0328}", theme.memory),
        n if n.starts_with("xdg-") => ("\u{f08c6}", theme.cpu),
        n if n.ends_with('d') || n.ends_with("-daemon") => ("\u{f013}", theme.quiet),
        _ => (FALLBACK, theme.quiet),
    }
}

impl Canvas<'_> {
    fn name(&mut self, r: Rect, row: &Row, view: &View, expanded: bool, focus: bool) {
        let mut x = r.x;
        let marker = if row.child {
            x += 1;
            "╰"
        } else if row.members.len() == 1 {
            ""
        } else if expanded {
            self.icon("\u{eab4}", "▾")
        } else {
            self.icon("\u{eab6}", "▸")
        };
        self.put(x, r.y, 1, marker, self.theme.quiet);
        x += if self.rect.width < 58 && marker.is_empty() {
            0
        } else {
            2
        };
        if self.nerd && self.rect.width >= 58 && r.right().saturating_sub(x) >= 10 {
            let mut icon = app_icon(&self.theme, &row.title);
            if icon.0 == FALLBACK
                && let Some(exe) = view.s.processes[row.members[0]]
                    .exe
                    .file_name()
                    .and_then(|s| s.to_str())
            {
                icon = app_icon(&self.theme, exe);
            }
            if icon.0 == MARK {
                self.leaf(x, r.y, icon.1);
            } else {
                let ink = if self.theme.multicolor {
                    icon.1
                } else {
                    self.theme.icon_accent
                };
                self.put(x, r.y, 1, icon.0, ink);
            }
            x += 3;
        }
        let count = if row.members.len() > 1 {
            format!(" ({})", row.members.len())
        } else {
            String::new()
        };
        let space = r.right().saturating_sub(x);
        let count = if self.rect.width < 58 && space < width(&count) + 4 {
            String::new()
        } else {
            count
        };
        let name = fit(&row.title, space.saturating_sub(width(&count)).max(1));
        self.put(
            x,
            r.y,
            space,
            &name,
            if focus {
                Style::new().fg(self.theme.selected_text).bold()
            } else {
                Style::new().fg(self.theme.text)
            },
        );
        self.put(
            x + width(&name),
            r.y,
            space.saturating_sub(width(&name)),
            &count,
            self.theme.quiet,
        );
    }

    fn caption(&mut self, r: Rect, page: Page, table: &Table, adapter: Option<(usize, usize)>) {
        let mut title = String::new();
        if self.nerd {
            title += match page {
                Page::Gpu => "\u{f0fb2}  ",
                _ if table.flat => "\u{f0645}  ",
                _ => "\u{f003b}  ",
            };
        }
        if page == Page::Gpu {
            title += "GPU ";
            if let Some((i, n)) = adapter {
                title += &format!("{i}/{n} ");
            }
        }
        title += if table.flat {
            "Processes"
        } else {
            "Applications"
        };
        if !table.filter.is_empty() {
            title += self.icon("   \u{f002} ", "   / ");
            title += &table.filter;
        }
        let n = table.rows.len();
        let pos = if n == 0 { 0 } else { table.cursor + 1 };
        let index = format!("{pos} / {n}");
        let mut right = r.right() - 1 - width(&index);
        self.put(right, r.y, width(&index), &index, self.theme.quiet);
        if self.rect.width >= 64 {
            let axis = self.icon("\u{f012a}  60s · 0 to 100%", "60s · 0 to 100%");
            right -= width(axis) + 3;
            self.put(right, r.y, width(axis), axis, self.theme.quiet);
        }
        let left = r.x + 1;
        self.put(
            left,
            r.y,
            right.saturating_sub(left + 2),
            &title,
            Style::new().fg(self.theme.highlight()).bold(),
        );
        let start = left + width(&title) + 2;
        self.rule(
            start,
            r.y,
            right.saturating_sub(start + 2),
            self.surface(self.theme.background),
        );
    }

    pub(super) fn table(
        &mut self,
        r: Rect,
        view: &View,
        page: Page,
        device: &str,
        table: &mut Table,
    ) {
        let gpus = devices(&view.s, page, device);
        let cols = columns(r.width - 2, table.sort, gpus);
        let vram = self.theme.vram_text(self.transparent);
        let compact = self.rect.width < 58 || self.rect.height < 15;
        let header = if compact { 1 } else { 2 };
        table.visible = r.height.saturating_sub(header).into();
        table.follow();
        let adapter = (page == Page::Gpu && view.s.gpus.len() > 1 && !device.is_empty())
            .then(|| (selected(&view.s, device) + 1, view.s.gpus.len()));
        if !compact {
            self.caption(r, page, table, adapter);
        }
        let mut y = r.y + header - 1;
        self.fill(
            Rect::new(r.x, y, r.width, 1),
            self.surface(self.theme.header),
        );
        let mut x = r.x + 1;
        for &(key, w) in &cols {
            let mut label = match key {
                Name if compact && table.flat => "Name",
                Name if compact => "App",
                Graphics if compact => "GRAM",
                Read if compact => "Read",
                Write if compact => "Write",
                Name if table.flat => "Process",
                Name => "Application",
                Shared
                    if gpus
                        .iter()
                        .filter(|g| g.shared)
                        .all(|g| g.name.starts_with("Intel")) =>
                {
                    "Intel"
                }
                _ => key.heading(&view.s),
            }
            .to_string();
            if compact
                && key == Name
                && let Some((i, n)) = adapter
            {
                label = format!("GPU{i}/{n}");
            }
            let mut style = Style::new().fg(tint(&self.theme, key, vram));
            if self.transparent {
                style = style.bold();
                if key == table.sort {
                    style = style.underlined();
                }
            }
            if key == table.sort {
                label += if compact {
                    if table.asc { "↑" } else { "↓" }
                } else if table.asc {
                    self.icon(" \u{f431}", " ↑")
                } else {
                    self.icon(" \u{f433}", " ↓")
                };
                style = style.bold();
            }
            if key == Name {
                let indent = if compact {
                    0
                } else if self.nerd && width(&label) + 5 <= w {
                    5
                } else {
                    2
                };
                if width(&label) + indent > w {
                    label = label.replacen("Application", "App", 1);
                }
                self.put(x + indent, y, w - indent, &label, style);
            } else {
                self.right(x + w, y, w, &label, style);
            }
            self.hits.push((Rect::new(x, y, w, 1), Action::Sort(key)));
            x += w;
        }
        y += 1;
        let n = table.rows.len();
        if n == 0 {
            let msg = if page == Page::Gpu && table.filter.is_empty() {
                if gpus.is_empty() {
                    "Press 1 to return to Tasks"
                } else if gpus
                    .iter()
                    .all(|g| g.clients.is_empty() && !g.client_status.is_empty())
                {
                    "GPU client list unavailable"
                } else {
                    "No GPU clients reported"
                }
            } else {
                "No matching tasks"
            };
            self.put(r.x + 2, y, r.width - 4, msg, self.theme.quiet);
        }
        for (offset, row) in table
            .rows
            .iter()
            .skip(table.offset)
            .take(table.visible)
            .enumerate()
        {
            let idx = offset + table.offset;
            let focused = table.cursor == idx;
            let line = Rect::new(r.x, y, r.width, 1);
            self.hits.push((line, Action::Row(idx)));
            if focused {
                self.fill(line, self.theme.selected);
                self.put(r.x, y, 1, "▌", self.theme.highlight());
            } else if offset % 2 == 1 {
                self.fill(line, self.surface(self.theme.alternate_row));
            }
            let mut x = r.x + 1;
            for &(key, w) in &cols {
                if key == Name {
                    self.name(
                        Rect::new(x, y, w - 1, 1),
                        row,
                        view,
                        table.expanded.contains(&row.key.0),
                        focused,
                    );
                } else {
                    let label = if compact && w <= 8 {
                        super::compact::value(row, key)
                    } else {
                        cell(row, key)
                    };
                    let color = if label == "-" {
                        self.theme.muted
                    } else if key != Pid && row.get(key) == Some(0.) {
                        self.theme.quiet
                    } else {
                        tint(&self.theme, key, vram)
                    };
                    let mut style = Style::new().fg(color);
                    if focused
                        || matches!(key, Vram | Graphics) && row.get(key).is_some_and(|v| v > 0.)
                    {
                        style = style.bold();
                    }
                    self.right(x + w, y, w, &label, style);
                }
                x += w;
            }
            y += 1;
        }
        let h = table.visible;
        if n > h && h > 0 {
            let thumb = (h * h / n).max(1);
            let start = table.offset * (h - thumb) / (n - h);
            for i in 0..h {
                let (glyph, color) = if (start..start + thumb).contains(&i) {
                    ("┃", self.theme.highlight())
                } else {
                    ("│", self.theme.line)
                };
                self.put(r.right(), r.y + header + i as u16, 1, glyph, color);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hybrid_layout_keeps_vram_in_the_compact_view() {
        let devs = [
            Gpu {
                total: Some(4096),
                ..Gpu::default()
            },
            Gpu {
                name: "Intel Iris Xe".into(),
                shared: true,
                ..Gpu::default()
            },
        ];
        assert_eq!(
            columns(54, Cpu, &devs),
            [(Name, 16), (Pid, 9), (Cpu, 8), (Ram, 11), (Vram, 10)]
        );
        assert_eq!(
            columns(76, Cpu, &devs),
            [
                (Name, 21),
                (Pid, 9),
                (Cpu, 8),
                (Ram, 11),
                (GpuLoad, 8),
                (Vram, 10),
                (Shared, 9)
            ]
        );
    }

    #[test]
    fn columns_adapt_and_fit() {
        let devs = [
            Gpu {
                total: Some(4096),
                ..Default::default()
            },
            Gpu {
                shared: true,
                ..Default::default()
            },
        ];
        for w in 54..260 {
            for gpus in [&devs[..], &devs[1..], &[]] {
                for field in Field::ALL {
                    let c = columns(w, field, gpus);
                    assert_eq!(c.iter().map(|p| p.1).sum::<u16>(), w);
                    assert!(c[0].1 >= 10);
                    for f in [Cpu, Ram, Vram, field] {
                        assert_eq!(c.iter().any(|p| p.0 == f), f.available(gpus));
                    }
                }
            }
        }
    }
}
