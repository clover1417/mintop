mod charts;
mod chrome;
mod leaf;
mod plots;
mod system;
mod table;
#[cfg(test)]
mod tests;

use crate::{
    app::{Action, App, Page, View, devices, selected},
    history::{Metric, fraction},
    model::Snapshot,
    tasks::{Field, Table},
};
use plots::{Graphic, Plot, Plots};
use ratatui::{
    Frame,
    buffer::Buffer,
    layout::Rect,
    style::{Color, Style},
};
use std::{env, io};
use unicode_width::UnicodeWidthStr;

const MARK: &str = "\u{f032a}";
const PLAIN_MARK: &str = "❧";
pub const LOGO: [&str; 5] = [
    "###   ###  ##  ###   ##  ######   #####   ######",
    "#### ####  ##  ####  ##    ##    ##   ##  ##   ##",
    "## ### ##  ##  ## ## ##    ##    ##   ##  ######",
    "##  #  ##  ##  ##  ####    ##    ##   ##  ##",
    "##     ##  ##  ##   ###    ##     #####   ##",
];

const CONTENT_TOP: u16 = 2;
const BG: Color = Color::Rgb(0x10, 0x16, 0x20);
const PANEL: Color = Color::Rgb(0x17, 0x22, 0x32);
const BAND: Color = Color::Rgb(0x24, 0x33, 0x4a);
const ALT: Color = Color::Rgb(0x14, 0x1d, 0x2b);
const FOCUS: Color = Color::Rgb(0x24, 0x45, 0x4a);
const GRID: Color = Color::Rgb(0x3b, 0x53, 0x6d);
const MINT: Color = Color::Rgb(0x78, 0xe2, 0xcf);
const ICE: Color = Color::Rgb(0xae, 0xd7, 0xff);
const LILAC: Color = Color::Rgb(0xcb, 0xba, 0xff);
const GOLD: Color = Color::Rgb(0xff, 0xdf, 0xa1);
const PEACH: Color = Color::Rgb(0xff, 0xb7, 0x98);
const ROSE: Color = Color::Rgb(0xff, 0x98, 0xac);
const TEXT: Color = Color::Rgb(0xea, 0xf2, 0xff);
const SOFT: Color = Color::Rgb(0xa6, 0xbb, 0xd3);
const DIM: Color = Color::Rgb(0x6a, 0x83, 0x9e);

fn blend(a: Color, b: Color, t: f64) -> Color {
    let (Color::Rgb(ar, ag, ab), Color::Rgb(br, bg, bb)) = (a, b) else {
        return b;
    };
    let strength = (t * 100.).round() as i32;
    let mix = |a: u8, b: u8| (a as i32 + (b as i32 - a as i32) * strength / 100) as u8;
    Color::Rgb(mix(ar, br), mix(ag, bg), mix(ab, bb))
}
fn width(s: &str) -> u16 {
    s.width().min(u16::MAX as usize) as u16
}
pub fn clean(s: &str) -> String {
    s.replace(char::is_control, " ")
}
fn fit(s: &str, w: u16) -> String {
    if width(s) <= w {
        return s.into();
    }
    if w == 0 {
        return String::new();
    }
    let mut len = 0;
    for (i, c) in s.char_indices() {
        len += unicode_width::UnicodeWidthChar::width(c).unwrap_or(0);
        if len >= w as usize {
            return format!("{}…", &s[..i]);
        }
    }
    s.into()
}
fn pct(v: Option<f64>) -> String {
    match v {
        Some(x) if x > 0. && x < 0.1 => "<0.1%".into(),
        Some(x) if x.fract() == 0. => format!("{x:.0}%"),
        Some(x) => format!("{x:.1}%"),
        None => "-".into(),
    }
}
fn bytes(v: Option<u64>) -> String {
    let Some(n) = v else { return "-".into() };
    let mut value = n as f64;
    let mut unit = "B";
    for suffix in ["KiB", "MiB", "GiB", "TiB", "PiB", "EiB"] {
        if value < 1024. {
            break;
        }
        value /= 1024.;
        unit = suffix;
    }
    if value >= 100. || unit == "B" {
        format!("{value:.0} {unit}")
    } else {
        format!("{value:.1} {unit}")
    }
}
fn rate(n: Option<f64>) -> String {
    n.map_or_else(
        || "-".into(),
        |n| format!("{}/s", bytes(Some(n as u64)).replace(' ', "")),
    )
}
fn mib(n: u64) -> u64 {
    n.div_ceil(1 << 20)
}
fn reading(v: Option<f64>, unit: &str) -> String {
    v.map_or_else(|| "-".into(), |n| format!("{n:.0}{unit}"))
}

#[derive(Default)]
pub struct Ui {
    host: String,
    nerd: bool,
    plots: Plots,
}

