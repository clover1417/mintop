use super::*;
use crate::{
    gpu::{Client, Gpu},
    model::{Cpu, Drive, Memory, Network, Process},
};
use ratatui::{
    Terminal,
    backend::TestBackend,
    crossterm::event::{
        Event, KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
    },
};
use std::collections::HashMap;

fn fixture() -> Snapshot {
    let discrete = Gpu {
        id: "pci:1".into(),
        name: "NVIDIA GeForce RTX 3050 Ti Laptop GPU".into(),
        load: Some(20.),
        total: Some(4096 << 20),
        used: Some(2048 << 20),
        reserved: Some(306 << 20),
        encoder: Some(72.),
        decoder: Some(13.),
        clients: HashMap::from([(
            42,
            Client {
                memory: Some(64 << 20),
                load: Some(20.),
            },
        )]),
        ..Default::default()
    };
    let shared = Gpu {
        id: "tegra".into(),
        name: "NVIDIA Tegra GPU".into(),
        shared: true,
        load: Some(42.),
        ..Default::default()
    };
    Snapshot {
        gpus: vec![discrete, shared],
        cpu: Some(33.),
        cpus: [(0, 0), (4, 0), (160, 2)]
            .into_iter()
            .map(|(id, package)| Cpu {
                id,
                package: Some(package),
                name: "Test CPU".into(),
                load: Some(86.),
                mhz: Some(2600.),
            })
            .collect(),
        memory: Memory {
            total: 16 << 30,
            used: 10 << 30,
            available: 6 << 30,
            ..Default::default()
        },
        drives: vec![Drive {
            read: Some(128700.),
            write: Some(75600.),
            ..Default::default()
        }],
        iface: "eth0".into(),
        networks: vec![Network {
            name: "eth0".into(),
            rx: Some(10500.),
            tx: Some(85000.),
            ..Default::default()
        }],
        processes: vec![Process {
            pid: 42,
            name: "kitty".into(),
            cpu: Some(12.),
            ram: Some(50 << 20),
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn paint(app: &mut App, w: u16, h: u16, nerd: bool) -> String {
    let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
    let mut ui = Ui {
        nerd,
        ..Default::default()
    };
    term.draw(|frame| ui.draw(frame, app)).unwrap();
    term.backend()
        .buffer()
        .content()
        .chunks(w as usize)
        .map(|r| r.iter().map(|c| c.symbol()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}
fn press(app: &mut App, c: char) {
    app.event(Event::Key(KeyEvent::new(
        KeyCode::Char(c),
        KeyModifiers::NONE,
    )));
}

#[test]
fn layouts_and_transfer_units() {
    let mut app = App::default();
    app.update(fixture());
    press(&mut app, ' ');
    for (w, h) in [
        (58, 15),
        (70, 24),
        (78, 21),
        (80, 24),
        (82, 42),
        (116, 33),
        (160, 45),
    ] {
        for nerd in [true, false] {
            let out = paint(&mut app, w, h, nerd);
            for label in [
                "Tasks", "System", "GPU", "PAUSED", "CPU", "RAM", "VRAM", "2048", "4096 MiB",
                "kitty", "64 MiB", "Quit",
            ] {
                assert!(out.contains(label), "Missing {label} on {w}x{h}: \n{out}");
            }
            assert_eq!(out.matches("/s").count(), 4, "{out}");
            assert!(out.contains("avail"), "{out}");
            assert_eq!(out.contains("\u{f489}"), nerd);
            let lines: Vec<_> = out.lines().collect();
            assert!(
                lines[0].starts_with(if nerd {
                    "  \u{f032a}  mintop"
                } else {
                    "  ❧  mintop"
                }) && lines[0].contains("PAUSED"),
                "{out}"
            );
            assert!(lines[1].trim().is_empty(), "{out}");
            assert!(
                lines[2].starts_with(" ╭─") && lines[2].contains("CPU"),
                "{out}"
            );
            assert_eq!(lines[2].matches('╭').count(), if w >= 116 { 4 } else { 2 });
            assert_eq!(lines[2].contains("\u{e0b6}"), nerd);
            assert!(lines.last().unwrap().contains("Quit"));
        }
    }
}
#[test]
fn pause_and_hotplug_follow_device_id() {
    let mut app = App::default();
    let mut s = fixture();
    app.update(s.clone());
    press(&mut app, '3');
    assert_eq!(app.table.sort, Field::Vram);
    press(&mut app, ']');
    assert_eq!(app.device, "tegra");
    assert!(app.table.rows.is_empty());
    s.gpus.reverse();
    app.update(s.clone());
    assert_eq!(selected(&app.view().s, &app.device), 0);
    press(&mut app, ' ');
    s.gpus.remove(0);
    app.update(s);
    let frozen = paint(&mut app, 80, 24, false);
    assert!(
        frozen.contains("Shared RAM") && !frozen.contains("VRAM"),
        "{frozen}"
    );
    press(&mut app, ' ');
    assert_eq!(app.device, "pci:1");
    assert_eq!(app.table.rows.len(), 1);
    assert!(paint(&mut app, 80, 24, false).contains("2048 / 4096 MiB"));
}
#[test]
fn no_gpu_and_no_counters() {
    let mut app = App::default();
    app.update(Snapshot::default());
    let s = paint(&mut app, 80, 24, false);
    assert!(!s.contains("VRAM") && !s.contains("NVIDIA") && !s.contains("Intel"));
    press(&mut app, '3');
    assert!(paint(&mut app, 58, 15, false).contains("No GPU reported"));
    press(&mut app, ']');
    press(&mut app, '2');
    assert!(paint(&mut app, 80, 24, false).contains("No logical processor"));
}
#[test]
fn mouse_tabs_packages_and_filter_paste() {
    let mut app = App::default();
    app.update(fixture());
    paint(&mut app, 100, 28, false);
    let tab = app
        .hits
        .iter()
        .find(|(_, a)| matches!(a, Action::Page(Page::System)))
        .unwrap()
        .0;
    app.event(Event::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: tab.x,
        row: tab.y,
        modifiers: KeyModifiers::NONE,
    }));
    let system = paint(&mut app, 100, 28, false);
    for key in ["Package 0", "Package 2", "160"] {
        assert!(system.contains(key), "{system}");
    }
    app.event(Event::Key(KeyEvent::new(KeyCode::End, KeyModifiers::NONE)));
    let end = paint(&mut app, 100, 28, false);
    for key in ["3050 Ti", "Tegra", "Download", "Upload"] {
        assert!(end.contains(key), "{end}");
    }
    assert!(end.starts_with("  ❧  mintop"));
    press(&mut app, '1');
    press(&mut app, '/');
    app.event(Event::Paste("42\n".into()));
    assert_eq!(app.table.rows.len(), 1);
    app.event(Event::Key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE)));
    assert!(app.table.filter.is_empty());
    assert!(!app.event(Event::Paste("xyq".into())));
    assert!(app.confirm.is_none());
    press(&mut app, '?');
    let help = paint(&mut app, 80, 24, false);
    assert!(
        help.contains("╭─ Controls") && help.contains("Press any key to return"),
        "{help}"
    );
    assert!(help.replace('▌', " ").contains("███   ███"), "{help}");
}

#[test]
fn early_pause_and_modified_commands_are_ignored() {
    let mut app = App::default();
    press(&mut app, ' ');
    app.update(fixture());
    assert!(!app.view().clock.is_empty());
    for code in [KeyCode::Char('x'), KeyCode::Delete] {
        app.event(Event::Key(KeyEvent::new(code, KeyModifiers::CONTROL)));
        assert!(app.confirm.is_none() && app.message.is_empty());
    }
    press(&mut app, 'x');
    assert!(app.message.contains("Protected"));
}

#[test]
fn long_prompt_shows_whole_pids_and_requires_explicit_confirmation() {
    let mut app = App::default();
    app.update(fixture());
    app.confirm = Some(crate::app::Confirm {
        force: false,
        title: "jobs".into(),
        targets: (0..100)
            .map(|i| Process {
                pid: 1234567 + i,
                ..Default::default()
            })
            .collect(),
    });
    let text = paint(&mut app, 58, 15, false);
    assert!(
        text.contains("more") && text.contains("1234567") && text.contains("y Confirm"),
        "{text}"
    );
    app.event(Event::Paste("y".into()));
    assert!(app.confirm.is_some());
    app.event(Event::Key(KeyEvent::new(
        KeyCode::Char('y'),
        if cfg!(windows) {
            KeyModifiers::NONE
        } else {
            KeyModifiers::CONTROL
        },
    )));
    assert!(app.confirm.is_none() && app.message.is_empty());
    app.confirm = Some(crate::app::Confirm {
        force: false,
        title: "test".into(),
        targets: vec![],
    });
    app.event(Event::Key(KeyEvent::new(
        KeyCode::Char('y'),
        if cfg!(windows) {
            KeyModifiers::CONTROL
        } else {
            KeyModifiers::NONE
        },
    )));
    assert!(app.message.starts_with("Request sent"));
}

#[test]
fn original_hybrid_tasks_and_gpu_layouts() {
    let mut s = fixture();
    s.gpus[1].name = "Intel Iris Xe Graphics".into();
    s.gpus[1].clients.insert(
        53,
        Client {
            load: Some(40.),
            memory: None,
        },
    );
    s.processes.extend((43..100).map(|pid| Process {
        pid,
        name: format!("worker-{pid}"),
        ..Default::default()
    }));
    let mut app = App::default();
    app.update(s);
    for (w, h, caption, rows) in [
        (58, 15, 9, 3),
        (80, 24, 13, 8),
        (115, 33, 17, 13),
        (116, 33, 9, 21),
        (160, 45, 11, 31),
    ] {
        for nerd in [true, false] {
            let text = paint(&mut app, w, h, nerd);
            let lines: Vec<_> = text.lines().collect();
            assert_eq!(app.table.visible, rows, "{text}");
            assert!(
                lines[caption].contains("Applications") && lines[caption].contains("╼◆╾"),
                "{text}"
            );
            assert!(lines[caption + 1].contains("CPU") && lines[caption + 1].contains("VRAM"));
            assert!(lines[caption + 2].starts_with(" ▌") && lines[caption + 2].ends_with('┃'));
            assert!(lines[caption + 1 + rows].ends_with('│'));
            assert!(lines[caption - 2].starts_with(" ╰─"));
            if w == 80 {
                assert!(lines[2].contains("╮ ╭─") && lines[7].contains("RTX 3050 Ti"));
                assert!(lines[7].contains("2048 / 4096 MiB"));
                assert!(lines[14].trim_end().ends_with("Intel"));
                assert_eq!(lines[0].contains("\u{f003b}"), nerd);
                if !nerd {
                    assert_eq!(
                        lines[14].trim_end(),
                        "    Application              PID   CPU ↓        RAM     GPU      VRAM    Intel"
                    );
                    assert_eq!(
                        lines[23].trim(),
                        " /  Find   Tab  PIDs   Enter  Open   v  VRAM   x  End   ?  Help   q  Quit"
                            .trim()
                    );
                }
            }
        }
    }
    press(&mut app, '3');
    let gpu = paint(&mut app, 80, 24, false);
    let lines: Vec<_> = gpu.lines().collect();
    assert!(lines[2].contains("RTX 3050 Ti") && lines[2].contains("VRAM"));
    assert!(lines[7].contains("Intel") && lines[7].contains("NVIDIA"));
    assert!(lines[9].contains("GPU Applications") && lines[10].contains("Intel"));
    assert_eq!(app.table.rows.len(), 2);
    let tall = paint(&mut app, 116, 33, true);
    assert!(tall.lines().nth(14).unwrap().contains("Encode"), "{tall}");
    press(&mut app, ']');
    assert_eq!(app.table.rows.len(), 1);
    assert!(paint(&mut app, 80, 24, false).contains("Shared RAM"));
    press(&mut app, '3');
    assert_eq!(app.table.rows.len(), 2);
}

#[test]
fn system_scroll_never_overwrites_the_header_or_footer() {
    let mut app = App::default();
    app.update(fixture());
    press(&mut app, '2');
    paint(&mut app, 58, 15, false);
    for offset in 0..=app.max_scroll {
        app.scroll = offset;
        let screen = paint(&mut app, 58, 15, true);
        let lines: Vec<_> = screen.lines().collect();
        assert!(
            lines[0].starts_with("  \u{f032a}  mintop") && lines[1].trim().is_empty(),
            "{screen}"
        );
        assert!(
            lines[14].contains("Scroll") && lines[14].contains("Quit"),
            "{screen}"
        );
    }
}

#[test]
fn gpu_tab_before_first_sample_uses_device_sort_and_labels_filters() {
    let mut app = App::default();
    press(&mut app, '3');
    app.update(fixture());
    assert_eq!(app.table.sort, Field::Vram);
    assert!(paint(&mut app, 80, 24, false).contains("GPU Applications"));
    press(&mut app, ']');
    assert_eq!(app.table.sort, Field::GpuLoad);
    assert!(paint(&mut app, 80, 24, false).contains("GPU 2/2 Applications"));
    press(&mut app, '3');
    assert_eq!(app.table.sort, Field::Vram);
    assert!(paint(&mut app, 80, 24, false).contains("GPU Applications"));
}

#[test]
fn unavailable_client_counters_are_distinct_from_zero_clients() {
    let mut snapshot = fixture();
    let shared = &mut snapshot.gpus[1];
    shared.client_status = "No per-process counters reported".into();
    let text = summary(&snapshot);
    assert!(text.contains("No per-process counters reported"));
    assert!(!text.contains("0 clients"));
    let mut app = App::default();
    app.update(snapshot);
    press(&mut app, '3');
    press(&mut app, ']');
    assert!(paint(&mut app, 80, 24, false).contains("GPU client list unavailable"));
}

#[test]
fn compact_icon_and_help_logo_preserve_space_for_keyboard_controls() {
    assert_eq!(width(MARK), 1);
    assert_eq!(width(PLAIN_MARK), 1);
    assert_eq!(table::app_icon("mintop.exe"), (MARK, MINT));
    assert!(LOGO.iter().all(|row| row.is_ascii() && row.len() <= 49));
    let mut app = App::default();
    let initial = paint(&mut app, 58, 15, false);
    assert!(initial.starts_with("  ❧  mintop   Reading sensors"));
    let mut s = fixture();
    s.processes[0].name = "mintop".into();
    app.update(s);
    let tasks = paint(&mut app, 80, 24, true);
    assert!(
        tasks
            .lines()
            .nth(15)
            .unwrap()
            .starts_with(" ▌  \u{f032a}  mintop")
    );
    press(&mut app, '?');
    for (w, h) in [(58, 15), (58, 19), (58, 20), (80, 24), (116, 33)] {
        for nerd in [false, true] {
            let help = paint(&mut app, w, h, nerd);
            for clue in [
                "Controls",
                "1 Tasks",
                "Tab Apps/PIDs",
                "Change GPU",
                "Sort:",
                "p PID",
                "y Confirm",
                "Press any key to return",
            ] {
                assert!(help.contains(clue), "{clue} on {w}x{h}: {help}");
            }
            let art: Vec<_> = help
                .lines()
                .skip_while(|line| !line.contains("Controls"))
                .skip(if h < 20 { 1 } else { 2 })
                .collect();
            let start = art[0].chars().position(|c| c == '█').unwrap();
            for (y, row) in LOGO.iter().enumerate() {
                let cells = art[if h < 20 { y / 2 } else { y }].chars().skip(start);
                for (ch, pixel) in cells.zip(row.bytes()) {
                    let lit = ch == '█' || (h < 20 && ch == if y % 2 == 0 { '▀' } else { '▄' });
                    assert_eq!(lit, pixel == b'#', "{w}x{h}: {help}");
                }
            }
        }
    }
    press(&mut app, '?');
    assert_eq!(paint(&mut app, 80, 24, true), tasks);
}

#[test]
fn kitty_leaf_follows_visible_cells_and_their_backgrounds() {
    let mut app = App::default();
    let mut snapshot = fixture();
    snapshot.processes[0].name = "mintop".into();
    app.update(snapshot);
    let mut ui = Ui {
        nerd: true,
        ..Default::default()
    };
    ui.plots.enabled = true;
    let mut draw = |app: &mut App, w, h| {
        let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
        term.draw(|frame| ui.draw(frame, app)).unwrap();
        let mut leaves = vec![];
        for graphic in &ui.plots.next {
            if let Graphic::Leaf { area, ink, base } = *graphic {
                assert_eq!((area.width, area.height), (2, 1));
                assert_eq!(term.backend().buffer()[(area.x, area.y)].symbol(), MARK);
                leaves.push((area.x, area.y, ink, base));
            }
        }
        leaves
    };
    let header = (2, 0, MINT, BG);
    let row = (4, 15, MINT, FOCUS);
    assert_eq!(draw(&mut app, 80, 24), [header, row]);
    press(&mut app, '?');
    let tall = draw(&mut app, 82, 42);
    assert_eq!(tall[0], header);
    assert_eq!(tall.len(), 2);
    let compact = draw(&mut app, 58, 15);
    assert_eq!(compact.len(), 1);
    assert_eq!((compact[0].2, compact[0].3), (BG, MINT));
    press(&mut app, '?');
    assert!(draw(&mut app, 40, 12).is_empty());
    assert_eq!(draw(&mut app, 80, 24), [header, row]);
}

#[test]
fn search_and_sort_survive_tab_switches_and_system_visits() {
    let mut s = fixture();
    s.processes[0].name = "longworker-name".into();
    s.processes[0].exe = "/tmp/longworker-name-testing-v2".into();
    let mut app = App::default();
    app.update(s);
    press(&mut app, '/');
    app.event(Event::Paste("TESTING".into()));
    let key = |app: &mut App, key| app.event(Event::Key(KeyEvent::new(key, KeyModifiers::NONE)));
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.table.rows.len(), 1);
    key(&mut app, KeyCode::Tab);
    assert_eq!(app.table.rows.len(), 1);
    assert_eq!(app.table.rows[0].title, "longworker-name-testing-v2");
    press(&mut app, 'm');
    press(&mut app, '2');
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.page, Page::Tasks);
    assert_eq!(app.table.filter, "TESTING");
    press(&mut app, '3');
    assert!(app.table.filter.is_empty());
    press(&mut app, '1');
    assert_eq!(app.table.filter, "TESTING");
    assert_eq!(app.table.sort, Field::Ram);
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.inspect.unwrap().pid, 42);
}

