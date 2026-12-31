use crate::{Input, theme::TerminalColors};
use ratatui::{
    crossterm::event::{self, Event, KeyCode, KeyEvent, KeyModifiers},
    style::Color,
};
use std::{
    collections::VecDeque,
    env,
    io::{self, Write},
    time::{Duration, Instant},
};

const FIRST_FRAME: Duration = Duration::from_millis(90);
const REPLY_WINDOW: Duration = Duration::from_secs(5);
const FRAGMENT_TIMEOUT: Duration = Duration::from_millis(195);

fn rgb(s: &str) -> Option<Color> {
    let mut parts = s.strip_prefix("rgb:")?.split('/');
    let mut channel = || {
        let part = parts.next()?;
        if !(1..=4).contains(&part.len()) || !part.bytes().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        let max = (1 << (4 * part.len())) - 1;
        Some(((u32::from_str_radix(part, 16).ok()? * 255 + max / 2) / max) as u8)
    };
    let color = Color::Rgb(channel()?, channel()?, channel()?);
    parts.next().is_none().then_some(color)
}

fn reply(colors: &mut TerminalColors, body: &[u8]) {
    let Ok(s) = std::str::from_utf8(body) else {
        return;
    };
    let mut fields = s.split(';');
    match fields.next() {
        Some(kind @ ("10" | "11")) => {
            if let Some(color) = fields.next().and_then(rgb)
                && fields.next().is_none()
            {
                if kind == "10" {
                    colors.fg.get_or_insert(color);
                } else {
                    colors.bg.get_or_insert(color);
                }
            }
        }
        Some("4") => {
            while let (Some(i), Some(s)) = (fields.next(), fields.next()) {
                if let Ok(i) = i.parse::<usize>()
                    && let Some(slot) = colors.palette.get_mut(i)
                    && let Some(c) = rgb(s)
                {
                    slot.get_or_insert(c);
                }
            }
        }
        _ => {}
    }
}

#[derive(Default)]
pub struct Probe {
    pub colors: TerminalColors,
    pending: VecDeque<Event>,
    sequence: Vec<u8>,
    marker: bool,
    until: Option<Instant>,
    changed: bool,
}

impl Probe {
    pub fn ask() -> Self {
        let mut probe = Self::default();
        if !crate::terminal_connected()
            || env::var_os("NO_COLOR").is_some()
            || matches!(env::var("TERM").as_deref(), Ok("dumb" | "linux"))
        {
            return probe;
        }
        let start = Instant::now();
        let mut query = String::from("\x1b]11;?\x1b\\\x1b]10;?\x1b\\");
        for i in 0..16 {
            query.push_str(&format!("\x1b]4;{i};?\x1b\\"));
        }
        query.push_str("\x1b[c");
        let mut output = io::stdout().lock();
        if output
            .write_all(query.as_bytes())
            .and_then(|_| output.flush())
            .is_err()
        {
            return probe;
        }
        probe.until = Some(start + REPLY_WINDOW);
        while !probe.marker && probe.receive(start + FIRST_FRAME) {}
        probe.changed = false;
        probe
    }

    fn receive(&mut self, deadline: Instant) -> bool {
        let mut input = libc::pollfd {
            fd: libc::STDIN_FILENO,
            events: libc::POLLIN,
            revents: 0,
        };
        while Instant::now() < deadline {
            let ms = deadline
                .saturating_duration_since(Instant::now())
                .as_millis() as i32;
            // Avoid stdin's read-ahead across the handoff to Crossterm.
            let ready = unsafe { libc::poll(&mut input, 1, ms) };
            if ready < 0 && io::Error::last_os_error().kind() == io::ErrorKind::Interrupted {
                continue;
            }
            if ready <= 0 || input.revents & libc::POLLIN == 0 {
                break;
            }
            let mut bytes = [0u8; 1024];
            let n = unsafe { libc::read(input.fd, bytes.as_mut_ptr().cast(), bytes.len()) };
            if n <= 0 {
                break;
            }
            self.feed(&bytes[..n as usize]);
            return true;
        }
        false
    }