struct Canvas<'a> {
    b: &'a mut Buffer,
    rect: Rect,
    nerd: bool,
    hits: Vec<(Rect, Action)>,
    plots: Vec<Graphic>,
    raster: bool,
    overlay: bool,
}
impl Canvas<'_> {
    fn put(&mut self, x: u16, y: u16, w: u16, s: &str, style: impl Into<Style>) {
        if w == 0 || x >= self.rect.width || y >= self.rect.height {
            return;
        }
        let cleaned;
        let s = if s.chars().any(char::is_control) {
            cleaned = clean(s);
            &cleaned
        } else {
            s
        };
        let w = w.min(self.rect.width - x);
        if width(s) > w {
            self.b.set_stringn(x, y, fit(s, w), w as usize, style);
        } else {
            self.b.set_stringn(x, y, s, w as usize, style);
        }
    }
    fn right(&mut self, end: u16, y: u16, w: u16, s: &str, c: impl Into<Style>) {
        self.put(end.saturating_sub(width(s).min(w)), y, w, s, c);
    }
    fn fill(&mut self, r: Rect, bg: Color) {
        self.b.set_style(r, Style::new().bg(bg));
    }
    fn icon<'a>(&self, nerd: &'a str, plain: &'a str) -> &'a str {
        if self.nerd { nerd } else { plain }
    }
    fn leaf(&mut self, x: u16, y: u16, ink: Color) {
        self.put(x, y, 1, self.icon(MARK, PLAIN_MARK), ink);
        if self.raster {
            self.plots.push(Graphic::Leaf {
                area: Rect::new(x, y, 2, 1),
                ink,
                base: self.b[(x, y)].bg,
            });
        }
    }
    fn graph(&mut self, plot: Plot) {
        if plot.area.is_empty() {
            return;
        }
        if self.raster && !self.overlay {
            self.plots.push(Graphic::Chart(Box::new(plot)));
        } else {
            plot.blocks(self.b);
        }
    }
}

impl Ui {
    pub fn new() -> Self {
        let nerd = env::var("TERM").as_deref() == Ok("xterm-kitty");
        Self {
            nerd,
            host: sysinfo::System::host_name().unwrap_or_default(),
            plots: Plots::detect(),
        }
    }
    pub fn flush(&mut self) -> io::Result<()> {
        self.plots.render(io::stdout().lock())
    }
    pub fn clear(&mut self) -> io::Result<()> {
        self.plots.next.clear();
        self.flush()
    }

    pub fn draw(&mut self, f: &mut Frame, app: &mut App) {
        let rect = f.area();
        let (w, h) = (rect.width, rect.height);
        let mut c = Canvas {
            b: f.buffer_mut(),
            rect,
            nerd: self.nerd,
            hits: Vec::new(),
            plots: Vec::new(),
            raster: self.plots.enabled,
            overlay: app.overlay(),
        };
        c.fill(rect, BG);
        app.compact = w < 58 || h < 15;
        if app.compact {
            app.confirm = None;
            c.put(0, 0, w, "mintop · resize to at least 58 × 15", GOLD);
        } else if app.view().clock.is_empty() {
            let end = c.brand();
            c.put(end + 3, 0, w - end - 3, "Reading sensors…", MINT);
        } else {
            c.header(app, &self.host);
            let top = CONTENT_TOP;
            app.height = usize::from(h - 1 - top);
            let view = app.frozen.as_ref().unwrap_or(&app.live);
            let body = Rect::new(1, top, w - 2, h - 1 - top);
            if app.page == Page::System {
                c.system(body, view, &mut app.scroll, &mut app.max_scroll);
            } else {
                let y = c.overview(body, view, app.page, &app.device);
                c.table(
                    Rect::new(1, y, w - 2, h - 1 - y),
                    view,
                    app.page,
                    &app.device,
                    &mut app.table,
                );
            }
            c.footer(app);
            if c.overlay {
                c.dialog(app);
            }
        }
        if env::var_os("NO_COLOR").is_some() {
            for cell in &mut c.b.content {
                if cell.fg == GRID && cell.symbol() == "▮" {
                    cell.set_char('·');
                }
                if cell.bg == FOCUS || cell.bg == MINT {
                    cell.set_style(Style::new().reversed());
                }
                cell.set_fg(Color::Reset).set_bg(Color::Reset);
            }
        }
        self.plots.next = c.plots;
        app.hits = c.hits;
        if app.filtering && !app.compact {
            f.set_cursor_position(((3 + width(&app.table.filter)).min(w - 1), h - 1));
        }
    }
}

pub fn summary(s: &Snapshot) -> String {
    let mut lines = vec![
        format!(
            "mintop  {} / {}  ·  {} process{}",
            env::consts::OS,
            env::consts::ARCH,
            s.processes.len(),
            if s.processes.len() == 1 { "" } else { "es" }
        ),
        format!(
            "CPU  {} logical  {}   RAM  {} / {}",
            s.cpus.len(),
            pct(s.cpu),
            bytes(Some(s.memory.used)),
            bytes(Some(s.memory.total))
        ),
    ];
    for (label, cpus) in system::packages(s) {
        lines.push(format!("  {label}  {} logical", cpus.len()));
    }
    if s.gpus.is_empty() {
        lines.push("GPU  No adapters reported".into());
    }
    for (i, g) in s.gpus.iter().enumerate() {
        lines.push(format!(
            "GPU {}  {}  ({})  {}  {}  {}  {}  {}",
            i + 1,
            g.name,
            g.id,
            pct(g.load),
            charts::memory_label(g),
            reading(g.clock, " MHz"),
            charts::clients(g),
            g.state
        ));
    }
    for d in &s.drives {
        lines.push(format!(
            "Disk  {}  {}  R {}  W {}",
            d.name,
            d.model,
            rate(d.read),
            rate(d.write)
        ));
    }
    for n in &s.networks {
        lines.push(format!(
            "Net   {}  RX {}  TX {}",
            n.name,
            rate(n.rx),
            rate(n.tx)
        ));
    }
    lines
        .iter()
        .map(|l| clean(l.trim_end()))
        .collect::<Vec<_>>()
        .join("\n")
}