#[test]
fn exited_process_cannot_inherit_recycled_pid_gpu_readings() {
    let mut app = App::default();
    let mut s = fixture();
    app.update(s.clone());
    app.event(Event::Key(KeyEvent::new(
        KeyCode::Enter,
        KeyModifiers::NONE,
    )));
    s.processes[0].start += 1;
    s.processes[0].name = "new job".into();
    app.update(s);
    let dialog = paint(&mut app, 80, 24, false);
    assert!(dialog.contains("exited"), "{dialog}");
    assert!(!dialog.contains("GeForce"), "{dialog}");
    assert!(!dialog.contains("End task"), "{dialog}");
}

#[test]
fn altgr_brackets_and_text_never_trigger_modified_actions() {
    let mut app = App::default();
    app.update(fixture());
    let altgr = |app: &mut App, ch| {
        app.event(Event::Key(KeyEvent::new(
            KeyCode::Char(ch),
            KeyModifiers::CONTROL | KeyModifiers::ALT,
        )))
    };
    assert!(!altgr(&mut app, ']'));
    assert_eq!(app.device, "tegra");
    assert!(!altgr(&mut app, 'c'));
    assert!(!altgr(&mut app, 'x'));
    assert!(app.confirm.is_none());
    press(&mut app, '/');
    assert!(!altgr(&mut app, '@'));
    assert_eq!(app.table.filter, "@");
}

#[test]
fn missing_interfaces_and_drives_have_an_explicit_empty_state() {
    let mut app = App::default();
    app.update(Snapshot::default());
    press(&mut app, '2');
    let system = paint(&mut app, 80, 35, false);
    assert!(system.contains("No active network interfaces"));
    assert!(system.contains("No drives reported"));
    assert!(!system.contains("Download"));
}