    // Finish an interrupted reply on the input thread, after the first frame can draw.
    pub fn finish(&mut self) {
        let deadline = Instant::now() + FRAGMENT_TIMEOUT;
        while self.sequence.len() > 1 && !self.changed && self.receive(deadline) {}
    }

    fn feed(&mut self, data: &[u8]) {
        use KeyCode::*;
        for &byte in data {
            let buf = &mut self.sequence;
            if buf.starts_with(b"\x1b[200~") {
                buf.push(byte);
                if buf.ends_with(b"\x1b[201~") {
                    self.pending.push_back(Event::Paste(
                        String::from_utf8_lossy(&buf[6..buf.len() - 6]).into(),
                    ));
                    buf.clear();
                }
                continue;
            }
            if byte == 27 && !buf.starts_with(b"\x1b]") {
                buf.clear();
            }
            buf.push(byte);
            match buf.as_slice() {
                b"\x1b" | b"\x1b[" => continue,
                [27, b']', body @ ..] => {
                    if let Some(body) = body
                        .strip_suffix(b"\x07")
                        .or_else(|| body.strip_suffix(b"\x1b\\"))
                    {
                        if self.until.is_some_and(|end| Instant::now() < end) {
                            let before = self.colors;
                            reply(&mut self.colors, body);
                            self.changed |= before != self.colors;
                        }
                    } else if body.ends_with(b"\x1b]") || body.ends_with(b"\x1b[") {
                        buf.clear();
                        buf.extend_from_slice(&[27, byte]);
                        continue;
                    } else {
                        if body.len() > 512 {
                            buf.truncate(2);
                            buf.extend_from_slice(&[0, byte]);
                        }
                        continue;
                    }
                }
                [27, b'[', b'?', ..] => {
                    if byte != b'c' {
                        buf.truncate(64);
                        continue;
                    }
                    self.marker = true;
                }
                b"\x1b[200~" => continue,
                [27, b'[', ..] if !(64..=126).contains(&byte) => continue,
                bytes => {
                    let key = match bytes {
                        b"\x1b[H" | b"\x1b[1~" => Home.into(),
                        b"\x1b[F" | b"\x1b[4~" => End.into(),
                        b"\x1b[3~" => Delete.into(),
                        b"\x1b[5~" => PageUp.into(),
                        b"\x1b[6~" => PageDown.into(),
                        b"\x1b[A" => Up.into(),
                        b"\x1b[B" => Down.into(),
                        b"\x1b[C" => Right.into(),
                        b"\x1b[D" => Left.into(),
                        b"\r" => Enter.into(),
                        b"\t" => Tab.into(),
                        b"\x7f" => Backspace.into(),
                        [3] => KeyEvent::new(Char('c'), KeyModifiers::CONTROL),
                        [32..=126] => Char(char::from(byte)).into(),
                        _ => {
                            buf.clear();
                            continue;
                        }
                    };
                    self.pending.push_back(Event::Key(key));
                }
            }
            buf.clear();
        }
    }

    // Crossterm consumes DA1 internally but exposes OSC and ST as Alt keys.
    fn filter(&mut self, ev: Event) -> Option<Event> {
        use KeyCode::*;
        let Event::Key(key) = ev else { return Some(ev) };
        match (key.code, key.modifiers) {
            (Char(']'), KeyModifiers::ALT) => self.feed(b"\x1b]"),
            (Char('\\'), KeyModifiers::ALT) | (Char('g'), KeyModifiers::CONTROL)
                if self.sequence.starts_with(b"\x1b]") =>
            {
                self.feed(b"\x07")
            }
            (Char('c'), KeyModifiers::CONTROL) => return Some(ev),
            _ if self.sequence.is_empty() => return Some(ev),
            (Esc, _) => self.feed(b"\x1b"),
            (Char(c), _) if c.is_ascii() => self.feed(&[c as u8]),
            _ => {}
        }
        None
    }

