use crate::presets::{MINT, MINT_LIGHT};
use crate::theme::{TerminalColors, Theme, blend, light};
use ratatui::style::Color;
use std::{collections::HashMap, fs, io, path::Path};

fn color(s: &str) -> Option<Color> {
    if let Some(digits) = s.strip_prefix('#') {
        if !digits.bytes().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        let channel = |i| u8::from_str_radix(&digits[i..i + 2], 16).ok();
        return match digits.len() {
            6 => Some(Color::Rgb(channel(0)?, channel(2)?, channel(4)?)),
            2 => {
                let n = channel(0)?;
                Some(Color::Rgb(n, n, n))
            }
            _ => None,
        };
    }
    let mut values = s.split_whitespace();
    let mut next = || values.next()?.parse().ok();
    let rgb = Color::Rgb(next()?, next()?, next()?);
    values.next().is_none().then_some(rgb)
}

fn parse(input: &str, term: &TerminalColors) -> (Theme, bool) {
    let mut colors = HashMap::new();
    let mut broken = false;
    for line in input.lines().map(str::trim) {
        let Some(rest) = line.strip_prefix("theme[") else {
            continue;
        };
        let Some((key, raw)) = rest.split_once(']') else {
            broken = true;
            continue;
        };
        let Some(value) = raw.trim_start().strip_prefix('=').map(str::trim) else {
            broken = true;
            continue;
        };
        let value = value
            .strip_prefix('"')
            .and_then(|v| v.split_once('"'))
            .map_or(value, |(v, _)| v)
            .trim();
        if value.is_empty() {
            if key == "main_bg" {
                colors.insert(key, term.bg.unwrap_or(MINT.background));
            }
        } else if let Some(c) = color(value) {
            colors.insert(key, c);
        } else {
            broken = true;
        }
    }
    let get = |keys: &[&str], fallback| {
        keys.iter()
            .find_map(|k| colors.get(k).copied())
            .unwrap_or(fallback)
    };
    let bg = get(&["main_bg"], term.bg.unwrap_or(MINT.background));
    let fallback = if light(bg) { MINT_LIGHT } else { MINT };
    let text = get(&["main_fg"], term.fg.unwrap_or(fallback.text));
    let title = get(&["title"], text);
    let accent = get(&["hi_fg", "proc_box", "proc_misc"], title);
    let vram = get(
        &[
            "gpu_box",
            "gpu_mid",
            "gpu_start",
            "available_mid",
            "available_start",
            "selected_fg",
        ],
        accent,
    );
    let mut theme = Theme {
        background: bg,
        text,
        accent,
        cpu: get(&["cpu_box", "cpu_mid", "cpu_start"], accent),
        memory: get(&["mem_box", "used_mid", "used_start"], accent),
        vram,
        download: get(&["download_mid", "download_start", "net_box"], accent),
        upload: get(&["upload_mid", "upload_start"], vram),
        icon_accent: title,
        danger: get(&["temp_end", "cpu_end", "used_end"], fallback.danger),
        multicolor: false,
        ..fallback
    }
    .with_surfaces();
    theme.title = title;
    theme.selected = get(&["selected_bg"], theme.selected);
    theme.selected_text = get(&["selected_fg"], text);
    if let Some(&label) = colors.get("graph_text") {
        theme.quiet = blend(theme.quiet, label, 0.20);
    }
    theme.muted = get(&["inactive_fg"], theme.muted);
    theme.line = get(&["div_line", "proc_box", "meter_bg"], theme.line);
    (theme, broken || colors.is_empty())
}

pub fn load(
    dir: &Path,
    term: &TerminalColors,
    themes: &mut Vec<(String, Theme)>,
    message: &mut String,
) {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return,
        Err(_) => {
            *message = "Check the themes folder".into();
            return;
        }
    };
    let mut files: Vec<_> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "theme") && path.is_file())
        .collect();
    files.sort();
    for file in files {
        let name = file.file_name().unwrap().to_string_lossy().into_owned();
        let (theme, broken) = parse(&fs::read_to_string(&file).unwrap_or_default(), term);
        if broken {
            *message = format!("Check the colors in {name}");
        }
        themes.push((name, theme));
    }
}

#[cfg(unix)]
pub fn refresh(dir: &Path, term: &TerminalColors, themes: &mut [(String, Theme)]) {
    for (name, theme) in themes {
        if name.ends_with(".theme")
            && let Ok(input) = fs::read_to_string(dir.join(name))
        {
            *theme = parse(&input, term).0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::hex;

    #[test]
    fn imported_charts_keep_their_inks_out_of_the_table() {
        let input = r##"
            theme[main_bg]="#181818"
            theme[main_fg]="#eeeeee"
            theme[hi_fg]="#99ccff"
            theme[gpu_box]="#ffc480"
            theme[cpu_box]="#aadd99"
            theme[mem_box]="#efadde"
            theme[graph_text]="#dc8a78"
            theme[div_line]="#979797"
        "##;
        let (t, bad) = parse(input, &TerminalColors::default());
        assert!(!bad);
        assert_eq!(t.vram, hex("#ffc480"));
        assert_eq!(t.accent, hex("#99ccff"));
        for ink in [t.cpu, t.memory, t.download, t.upload] {
            assert_eq!(t.reading(ink), t.text);
            assert_eq!(t.edge(ink, false), hex("#979797"));
        }
        assert_eq!(t.icon_accent, t.text);
        assert_ne!(t.quiet, hex("#dc8a78"));
    }

    #[test]
    fn imports_named_roles_grays_and_decimal_rgb() {
        let input = r##"
            # user colors
            theme[main_bg]=""
            theme[main_fg] = "#ef"
            theme[title]="#deEcF2"
            theme[hi_fg]="90  205 230" # shortcut
            theme[cpu_box]="#553366"
            theme[mem_box]="#81beda"
            theme[net_box]="#31b4ee"
            theme[upload_mid]="#fea271"
            theme[selected_bg]="#44"
            theme[selected_fg]="#facade"
            theme[temp_end]="240 80 100"
            theme[unused]=""
        "##;
        let term = TerminalColors {
            bg: Some(hex("#182034")),
            ..Default::default()
        };
        let (t, bad) = parse(input, &term);
        assert!(!bad);
        assert_eq!(Some(t.background), term.bg);
        assert_eq!(t.text, hex("#efefef"));
        assert_eq!(t.title, hex("#deecf2"));
        assert_eq!(t.accent, hex("#5acde6"));
        assert_eq!(t.cpu, hex("#553366"));
        assert_eq!(t.memory, hex("#81beda"));
        assert_eq!(t.download, hex("#31b4ee"));
        assert_eq!(t.upload, hex("#fea271"));
        assert_eq!(t.vram, t.selected_text);
        assert_eq!(t.selected, hex("#444444"));
        assert_eq!(t.selected_text, hex("#facade"));
        assert_eq!(t.danger, hex("#f05064"));
        for s in [
            "#abc", "#rrggbb", "256 1 1", "-1 3 2", "50 80", "1 2 3 4", "#aéabc",
        ] {
            assert_eq!(color(s), None);
        }
    }
}
