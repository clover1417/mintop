use super::{Theme, blend};
use base64::{Engine, engine::general_purpose::STANDARD};
use flate2::{Compression, write::ZlibEncoder};
use ratatui::{buffer::Buffer, layout::Rect, style::Color};
use std::{
    env,
    io::{self, Write},
};

pub(super) fn pixel(base: Color, ink: Color, amount: f64) -> [u8; 4] {
    let Color::Rgb(r, g, b) = blend(base, ink, amount) else {
        unreachable!()
    };
    [r, g, b, (amount * 255.).round() as u8]
}

#[derive(Clone, PartialEq)]
pub struct Plot {
    pub area: Rect,
    pub color: Color,
    pub panel: Color,
    pub scale: f64,
    pub values: [Option<f64>; 60],
}

impl Plot {
    pub fn blocks(&self, buf: &mut Buffer, theme: &Theme) {
        let a = self.area;
        if a.is_empty() {
            return;
        }
        let columns = usize::from(a.width).min(60);
        let column = |i| a.x + (i * usize::from(a.width) / columns) as u16;
        let mut peaks = [None::<f64>; 60];
        for (age, value) in self.values.iter().rev().enumerate() {
            if let Some(value) = value {
                let peak = &mut peaks[columns - 1 - age * columns / 60];
                *peak = Some(value.max(peak.unwrap_or(0.)));
            }
        }
        let height = u32::from(a.height);
        for (i, &value) in peaks[..columns].iter().enumerate() {
            let (left, right) = (column(i), column(i + 1));
            let level = value.map_or(0, |v| {
                let n = ((v / self.scale).min(1.) * f64::from(height * 8)).round() as u32;
                n.max(u32::from(v > 0.))
            });
            for j in 0..height {
                let row = a.bottom() - 1 - j as u16;
                let units = level.saturating_sub(8 * j).min(8);
                let (symbol, color) = if units > 0 {
                    let symbol = [' ', '▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'][units as usize];
                    let color = if level > (j + 1) * 8 {
                        blend(
                            if self.panel == Color::Reset {
                                theme.background
                            } else {
                                self.panel
                            },
                            self.color,
                            f64::from(20 + 40 * j / height) / 100.,
                        )
                    } else {
                        self.color
                    };
                    (symbol, color)
                } else if j == 0 && value == Some(0.) {
                    ('_', theme.muted)
                } else {
                    if i.is_multiple_of((columns / 6).max(1))
                        || (j == height / 2 && i.is_multiple_of(2))
                    {
                        buf[(left, row)]
                            .set_char('·')
                            .set_fg(theme.line)
                            .set_bg(self.panel);
                    }
                    continue;
                };
                for x in left..right {
                    buf[(x, row)]
                        .set_char(symbol)
                        .set_fg(color)
                        .set_bg(self.panel);
                }
            }
        }
    }

    pub(super) fn raster(&self, w: usize, h: usize) -> Vec<u8> {
        if self.panel == Color::Reset {
            self.render::<4>(w, h)
        } else {
            self.render::<3>(w, h)
        }
    }

    fn render<const N: usize>(&self, w: usize, h: usize) -> Vec<u8> {
        const PAD: usize = 5;
        let background = if N == 4 {
            Color::Reset
        } else {
            blend(self.panel, self.color, 0.03)
        };
        let shade =
            |base, amount| -> [u8; N] { pixel(base, self.color, amount)[..N].try_into().unwrap() };
        let guide = shade(self.panel, if N == 4 { 0.22 } else { 0.15 });
        let shades: [_; 101] = std::array::from_fn(|i| shade(background, i as f64 / 100.));
        let dx = (w - 1 - 2 * PAD) as f64 / 59.;
        let span = h - 1 - 2 * PAD;
        let mut pixels = vec![shades[0]; w * h];
        for j in 0..5 {
            let start = (PAD + span * j / 4) * w;
            pixels[start..start + w].fill(guide);
        }
        let mut put = |x: usize, y: usize, c| pixels[y * w + x] = c;
        for age in (0..60).step_by(10) {
            let x = w - 1 - PAD - (dx * f64::from(age)).round() as usize;
            for y in (PAD..h - PAD).step_by(4) {
                put(x, y, guide);
                put(x, y + 1, guide);
            }
        }

        let tint = |strength: f64| shades[strength as usize];
        let mut last = None;
        for (i, v) in self.values.iter().enumerate() {
            let Some(v) = v else {
                last = None;
                continue;
            };
            let cx = PAD + (dx * i as f64).round() as usize;
            let cy = (h - 1 - PAD) as f64 - span as f64 * (v / self.scale).min(1.);
            let (lx, ly) = last.unwrap_or((cx, cy));
            let slope = (cy - ly) / (cx - lx).max(1) as f64;
            let half = (1. + slope * slope).sqrt();
            for x in lx..=cx {
                let edge = ly + slope * (x - lx) as f64;
                let low = (cy.min(ly) - 2.).max(edge - half - 1.) as usize;
                for y in low..h - PAD {
                    let distance = y as f64 - edge;
                    let strength = 1.45 - distance.abs() / half;
                    if strength > 0. && y as f64 <= ly.max(cy) + 2. {
                        put(x, y, tint(100. * strength.min(1.)));
                    } else if distance > 0. {
                        let fill = 32. * (h - PAD - y) as f64 / ((h - PAD) as f64 - edge).max(1.);
                        put(x, y, tint(9. + fill.trunc()));
                    }
                }
            }
            last = Some((cx, cy));
            if i == 59 {
                for x in cx - PAD..=cx + PAD {
                    for y in cy as usize - PAD..=cy as usize + PAD {
                        let d = (x.abs_diff(cx) as f64).hypot(y as f64 - cy);
                        if d <= 5. {
                            put(x, y, if d <= 3. { shades[100] } else { tint(30.) });
                        }
                    }
                }
            }
        }
        pixels.into_flattened()
    }
}

