use crate::presets::{MINT, MINT_LIGHT, PRESETS};
use ratatui::style::Color;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Background {
    #[default]
    Auto,
    On,
    Off,
}

impl Background {
    pub fn name(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::On => "on",
            Self::Off => "off",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Auto => Self::On,
            Self::On => Self::Off,
            Self::Off => Self::Auto,
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
pub struct TerminalColors {
    pub bg: Option<Color>,
    pub fg: Option<Color>,
    pub palette: [Option<Color>; 16],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    pub background: Color,
    pub panel: Color,
    pub header: Color,
    pub alternate_row: Color,
    pub selected: Color,
    pub selected_text: Color,
    pub title: Color,
    pub text: Color,
    pub quiet: Color,
    pub muted: Color,
    pub line: Color,
    pub accent: Color,
    pub cpu: Color,
    pub memory: Color,
    pub vram: Color,
    pub download: Color,
    pub upload: Color,
    pub icon_accent: Color,
    pub danger: Color,
    pub multicolor: bool,
}

pub const fn hex(value: &str) -> Color {
    const fn digit(c: u8) -> u8 {
        match c {
            b'0'..=b'9' => c - b'0',
            b'a'..=b'f' => c - b'a' + 10,
            b'A'..=b'F' => c - b'A' + 10,
            _ => panic!("invalid hex digit"),
        }
    }
    let [b'#', r, rr, g, gg, b, bb] = *value.as_bytes() else {
        panic!("expected #rrggbb")
    };
    Color::Rgb(
        digit(r) * 16 + digit(rr),
        digit(g) * 16 + digit(gg),
        digit(b) * 16 + digit(bb),
    )
}

pub fn blend(a: Color, b: Color, t: f64) -> Color {
    let (Color::Rgb(ar, ag, ab), Color::Rgb(br, bg, bb)) = (a, b) else {
        return b;
    };
    let strength = (t * 100.).round() as i32;
    let mix = |a: u8, b: u8| (a as i32 + (b as i32 - a as i32) * strength / 100) as u8;
    Color::Rgb(mix(ar, br), mix(ag, bg), mix(ab, bb))
}

fn luminance(color: Color) -> f64 {
    let Color::Rgb(r, g, b) = color else {
        unreachable!()
    };
    let linear = |n: u8| {
        let v = f64::from(n) / 255.;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b)
}

pub fn light(c: Color) -> bool {
    luminance(c) > 0.179
}

fn ink(dark: bool) -> Color {
    if dark {
        const { hex("#000000") }
    } else {
        const { hex("#ffffff") }
    }
}

fn readable(color: Color, bg: Color, ratio: f64) -> Color {
    let darken = light(bg);
    let target = luminance(bg) + 0.05;
    let meets = |c| {
        let y = luminance(c) + 0.05;
        if darken {
            target >= ratio * y
        } else {
            y >= ratio * target
        }
    };
    if meets(color) {
        return color;
    }
    // Move all channels together first, preserving the hue even across a polarity change.
    let Color::Rgb(r, g, b) = color else {
        unreachable!()
    };
    let shift = |v: u8| {
        if darken {
            v - r.min(g).min(b)
        } else {
            v + (255 - r.max(g).max(b))
        }
    };
    let saturated = Color::Rgb(shift(r), shift(g), shift(b));
    let (mut low, mut high) = if meets(saturated) {
        (color, saturated)
    } else {
        (saturated, ink(darken))
    };
    for _ in 0..8 {
        let mid = blend(low, high, 0.5);
        if meets(mid) {
            high = mid;
        } else {
            low = mid;
        }
    }
    high
}

impl Theme {
    pub fn with_surfaces(self) -> Self {
        let Self {
            background,
            text,
            accent,
            ..
        } = self;
        let pale = !self.multicolor && light(background);
        Self {
            panel: blend(background, text, 0.05),
            header: if pale {
                blend(background, text, 0.08)
            } else {
                blend(background, accent, 0.15)
            },
            alternate_row: blend(background, text, 0.03),
            selected: if pale {
                blend(background, text, 0.15)
            } else {
                blend(background, accent, 0.22)
            },
            quiet: blend(background, text, 0.74),
            muted: blend(background, text, 0.51),
            line: blend(background, accent, 0.42),
            title: text,
            selected_text: if self.multicolor { self.vram } else { text },
            ..self
        }
    }

    pub fn reading(&self, metric: Color) -> Color {
        if self.multicolor { metric } else { self.text }
    }

    pub fn highlight(&self) -> Color {
        if self.multicolor {
            self.vram
        } else {
            self.accent
        }
    }

    pub fn vram_text(&self, transparent: bool) -> Color {
        if transparent && !self.multicolor {
            blend(self.vram, ink(light(self.background)), 0.46)
        } else {
            self.vram
        }
    }

    pub fn strip(self) -> [Color; 6] {
        if !self.multicolor {
            return [
                self.selected,
                self.line,
                self.accent,
                self.vram,
                self.quiet,
                self.text,
            ];
        }
        [
            self.accent,
            self.cpu,
            self.memory,
            self.vram,
            self.icon_accent,
            self.danger,
        ]
    }

    pub fn terminal(term: &TerminalColors) -> Self {
        let background = term.bg.or(term.palette[0]);
        let fallback = if background.is_some_and(light) {
            MINT_LIGHT
        } else {
            MINT
        };
        let background = background.unwrap_or(fallback.background);
        let text = term.fg.or(term.palette[7]).unwrap_or(fallback.text);
        let ink = |i: usize, default| term.palette[i].or(term.palette[i + 8]).unwrap_or(default);
        let accent = ink(6, ink(2, fallback.accent));
        let danger = ink(1, fallback.danger);
        let vram = ink(3, fallback.vram);
        Self {
            background,
            text,
            accent,
            cpu: ink(4, accent),
            memory: accent,
            vram,
            download: accent,
            upload: ink(4, accent),
            icon_accent: text,
            danger,
            multicolor: false,
            ..fallback
        }
        .with_surfaces()
    }

    pub fn edge(&self, ink: Color, transparent: bool) -> Color {
        if !self.multicolor {
            self.line
        } else if transparent {
            blend(self.line, ink, 0.38)
        } else {
            blend(self.background, ink, 0.42)
        }
    }

    pub fn transparent(self, mode: Background, bg: Option<Color>) -> bool {
        match mode {
            Background::On => true,
            Background::Off => false,
            Background::Auto => !light(self.background) && bg.is_some_and(|b| !light(b)),
        }
    }

    pub fn resolve(mut self, transparent: bool, bg: Option<Color>) -> Self {
        if !transparent && self == MINT {
            return self;
        }
        let backdrop = if transparent {
            bg.unwrap_or(self.background)
        } else {
            self.background
        };
        let pale = light(backdrop);
        let clash = pale != light(self.background);
        if clash {
            self.background = backdrop;
            self.text = readable(self.text, backdrop, 7.);
            self = self.with_surfaces();
        }
        if transparent {
            if self.multicolor {
                self.quiet = blend(self.quiet, self.text, 0.15);
            } else {
                self.text = blend(self.text, ink(pale), 0.60);
                self.quiet = blend(self.quiet, self.text, 0.76);
                self.muted = blend(self.muted, self.text, 0.40);
            }
        }
        let mut worst = backdrop;
        for c in [
            &mut self.background,
            &mut self.panel,
            &mut self.header,
            &mut self.selected,
            &mut self.alternate_row,
        ] {
            if light(*c) != pale {
                *c = blend(backdrop, *c, 0.18);
                if light(*c) != pale {
                    *c = backdrop;
                }
            }
            // Kitty treats even an explicit fill matching its default RGB as transparent.
            if !self.multicolor
                && Some(*c) == bg
                && let Color::Rgb(_, _, blue) = c
            {
                *blue ^= 1;
            }
            if (luminance(*c) > luminance(worst)) != pale {
                worst = *c;
            }
        }
        for color in [
            &mut self.accent,
            &mut self.cpu,
            &mut self.memory,
            &mut self.vram,
            &mut self.download,
            &mut self.upload,
            &mut self.icon_accent,
            &mut self.danger,
            &mut self.selected_text,
            &mut self.quiet,
        ] {
            *color = readable(*color, worst, 4.5);
        }
        let primary = if clash { 7. } else { 4.5 };
        self.text = readable(self.text, worst, primary);
        self.title = readable(self.title, worst, primary);
        self.muted = readable(self.muted, worst, if transparent { 3.5 } else { 3. });
        self.line = readable(
            self.line,
            if self.multicolor { backdrop } else { worst },
            3.1,
        );
        self
    }
}

pub const TERMINAL: usize = 2;

pub fn presets(term: &TerminalColors) -> Vec<(String, Theme)> {
    let mut themes: Vec<_> = PRESETS
        .iter()
        .map(|&(name, theme)| (name.into(), theme))
        .collect();
    themes.insert(TERMINAL, ("terminal".into(), Theme::terminal(term)));
    themes
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contrast(a: Color, b: Color) -> f64 {
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn every_palette_on_solid_dark_light_and_forced_backgrounds() {
        let themes = presets(&TerminalColors::default());
        assert_eq!(
            themes.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(),
            [
                "mint",
                "mint light",
                "terminal",
                "red",
                "orange",
                "yellow",
                "green",
                "blue",
                "indigo",
                "violet",
                "catppuccin mocha",
                "catppuccin latte",
                "gruvbox",
                "tokyo night",
                "nord",
                "dracula",
                "rose pine",
                "everforest",
                "kanagawa"
            ]
        );
        for (name, source) in themes {
            for bg in [
                None,
                Some(hex("#15171f")),
                Some(hex("#faf4e8")),
                Some(hex("#747474")),
                Some(hex("#828285")),
            ] {
                let t = source.resolve(bg.is_some(), bg);
                let surface = bg.unwrap_or(t.background);
                let check = |fg, bg, min| {
                    let ratio = contrast(fg, bg);
                    assert!(
                        ratio >= min,
                        "{name}: {fg} on {bg} = {ratio}, expected {min}"
                    );
                };
                let inks = [
                    t.accent,
                    t.cpu,
                    t.memory,
                    t.vram,
                    t.icon_accent,
                    t.danger,
                    t.download,
                    t.upload,
                ];
                for fg in [
                    t.text,
                    t.title,
                    t.quiet,
                    t.selected_text,
                    t.vram_text(bg.is_some()),
                ]
                .into_iter()
                .chain(inks)
                {
                    check(fg, surface, 4.5);
                    check(fg, t.background, 4.5);
                    check(fg, t.alternate_row, 4.5);
                    check(fg, t.panel, 4.5);
                    check(fg, t.header, 4.5);
                    check(fg, t.selected, 4.5);
                }
                check(t.muted, surface, 3.);
                if t == MINT {
                    // The original solid grid and missing-value marks are intentionally dimmer.
                    check(t.line, surface, 2.28);
                    check(t.muted, t.selected, 2.64);
                } else {
                    check(t.muted, t.selected, 3.);
                    check(t.line, surface, 3.);
                    for ink in inks {
                        check(t.edge(ink, bg.is_some()), surface, 3.);
                    }
                }
            }
        }
    }

    #[test]
    fn light_themes_require_explicit_transparency() {
        let term = TerminalColors {
            bg: Some(hex("#fafafa")),
            ..Default::default()
        };
        for (name, theme) in presets(&term) {
            assert!(!theme.transparent(Background::Auto, term.bg), "{name}");
            assert!(theme.transparent(Background::On, term.bg), "{name}");
        }
    }

    #[test]
    fn solid_surfaces_stay_distinct_from_the_terminal_default() {
        for (_, theme) in presets(&TerminalColors::default()).into_iter().skip(1) {
            for bg in [
                theme.background,
                theme.panel,
                theme.header,
                theme.alternate_row,
                theme.selected,
            ] {
                for transparent in [false, true] {
                    let t = theme.resolve(transparent, Some(bg));
                    for fill in [t.background, t.panel, t.header, t.alternate_row, t.selected] {
                        assert_ne!(fill, bg);
                    }
                }
            }
        }
    }

    #[test]
    fn hue_accents_match_the_picker_on_dark_surfaces() {
        for (name, theme) in &presets(&TerminalColors::default())[3..10] {
            for bg in [None, Some(hex("#101216")), Some(hex("#15171f"))] {
                let active = theme.resolve(bg.is_some(), bg);
                assert_eq!(active.accent, theme.accent, "{name}");
                assert_ne!(active.accent, active.danger);
            }
        }
    }

    #[test]
    fn terminal_uses_reported_colors_and_bright_fallbacks() {
        let mut term = TerminalColors {
            bg: Some(hex("#23232d")),
            fg: Some(hex("#e3e3e3")),
            ..Default::default()
        };
        term.palette[6] = Some(hex("#b8d5bf"));
        term.palette[12] = Some(hex("#8fb2f6"));
        term.palette[1] = Some(hex("#ef9193"));
        let t = Theme::terminal(&term);
        assert_eq!(Some(t.background), term.bg);
        assert_eq!(Some(t.text), term.fg);
        assert_eq!(Some(t.accent), term.palette[6]);
        assert_eq!(Some(t.cpu), term.palette[12]);
        assert_eq!(Some(t.danger), term.palette[1]);
        assert!(!MINT.transparent(Background::Auto, None));
        assert!(!MINT_LIGHT.transparent(Background::Auto, term.bg));
        assert!(MINT_LIGHT.transparent(Background::On, term.bg));
        assert!(MINT.transparent(Background::Auto, term.bg));
        assert!(!MINT.transparent(Background::Off, term.bg));

        term.bg = None;
        term.palette[0] = Some(hex("#1f1e2a"));
        let t = Theme::terminal(&term);
        assert_eq!(Some(t.background), term.palette[0]);
        assert!(!t.transparent(Background::Auto, term.bg));
    }
}