    fn standalone_escape(
        &mut self,
        poll: impl FnOnce(Duration) -> io::Result<bool>,
    ) -> io::Result<bool> {
        let esc = self.sequence == b"\x1b";
        let wait = if esc {
            Duration::from_millis(25)
        } else if let Some(end) = self.until
            && self.sequence[2..]
                .iter()
                .all(|c| c.is_ascii_hexdigit() || b"rg;:/?\x1b".contains(c))
        {
            end.saturating_duration_since(Instant::now())
                .max(FRAGMENT_TIMEOUT)
        } else {
            FRAGMENT_TIMEOUT
        };
        if poll(wait)? {
            return Ok(false);
        }
        // A broken OSC may have ended with a DA1 already eaten by Crossterm.
        self.sequence.clear();
        Ok(esc)
    }

    pub fn read(&mut self) -> io::Result<Input> {
        if self.until.is_none() {
            return event::read().map(Input::Event);
        }
        loop {
            if let Some(ev) = self.pending.pop_front() {
                return Ok(Input::Event(ev));
            }
            if self.changed && !event::poll(Duration::ZERO)? {
                self.changed = false;
                return Ok(Input::Colors(self.colors));
            }
            if !self.sequence.is_empty() && self.standalone_escape(event::poll)? {
                return Ok(Input::Event(Event::Key(KeyCode::Esc.into())));
            }
            let ev = event::read()?;
            if self.sequence.is_empty()
                && ev
                    .as_key_press_event()
                    .is_some_and(|k| k.code == KeyCode::Esc)
            {
                self.feed(b"\x1b");
                continue;
            }
            if self.sequence == b"\x1b"
                && !matches!(
                    ev.as_key_event().map(|k| k.code),
                    Some(KeyCode::Char(']' | '['))
                )
            {
                self.sequence.clear();
                self.pending.push_back(ev);
                return Ok(Input::Event(Event::Key(KeyCode::Esc.into())));
            }
            if let Some(event) = self.filter(ev) {
                if self.changed {
                    self.pending.push_back(event);
                    self.changed = false;
                    return Ok(Input::Colors(self.colors));
                }
                return Ok(Input::Event(event));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::hex;

    fn listening() -> Probe {
        Probe {
            until: Some(Instant::now() + REPLY_WINDOW),
            ..Default::default()
        }
    }

    #[test]
    fn split_replies_keep_first_answer_and_typeahead_across_da1() {
        let input = b"\x1b]11;rgb:1010/2222/ffff\x1b\\\x1b]10;rgb:0/9/f\x07\x1b]4;0;rgb:00/11/22;15;rgb:fff/888/000\x07\x1b[?62;52;c\x1b]11;rgb:0/0/0\x07t";
        for i in 0..=input.len() {
            let mut probe = listening();
            probe.feed(&input[..i]);
            probe.feed(&input[i..]);
            assert!(probe.marker);
            assert_eq!(probe.colors.bg, Some(hex("#1022ff")));
            assert_eq!(probe.colors.fg, Some(hex("#0099ff")));
            assert_eq!(probe.colors.palette[0], Some(hex("#001122")));
            assert_eq!(probe.colors.palette[15], Some(hex("#ff8800")));
            assert_eq!(probe.pending, [Event::Key(KeyCode::Char('t').into())]);
        }
    }

    #[test]
    fn malformed_and_oversized_replies_never_become_commands() {
        let mut p = listening();
        p.feed(b"\x1b]11;rgb:ab/bc/zz\x07\x1b]4;20;rgb:0/1/2\x07\x1b]10;rgb:0/0/0/0\x07\x1b]garbage xqy");
        p.feed(&[b'q'; 4096]);
        p.feed(b"\x1b]11;rgb:0/ab/\x1b[?1;2c");
        assert!(p.marker && p.colors.bg.is_none() && p.colors.fg.is_none());
        assert!(p.pending.is_empty());
        p.feed(b"\x1b[200~xyq\x1b[201~");
        assert_eq!(p.pending, [Event::Paste("xyq".into())]);
    }

    #[test]
    fn interrupted_osc_resynchronizes_on_late_da1_and_keeps_typeahead() {
        let mut p = listening();
        p.feed(b"\x1b]11;rgb:12/");
        p.until = Some(Instant::now());
        p.feed(b"qxy\x1b[?1;");
        p.feed(b"2ct\x1b[6~\r");
        assert!(p.sequence.is_empty() && p.colors.bg.is_none());
        assert_eq!(
            p.pending,
            [KeyCode::Char('t'), KeyCode::PageDown, KeyCode::Enter].map(|k| Event::Key(k.into()))
        );
    }

    #[test]
    fn unterminated_late_reply_does_not_swallow_the_next_command() {
        let mut p = listening();
        p.feed(b"\x1b]11;rgb:qq/xy/12");
        assert!(!p.standalone_escape(|_| Ok(true)).unwrap());
        assert!(!p.sequence.is_empty());
        assert!(!p.standalone_escape(|_| Ok(false)).unwrap());
        let quit = Event::Key(KeyCode::Char('q').into());
        assert_eq!(p.filter(quit.clone()), Some(quit));
        p.feed(b"\x1b");
        assert!(p.standalone_escape(|_| Ok(false)).unwrap());
    }

    #[test]
    fn late_replies_update_colors_and_leave_real_keys_alone() {
        let mut p = listening();
        p.feed(b"\x1b[?1;2c\x1b]11;rgb:10/");
        assert!(
            !p.standalone_escape(|wait| {
                assert!(wait >= Duration::from_millis(1500));
                Ok(true)
            })
            .unwrap()
        );
        let key = |c, mask| Event::Key(KeyEvent::new(KeyCode::Char(c), mask));
        for c in "12/16".chars() {
            assert!(p.filter(key(c, KeyModifiers::NONE)).is_none());
        }
        assert!(p.filter(key('\\', KeyModifiers::ALT)).is_none());
        assert!(p.changed);
        assert_eq!(p.colors.bg, Some(hex("#101216")));
        p.changed = false;
        let k = key('t', KeyModifiers::NONE);
        assert_eq!(p.filter(k.clone()), Some(k));
        assert!(p.filter(key(']', KeyModifiers::ALT)).is_none());
        for c in "4;6;rgb:ab/cd/ef".chars() {
            assert!(p.filter(key(c, KeyModifiers::NONE)).is_none());
        }
        assert!(p.filter(key('g', KeyModifiers::CONTROL)).is_none());
        assert!(p.changed && p.pending.is_empty());
        assert_eq!(p.colors.palette[6], Some(hex("#abcdef")));
    }

    #[test]
    fn late_and_partly_read_responses_are_filtered_after_timeout() {
        let key = |c, mask| Event::Key(KeyEvent::new(KeyCode::Char(c), mask));
        let mut p = listening();
        p.feed(b"\x1b]11;rgb:12/");
        p.until = Some(Instant::now());
        for end in [
            key('g', KeyModifiers::CONTROL),
            key('\\', KeyModifiers::ALT),
        ] {
            for c in "34/56".chars() {
                assert!(p.filter(key(c, KeyModifiers::NONE)).is_none());
            }
            assert!(p.filter(end).is_none());
            assert!(p.colors.bg.is_none());
            let k = key('t', KeyModifiers::NONE);
            assert_eq!(p.filter(k.clone()), Some(k));
            assert!(p.filter(key(']', KeyModifiers::ALT)).is_none());
            for c in "11;rgb:12/".chars() {
                assert!(p.filter(key(c, KeyModifiers::NONE)).is_none());
            }
        }
        assert!(p.pending.is_empty());
    }
}
