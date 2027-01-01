use crate::{
    actions,
    config::Appearance,
    gpu::Gpu as Adapter,
    history::History,
    model::{Process, Snapshot},
    tasks::{Field, Table},
};
use ratatui::{
    crossterm::event::{Event, KeyCode, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind},
    layout::{Position, Rect},
};
use std::time::Instant;

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    #[default]
    Tasks,
    System,
    Gpu,
}
use Page::*;

#[derive(Clone, Copy)]
pub enum Action {
    Page(Page),
    Device(isize),
    Sort(Field),
    Row(usize),
    Key(char),
    Theme(usize),
    Background,
}

#[derive(Default, Clone)]
pub struct View {
    pub s: Snapshot,
    pub history: History,
    pub clock: String,
}

pub struct Confirm {
    pub force: bool,
    pub title: String,
    pub targets: Vec<Process>,
    pub foreign_owner: Option<String>,
}

#[derive(Default)]
pub struct App {
    pub live: View,
    pub frozen: Option<View>,
    pub page: Page,
    pub device: String,
    pub table: Table,
    inactive_table: Option<Table>,
    pub scroll: usize,
    pub max_scroll: usize,
    pub height: usize,
    pub filtering: bool,
    pub help: bool,
    pub appearance: Appearance,
    pub inspect: Option<Process>,
    pub confirm: Option<Confirm>,
    pub message: String,
    pub hits: Vec<(Rect, Action)>,
    pub too_small: bool,
    pub narrow: bool,
}

pub fn selected(s: &Snapshot, id: &str) -> usize {
    s.gpus.iter().position(|g| g.id == id).unwrap_or(0)
}
pub fn devices<'a>(s: &'a Snapshot, page: Page, id: &str) -> &'a [Adapter] {
    if page == Page::Gpu && !id.is_empty() && !s.gpus.is_empty() {
        std::slice::from_ref(&s.gpus[selected(s, id)])
    } else {
        &s.gpus
    }
}

