mod actions;
mod app;
mod btop;
mod config;
mod gpu;
mod history;
#[cfg(target_os = "macos")]
mod iokit;
mod machine;
mod model;
mod monitor;
mod network;
#[cfg(windows)]
mod pdh;
mod presets;
#[cfg(unix)]
mod probe;
mod tasks;
#[cfg(target_os = "linux")]
mod tcp;
mod theme;
mod ui;

use app::App;
use monitor::Monitor;
use ratatui::{
    Terminal,
    backend::CrosstermBackend,
    crossterm::{
        event::{
            DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture,
            Event, MouseEventKind,
        },
        execute,
        terminal::{EnterAlternateScreen, enable_raw_mode},
    },
};
use std::{
    env,
    io::{self, IsTerminal, Write},
    process::ExitCode,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

const INTERVAL: Duration = Duration::from_secs(1);

fn terminal_connected() -> bool {
    io::stdin().is_terminal() && io::stdout().is_terminal()
}

// Ratatui restores the cursor in Drop. Reporting that write's failure to
// stderr would itself panic if both streams belonged to a closed PTY.
struct Output(io::Stdout);

impl Write for Output {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        match self.0.write(buf) {
            Err(_) if !self.0.is_terminal() => Ok(buf.len()),
            result => result,
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        match self.0.flush() {
            Err(_) if !self.0.is_terminal() => Ok(()),
            result => result,
        }
    }
}

enum Input {
    Event(Event),
    #[cfg(unix)]
    Colors(theme::TerminalColors),
}

fn run(terminal: &mut Terminal<CrosstermBackend<Output>>, ui: &mut ui::Ui) -> io::Result<()> {
    let quit = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&quit);
    ctrlc::set_handler(move || flag.store(true, Ordering::Relaxed)).map_err(io::Error::other)?;
    let mut app = App::default();
    let (tx, rx) = mpsc::sync_channel(1);
    let (stop, done) = mpsc::channel::<()>();
    let worker = thread::spawn(move || {
        let mut monitor = Monitor::default();
        loop {
            let start = Instant::now();
            if tx.send(monitor.sample()).is_err() {
                break;
            }
            if !matches!(
                done.recv_timeout(INTERVAL.saturating_sub(start.elapsed())),
                Err(mpsc::RecvTimeoutError::Timeout)
            ) {
                break;
            }
        }
    });
    #[cfg(unix)]
    let mut probe = probe::Probe::ask();
    #[cfg(unix)]
    let colors = &probe.colors;
    #[cfg(not(unix))]
    let colors = &theme::TerminalColors::default();
    app.appearance = config::Appearance::load(colors);
    app.message.clone_from(&app.appearance.warning);
    // Crossterm 0.29 can retry a PTY EOF inside read indefinitely. Keep the
    // control loop independent so it can still handle hangup and termination.
    let (input, events) = mpsc::sync_channel(1);
    thread::spawn(move || {
        #[cfg(unix)]
        probe.finish();
        loop {
            #[cfg(unix)]
            let ev = probe.read();
            #[cfg(not(unix))]
            let ev = ratatui::crossterm::event::read().map(Input::Event);
            let failed = ev.is_err();
            if input.send(ev).is_err() || failed {
                return;
            }
        }
    });
    let result = (|| {
        let mut dirty = true;
        while !quit.load(Ordering::Relaxed) && terminal_connected() {
            match rx.try_recv() {
                Ok(sample) => {
                    app.update(sample);
                    dirty |= app.frozen.is_none();
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    return Err(io::Error::other("sampling thread exited"));
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
            if dirty {
                terminal.draw(|f| ui.draw(f, &mut app))?;
                ui.flush()?;
                dirty = false;
            }
            let ev = match events.recv_timeout(Duration::from_millis(80)) {
                Ok(Ok(Input::Event(ev))) => ev,
                #[cfg(unix)]
                Ok(Ok(Input::Colors(colors))) => {
                    dirty |= app.appearance.update_colors(&colors);
                    continue;
                }
                Ok(Err(e)) => return Err(e),
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return Err(io::Error::other("input thread exited"));
                }
            };
            match ev {
                Event::Mouse(m)
                    if matches!(
                        m.kind,
                        MouseEventKind::Moved | MouseEventKind::Drag(_) | MouseEventKind::Up(_)
                    ) =>
                {
                    continue;
                }
                Event::Resize(..) => ui.clear()?,
                _ => {}
            }
            if app.event(ev) {
                break;
            }
            dirty = true;
        }
        Ok(())
    })();
    drop(events);
    drop(rx);
    drop(stop);
    worker
        .join()
        .map_err(|_| io::Error::other("sampling thread failed"))?;
    result
}

fn interactive() -> io::Result<()> {
    if !terminal_connected() {
        return Err(io::Error::other(
            "interactive mode requires a terminal. Use mintop --once for text output.",
        ));
    }
    let mut ui = ui::Ui::new();
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = ratatui::try_restore();
        hook(info);
    }));
    let result = enable_raw_mode().and_then(|()| {
        execute!(io::stdout(), EnterAlternateScreen, EnableMouseCapture)?;
        let mut terminal = Terminal::new(CrosstermBackend::new(Output(io::stdout())))?;
        if let Err(e) = execute!(io::stdout(), EnableBracketedPaste)
            && e.kind() != io::ErrorKind::Unsupported
        {
            return Err(e);
        }
        run(&mut terminal, &mut ui)
    });
    let _ = ui.clear();
    let _ = execute!(io::stdout(), DisableMouseCapture, DisableBracketedPaste);
    let restored = ratatui::try_restore();
    if terminal_connected() {
        result.and(restored)
    } else {
        Ok(())
    }
}

#[cfg(test)]
fn skipped(reason: impl std::fmt::Display) {
    let _ = writeln!(io::stderr(), "Skipping {reason}");
}

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let result = match args.as_slice() {
        [] => interactive(),
        [arg] if arg == "--once" => {
            let mut monitor = Monitor::default();
            let start = Instant::now();
            monitor.sample();
            thread::sleep(INTERVAL.saturating_sub(start.elapsed()));
            let snapshot = monitor.sample();
            writeln!(io::stdout().lock(), "{}", ui::summary(&snapshot))
        }
        [arg] if arg == "--help" || arg == "-h" => writeln!(
            io::stdout().lock(),
            "{}\n\nmintop [--once]\n  --once     Print one reading after a one-second warm-up\n\n1 Tasks  2 System  3 GPU  [ ] Change GPU  / Find  t Themes (b Transparent background)  ? Help  q Quit",
            ui::LOGO.join("\n")
        ),
        [arg] if arg == "--version" || arg == "-V" => {
            writeln!(io::stdout().lock(), "mintop {}", env!("CARGO_PKG_VERSION"))
        }
        _ => {
            let _ = writeln!(io::stderr(), "Usage: mintop [--once | --help | --version]");
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) if e.kind() == io::ErrorKind::BrokenPipe => ExitCode::SUCCESS,
        Err(e) => {
            let _ = writeln!(io::stderr(), "mintop: {e}");
            ExitCode::FAILURE
        }
    }
}
