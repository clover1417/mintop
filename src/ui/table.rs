use super::*;
use crate::{gpu::Gpu, tasks::Row};
use Field::*;

fn columns(w: u16, sort: Field, devs: &[Gpu]) -> Vec<(Field, u16)> {
    let required = |key| matches!(key, Cpu | Ram | Vram) || key == sort;
    let mut occupied = 0;
    let mut fields = Vec::new();
    for key in Field::ALL {
        if key == Name || !key.available(devs) {
            continue;
        }
        let size = match key {
            Pid | Shared => 9,
            Cpu | GpuLoad => 8,
            Ram => 11,
            Vram => 10,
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

fn tint(field: Field) -> Color {
    match field {
        Cpu | Read | Write => ICE,
        Ram | Shared => LILAC,
        GpuLoad | Tcp => MINT,
        Vram => GOLD,
        Name => TEXT,
        Pid => SOFT,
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
        Vram => v.map_or_else(|| "-".into(), |n| format!("{} MiB", mib(n as u64))),
        _ => rate(v),
    }
}

const FALLBACK: &str = "\u{f1b2}";

pub(super) fn app_icon(name: &str) -> (&'static str, Color) {
    let lower = name.to_ascii_lowercase();
    match lower.trim_end_matches(".exe") {
        "mintop" => (MARK, MINT),
        "chatgpt" | "codex" | "codex-cli" | "codex-code-mode-host" => ("\u{ec81}", MINT),
        "claude" | "claude-desktop" => ("\u{ec82}", PEACH),
        "chrome"
        | "google-chrome"
        | "chromium"
        | "chrome_crashpad_handler"
        | "msedge"
        | "safari" => ("\u{f268}", ICE),
        "firefox" | "firefox-bin" => ("\u{f269}", PEACH),
        "kitty" | "kitten" => ("\u{f489}", GOLD),
        "fish" => ("\u{ee41}", MINT),
        "zsh" | "bash" | "sh" | "tmux" | "wezterm-gui" | "alacritty" | "terminal"
        | "windowsterminal" | "cmd" | "powershell" | "pwsh" => ("\u{f489}", ICE),
        "vim" | "nvim" => ("\u{e7c5}", MINT),
        "code" | "code-insiders" | "agy" | "xcode" => ("\u{f0a1e}", ICE),
        "node" | "node_repl" | "npm" | "bun" => ("\u{e719}", MINT),
        "rustc" | "cargo" | "rust-analyzer" => ("\u{f1617}", PEACH),
        "go" | "gopls" => ("\u{e627}", ICE),
        "qs" | "quickshell" => ("\u{f003b}", ICE),
        "mpv" | "mpvpaper" | "vlc" | "ffmpeg" => ("\u{f008}", LILAC),
        "discord" | "discordcanary" => ("\u{f1ff}", LILAC),
        "spotify" => ("\u{f1bc}", MINT),
        "steam" | "steamwebhelper" => ("\u{f1b6}", ICE),
        "warp-svc" => ("\u{e792}", PEACH),
        "rclone" | "syncthing" => ("\u{f063f}", ICE),
        "pipewire" | "wireplumber" | "pipewire-pulse" | "pulseaudio" | "coreaudiod" => {
            ("\u{f025}", ROSE)
        }
        "fcitx5" | "ibus-daemon" => ("\u{f030c}", LILAC),
        "networkmanager" | "tailscaled" | "tailremote" | "iwd" | "wpa_supplicant" => {
            ("\u{f06f3}", MINT)
        }
        "dolphin" | "thunar" | "nautilus" | "yazi" | "finder" | "explorer" => ("\u{f07b}", GOLD),
        "kwin_wayland" | "xwayland" | "xorg" | "windowserver" | "dwm" => ("\u{f0a07}", ICE),
        "btop" | "htop" | "ananicy-cpp" => ("\u{f469}", MINT),
        "svchost" | "services" | "launchd" => ("\u{f013}", SOFT),
        n if n.starts_with("nvidia") => ("\u{f0fb2}", MINT),
        n if n.starts_with("python") || n.starts_with("fastmcp") => ("\u{e73c}", GOLD),
        n if n.starts_with("systemd") => ("\u{f17c}", ICE),
        n if n.starts_with("docker") || n.starts_with("containerd") => ("\u{f21f}", ICE),
        n if n.starts_with("hypr") => ("\u{f359}", ICE),
        n if n.starts_with("bluetooth") => ("\u{f293}", ICE),
        n if n.starts_with("dbus") => ("\u{f0328}", LILAC),
        n if n.starts_with("xdg-") => ("\u{f08c6}", ICE),
        n if n.ends_with('d') || n.ends_with("-daemon") => ("\u{f013}", SOFT),
        _ => (FALLBACK, SOFT),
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
        self.put(x, r.y, 1, marker, SOFT);
        x += 2;
        if self.nerd && r.right().saturating_sub(x) >= 10 {
            let mut icon = app_icon(&row.title);
            if icon.0 == FALLBACK
                && let Some(exe) = view.s.processes[row.members[0]]
                    .exe
                    .file_name()
                    .and_then(|s| s.to_str())
            {
                icon = app_icon(exe);
            }
            if icon.0 == MARK {
                self.leaf(x, r.y, icon.1);
            } else {
                self.put(x, r.y, 1, icon.0, icon.1);
            }
            x += 3;
        }
        let count = if row.members.len() > 1 {
            format!(" ({})", row.members.len())
        } else {
            String::new()
        };
        let space = r.right().saturating_sub(x);
        let name = fit(&row.title, space.saturating_sub(width(&count)).max(1));
        self.put(
            x,
            r.y,
            space,
            &name,
            if focus {
                Style::new().fg(GOLD).bold()
            } else {
                Style::new().fg(TEXT)
            },
        );
        self.put(
            x + width(&name),
            r.y,
            space.saturating_sub(width(&name)),
            &count,
            SOFT,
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
        self.put(right, r.y, width(&index), &index, SOFT);
        if self.rect.width >= 64 {
            let axis = self.icon("\u{f012a}  60s · 0 to 100%", "60s · 0 to 100%");
            right -= width(axis) + 3;
            self.put(right, r.y, width(axis), axis, SOFT);
        }
        let left = r.x + 1;
        self.put(
            left,
            r.y,
            right.saturating_sub(left + 2),
            &title,
            Style::new().fg(GOLD).bold(),
        );
        let start = left + width(&title) + 2;
        self.rule(start, r.y, right.saturating_sub(start + 2), BG);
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
        table.visible = r.height.saturating_sub(2).into();
        table.follow();
        let adapter = (page == Page::Gpu && view.s.gpus.len() > 1 && !device.is_empty())
            .then(|| (selected(&view.s, device) + 1, view.s.gpus.len()));
        self.caption(r, page, table, adapter);
        let mut y = r.y + 1;
        self.fill(Rect::new(r.x, y, r.width, 1), BAND);
        let mut x = r.x + 1;
        for &(key, w) in &cols {
            let mut label = match key {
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
                _ => key.label(),
            }
            .to_string();
            let mut style = Style::new().fg(tint(key));
            if key == table.sort {
                label += if table.asc {
                    self.icon(" \u{f431}", " ↑")
                } else {
                    self.icon(" \u{f433}", " ↓")
                };
                style = style.bold();
            }
            if key == Name {
                let indent = if self.nerd && width(&label) + 5 <= w {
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
            self.put(r.x + 2, y, r.width - 4, msg, SOFT);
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
                self.fill(line, FOCUS);
                self.put(r.x, y, 1, "▌", GOLD);
            } else if offset % 2 == 1 {
                self.fill(line, ALT);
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
                    let label = cell(row, key);
                    let color = if label == "-" {
                        DIM
                    } else if key != Pid && row.get(key) == Some(0.) {
                        SOFT
                    } else {
                        tint(key)
                    };
                    let mut style = Style::new().fg(color);
                    if focused || key == Vram && row.get(Vram).is_some_and(|v| v > 0.) {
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
                    ("┃", GOLD)
                } else {
                    ("│", GRID)
                };
                self.put(r.right(), r.y + 2 + i as u16, 1, glyph, color);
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