impl App {
    pub fn view(&self) -> &View {
        self.frozen.as_ref().unwrap_or(&self.live)
    }
    pub fn overlay(&self) -> bool {
        self.appearance.open() || self.help || self.inspect.is_some() || self.confirm.is_some()
    }
    pub fn update(&mut self, s: Snapshot) {
        let first_gpu = self.live.s.gpus.is_empty() && !s.gpus.is_empty();
        self.live.history.push(Instant::now(), &s);
        self.live.clock = chrono::Local::now().format("%H:%M:%S").to_string();
        self.live.s = s;
        if self.frozen.is_none() {
            if first_gpu && self.page == Gpu {
                self.default_gpu_sort();
            }
            self.rebuild();
        }
    }
    fn rebuild(&mut self) {
        let s = &self.frozen.as_ref().unwrap_or(&self.live).s;
        if !self.device.is_empty() && !s.gpus.iter().any(|g| g.id == self.device) {
            self.device = s.gpus.first().map(|g| g.id.clone()).unwrap_or_default();
        }
        if self.page == System {
            return;
        }
        let g = devices(s, self.page, &self.device);
        if !self.table.sort.available(g) {
            self.table.sort = if self.page == Gpu && !g.is_empty() {
                Field::GpuLoad
            } else {
                Field::Cpu
            };
            self.table.asc = false;
        }
        self.table.rebuild(s, g, self.page == Gpu);
    }
    fn default_gpu_sort(&mut self) {
        let g = devices(&self.view().s, Gpu, &self.device);
        self.table.sort = if Field::Vram.available(g) {
            Field::Vram
        } else if Field::Graphics.available(g) {
            Field::Graphics
        } else {
            Field::GpuLoad
        };
        self.table.asc = false;
        self.table.reset();
    }
    fn go(&mut self, page: Page) {
        if self.page == page {
            return;
        }
        if self.page == Gpu || page == Gpu {
            let first_visit = self.inactive_table.is_none();
            let mut other = self.inactive_table.take().unwrap_or_default();
            std::mem::swap(&mut self.table, &mut other);
            other.rows.clear();
            self.inactive_table = Some(other);
            if first_visit {
                self.default_gpu_sort();
            }
        }
        self.page = page;
        self.scroll = 0;
    }
    fn step(&mut self, amount: isize) {
        if self.page == System {
            self.scroll = self
                .scroll
                .saturating_add_signed(amount)
                .min(self.max_scroll);
        } else {
            self.table
                .move_to(self.table.cursor.saturating_add_signed(amount));
        }
    }
    fn open(&mut self) {
        if self.page == System {
            return;
        }
        if let Some(r) = self.table.rows.get(self.table.cursor) {
            self.table.selected = Some(r.key);
            if r.members.len() > 1 {
                if !self.table.expanded.insert(r.key.0) {
                    self.table.expanded.remove(&r.key.0);
                }
            } else {
                self.inspect = Some(self.view().s.processes[r.members[0]].clone());
            }
        }
    }
    fn ask(&mut self, force: bool) {
        if self.page == System {
            return;
        }
        let (title, targets) = if let Some(p) = &self.inspect {
            if !self.live.s.processes.iter().any(|task| task.id() == p.id()) {
                self.message = "Process has exited".into();
                return;
            }
            (p.name.clone(), vec![p.clone()])
        } else if let Some(r) = self.table.rows.get(self.table.cursor) {
            (
                r.title.clone(),
                r.members
                    .iter()
                    .map(|&i| self.view().s.processes[i].clone())
                    .collect(),
            )
        } else {
            return;
        };
        if targets.iter().any(|p| !actions::allowed(p)) {
            self.message = "Protected task or unknown owner. Select an individual PID.".into();
            return;
        }
        let foreign_owner = targets[0]
            .owner
            .as_ref()
            .filter(|id| Some(*id) != actions::current_owner().as_ref())
            .map(|id| actions::owner_name(id));
        self.confirm = Some(Confirm {
            foreign_owner,
            force,
            title,
            targets,
        });
    }
    fn send(&mut self, prompt: Confirm) {
        let mut sent = 0;
        let mut detail = String::new();
        for p in &prompt.targets {
            match actions::send(p, prompt.force) {
                Ok(()) => sent += 1,
                Err(reason) => detail = format!("  ·  {reason}"),
            }
        }
        let total = prompt.targets.len();
        self.message = if self.narrow {
            format!("Sent to {sent}/{total}{detail}")
        } else {
            format!("Request sent to {sent}/{total} processes{detail}")
        };
        self.inspect = None;
    }
    fn sort(&mut self, field: Field) {
        let g = devices(&self.view().s, self.page, &self.device);
        if field == Field::Tcp && !field.available(g) {
            self.message = if self.narrow {
                "NET needs admin rights"
            } else {
                "Run mintop as administrator to see NET"
            }
            .into();
            return;
        }
        if self.page == System {
            return;
        }
        if field == Field::Vram && !field.available(g) && Field::Graphics.available(g) {
            self.table.choose(Field::Graphics);
        } else if field.available(g) {
            self.table.choose(field);
        } else {
            self.message = format!("{} unavailable for this view", field.label());
        }
    }
    fn switch_gpu(&mut self, delta: isize) {
        let s = &self.view().s;
        if s.gpus.len() < 2 {
            return;
        }
        let i = (selected(s, &self.device) as isize + delta).rem_euclid(s.gpus.len() as isize);
        self.device = s.gpus[i as usize].id.clone();
        if self.page == Gpu {
            self.default_gpu_sort();
        }
    }
    fn command(&mut self, c: char) -> bool {
        match c {
            'q' => return true,
            '1' => self.go(Tasks),
            '2' => self.go(System),
            '3' if self.page == Gpu && !self.device.is_empty() => {
                self.device.clear();
                self.default_gpu_sort();
            }
            '3' => self.go(Gpu),
            '?' => self.help = true,
            't' => self.appearance.begin(),
            ' ' if !self.live.clock.is_empty() => {
                if self.frozen.take().is_none() {
                    self.frozen = Some(self.live.clone())
                }
            }
            'j' => self.step(1),
            'k' => self.step(-1),
            '[' if self.page != System => self.switch_gpu(-1),
            ']' if self.page != System => self.switch_gpu(1),
            '/' if self.page != System => self.filtering = true,
            'x' | 'X' => self.ask(c == 'X'),
            '\t' if self.page != System => {
                self.table.flat = !self.table.flat;
                self.table.reset();
            }
            '\n' => self.open(),
            _ => {
                if let Some(f) = Field::ALL.into_iter().find(|f| f.key() == c) {
                    self.sort(f);
                }
            }
        }
        false
    }
    fn action(&mut self, a: Action) -> bool {
        match a {
            Action::Theme(i) => self.appearance.preview(i),
            Action::Background => self.appearance.cycle(),
            Action::Page(Gpu) => return self.command('3'),
            Action::Page(p) => self.go(p),
            Action::Key(c) => return self.command(c),
            Action::Sort(f) => self.sort(f),
            Action::Device(delta) => self.switch_gpu(delta),
            Action::Row(i) => {
                if let Some(row) = self.table.rows.get(i) {
                    let open = self.table.selected == Some(row.key) || row.members.len() > 1;
                    self.table.move_to(i);
                    if open {
                        self.open();
                    }
                }
            }
        }
        false
    }
    fn add_query(&mut self, s: &str) {
        self.table.filter.extend(
            s.chars()
                .filter(|c| !c.is_control())
                .take(256usize.saturating_sub(self.table.filter.chars().count())),
        );
        self.table.reset();
    }
    pub fn event(&mut self, event: Event) -> bool {
        use KeyCode::*;
        let mut quit = false;
        match event {
            Event::Key(k) if k.kind != KeyEventKind::Release => {
                let modifiers = k.modifiers.difference(KeyModifiers::SHIFT);
                let altgr = modifiers == (KeyModifiers::CONTROL | KeyModifiers::ALT)
                    && (matches!(k.code, Char('[' | ']'))
                        || self.filtering && matches!(k.code, Char(_)));
                if k.code == Char('c') && modifiers == KeyModifiers::CONTROL {
                    return true;
                }
                if self.too_small {
                    return k.code == Char('q');
                }
                self.message.clear();
                if let Some(prompt) = self.confirm.take() {
                    // Windows console paste can arrive as individual key presses.
                    let confirm = if cfg!(windows) {
                        KeyModifiers::CONTROL
                    } else {
                        KeyModifiers::NONE
                    };
                    if k.code == Char('y')
                        && k.kind == KeyEventKind::Press
                        && k.modifiers == confirm
                    {
                        self.send(prompt);
                    }
                } else if !modifiers.is_empty() && !altgr
                    || k.code == Delete && !k.modifiers.is_empty()
                    || k.kind == KeyEventKind::Repeat && matches!(k.code, Delete | Char('x' | 'X'))
                {
                    return false;
                } else if self.appearance.open() {
                    match k.code {
                        Up | Char('k') => self.appearance.step(-1),
                        Down | Char('j') => self.appearance.step(1),
                        Home => self.appearance.preview(0),
                        End => self.appearance.preview(usize::MAX),
                        Char('b') => self.appearance.cycle(),
                        Esc => self.appearance.cancel(),
                        Enter => {
                            if let Err(e) = self.appearance.keep() {
                                self.message = format!("Cannot save config.toml: {e}");
                            }
                        }
                        _ => {}
                    }
                    return false;
                } else if self.help {
                    self.help = false;
                    if k.code == Char('t') {
                        self.appearance.begin();
                    }
                } else if self.inspect.is_some() {
                    match k.code {
                        Char(c @ ('x' | 'X')) => self.ask(c == 'X'),
                        _ => self.inspect = None,
                    }
                } else if self.filtering {
                    match k.code {
                        Esc => {
                            self.table.filter.clear();
                            self.filtering = false;
                        }
                        Enter => self.filtering = false,
                        Backspace => {
                            self.table.filter.pop();
                        }
                        Char(c) => self.add_query(&c.to_string()),
                        _ => {}
                    }
                    self.table.reset();
                } else {
                    let step = if self.page == System {
                        self.height
                    } else {
                        self.table.visible
                    } as isize;
                    match k.code {
                        Esc if self.page != System && !self.table.filter.is_empty() => {
                            self.table.filter.clear();
                            self.table.reset();
                        }
                        Esc => self.go(Tasks),
                        Tab => {
                            self.command('\t');
                        }
                        Enter => self.open(),
                        Up => self.step(-1),
                        Down => self.step(1),
                        PageUp => self.step(-step),
                        PageDown => self.step(step),
                        Home => self.step(isize::MIN),
                        End => self.step(isize::MAX),
                        Left | Right => self.go([Tasks, System, Gpu]
                            [(self.page as usize + if k.code == Left { 2 } else { 1 }) % 3]),
                        Delete => self.ask(false),
                        Char(c) => quit = self.command(c),
                        _ => {}
                    }
                }
            }
            Event::Paste(text) if self.filtering => self.add_query(&text),
            Event::Mouse(m)
                if (!self.overlay() || self.appearance.open())
                    && !self.filtering
                    && !self.too_small =>
            {
                match m.kind {
                    MouseEventKind::ScrollUp if self.appearance.open() => self.appearance.step(-1),
                    MouseEventKind::ScrollDown if self.appearance.open() => self.appearance.step(1),
                    MouseEventKind::ScrollUp => self.step(-3),
                    MouseEventKind::ScrollDown => self.step(3),
                    MouseEventKind::Down(MouseButton::Left) => {
                        if let Some(&(_, a)) = self
                            .hits
                            .iter()
                            .rev()
                            .find(|(r, _)| r.contains(Position::new(m.column, m.row)))
                        {
                            self.message.clear();
                            quit = self.action(a);
                        }
                    }
                    _ => return false,
                }
            }
            _ => return false,
        }
        self.rebuild();
        quit
    }
}