#[derive(PartialEq)]
pub enum Graphic {
    Chart(Box<Plot>),
    Leaf { area: Rect, ink: Color, base: Color },
}

impl Graphic {
    pub(super) fn area(&self) -> Rect {
        match self {
            Self::Chart(chart) => chart.area,
            Self::Leaf { area, .. } => *area,
        }
    }

    fn encoded(&self) -> io::Result<(usize, usize, usize, String)> {
        let (w, h, pixels) = match self {
            Self::Chart(chart) => {
                let area = chart.area;
                let w = (usize::from(area.width) * 12).clamp(12, 1280);
                let h = usize::from(area.height.max(1)) * 26;
                (w, h, chart.raster(w, h))
            }
            Self::Leaf { ink, base, .. } => super::leaf::raster(*ink, *base),
        };
        let mut zip = ZlibEncoder::new(Vec::new(), Compression::fast());
        zip.write_all(&pixels)?;
        Ok((
            w,
            h,
            pixels.len() / (w * h) * 8,
            STANDARD.encode(zip.finish()?),
        ))
    }
}

#[derive(Default)]
pub struct Plots {
    current: Vec<Graphic>,
    pub next: Vec<Graphic>,
    pub enabled: bool,
}

impl Plots {
    pub fn detect() -> Self {
        let enabled = env::var("TERM").as_deref() == Ok("xterm-kitty")
            && env::var_os("KITTY_WINDOW_ID").is_some()
            && ["TMUX", "STY", "NO_COLOR"]
                .iter()
                .all(|key| env::var_os(key).is_none());
        Self {
            enabled,
            ..Self::default()
        }
    }
    pub fn render(&mut self, mut stream: impl Write) -> io::Result<()> {
        let id = |i: usize| (std::process::id() << 5).wrapping_add(i as u32 + 1);
        let mut batch = Vec::new();
        for i in self.next.len()..self.current.len() {
            write!(batch, "\x1b_Ga=d,d=I,i={},q=2;\x1b\\", id(i))?;
        }
        for (i, p) in self.next.iter().enumerate() {
            if self.current.get(i) == Some(p) {
                continue;
            }
            let (w, h, format, data) = p.encoded()?;
            let a = p.area();
            write!(
                batch,
                "\x1b7\x1b[{};{}H\x1b_Ga=T,f={format},o=z,s={w},v={h},i={},p=1,C=1,c={},r={},",
                a.y + 1,
                a.x + 1,
                id(i),
                a.width,
                a.height
            )?;
            let mut chunks = data.as_bytes().chunks(4096).peekable();
            while let Some(chunk) = chunks.next() {
                write!(batch, "q=2,m={};", u8::from(chunks.peek().is_some()))?;
                batch.extend_from_slice(chunk);
                batch.extend_from_slice(b"\x1b\\");
                if chunks.peek().is_some() {
                    batch.extend_from_slice(b"\x1b_G");
                }
            }
            batch.extend_from_slice(b"\x1b8");
        }
        if !batch.is_empty() {
            stream.write_all(&batch)?;
            stream.flush()?;
        }
        self.current = std::mem::take(&mut self.next);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::presets::MINT;
    #[test]
    fn alpha_edges_empty_pixels_and_replacing_cached_images() {
        let mut p = Plot {
            area: Rect::new(0, 0, 30, 3),
            panel: Color::Reset,
            color: MINT.cpu,
            scale: 100.,
            values: [Some(50.); 60],
        };
        let pixels = p.raster(360, 78);
        assert_eq!(pixels.len(), 360 * 78 * 4);
        assert_eq!(pixels[3], 0);
        for data in [pixels, crate::ui::leaf::raster(MINT.accent, Color::Reset).2] {
            let mut alpha = data.as_chunks::<4>().0.iter().map(|c| c[3]);
            assert!(alpha.clone().any(|a| a == 0));
            assert!(alpha.clone().any(|a| a == 255));
            assert!(alpha.any(|a| a > 0 && a < 255));
        }
        let mut ps = Plots::default();
        for (panel, ink, count) in [
            (MINT.panel, MINT.cpu, 2),
            (Color::Reset, MINT.cpu, 2),
            (Color::Reset, MINT.cpu, 0),
            (Color::Reset, MINT.memory, 2),
        ] {
            p.panel = panel;
            p.color = ink;
            ps.next.push(Graphic::Chart(Box::new(p.clone())));
            ps.next.push(Graphic::Leaf {
                area: Rect::new(0, 4, 2, 1),
                ink,
                base: panel,
            });
            let mut output = Vec::new();
            ps.render(&mut output).unwrap();
            let data = String::from_utf8(output).unwrap();
            let format = if panel == Color::Reset {
                "a=T,f=32"
            } else {
                "a=T,f=24"
            };
            assert_eq!(data.matches(format).count(), count);
            assert_eq!(data.is_empty(), count == 0);
        }
    }

    #[test]
    fn inline_update_skip_clear() {
        let p = Plot {
            area: Rect::new(1, 3, 25, 3),
            scale: 100.,
            panel: MINT.panel,
            color: MINT.accent,
            values: [Some(100.); 60],
        };
        let mut ps = Plots::default();
        let mut buf = Vec::new();
        ps.next.push(Graphic::Chart(Box::new(p.clone())));
        ps.render(&mut buf).unwrap();
        assert!(String::from_utf8_lossy(&buf).contains("a=T,f=24,o=z"));
        buf.clear();
        ps.next.push(Graphic::Chart(Box::new(p)));
        ps.render(&mut buf).unwrap();
        assert!(buf.is_empty());
        ps.render(&mut buf).unwrap();
        assert!(String::from_utf8_lossy(&buf).contains("a=d,d=I"));
    }

    #[test]
    fn raster_keeps_gaps_and_marks_the_latest_sample() {
        let (w, h) = (601, 111);
        let mut p = Plot {
            area: Rect::new(0, 0, 50, 4),
            scale: 100.,
            panel: MINT.panel,
            color: MINT.cpu,
            values: [None; 60],
        };
        let grid = p.raster(w, h);
        p.values[0] = Some(100.);
        p.values[1] = Some(0.);
        p.values[59] = Some(50.);
        let chart = p.raster(w, h);
        let pixel = |image: &[u8], x: usize, y: usize| {
            let start = 3 * (y * w + x);
            Color::Rgb(image[start], image[start + 1], image[start + 2])
        };
        let base = blend(MINT.panel, p.color, 0.03);
        let guide = blend(MINT.panel, p.color, 0.15);
        assert_eq!(pixel(&grid, 300, 0), base);
        assert_eq!(pixel(&grid, 300, 55), guide);
        assert_eq!(pixel(&grid, 495, 9), guide);
        assert_eq!(pixel(&grid, 495, 11), base);
        for (x, y) in [(5, 5), (10, 55), (15, 105), (595, 55)] {
            assert_eq!(pixel(&chart, x, y), p.color);
        }
        assert_eq!(pixel(&chart, 599, 55), blend(base, p.color, 0.3));
        for (x, y) in [(300, 75), (595, 35), (15, 109)] {
            assert_eq!(pixel(&chart, x, y), pixel(&grid, x, y));
        }
    }

    #[test]
    fn blocks_distinguish_zero_gaps_and_peaks() {
        let mut p = Plot {
            area: Rect::new(0, 0, 120, 3),
            scale: 100.,
            panel: MINT.panel,
            color: MINT.cpu,
            values: [None; 60],
        };
        p.values[0] = Some(100.);
        p.values[1] = Some(0.);
        p.values[3] = Some(0.001);
        p.values[59] = Some(50.);
        let mut b = Buffer::empty(p.area);
        p.blocks(&mut b, &MINT);
        assert_eq!(b[(0, 0)].symbol(), "█");
        assert_eq!(b[(0, 0)].fg, p.color);
        assert_eq!(b[(1, 2)].fg, blend(MINT.panel, p.color, 0.20));
        assert_eq!(b[(2, 2)].symbol(), "_");
        assert_eq!(b[(3, 2)].fg, MINT.muted);
        assert_eq!(b[(4, 2)].symbol(), " ");
        assert_eq!(b[(4, 1)].symbol(), "·");
        assert_eq!(b[(4, 1)].fg, MINT.line);
        assert_eq!(b[(5, 1)].symbol(), " ");
        assert_eq!(b[(6, 2)].symbol(), "▁");
        assert_eq!(b[(119, 1)].symbol(), "▄");
        p.area.width = 30;
        p.values[58] = Some(100.);
        let mut narrow = Buffer::empty(p.area);
        p.blocks(&mut narrow, &MINT);
        assert_eq!(narrow[(29, 0)].symbol(), "█");
    }
}
