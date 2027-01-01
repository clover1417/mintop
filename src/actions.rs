use crate::model::Process;
use std::{io, process};

pub fn allowed(p: &Process) -> bool {
    p.pid > 1
        && p.pid != process::id()
        && !p.exe.as_os_str().is_empty()
        && p.start != 0
        && p.owner.is_some()
        && (privileged() || p.owner == current_owner())
        && safe_target(p.pid)
}

pub fn privileged() -> bool {
    #[cfg(unix)]
    {
        unsafe { libc::geteuid() == 0 }
    }
    #[cfg(windows)]
    {
        static ADMIN: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *ADMIN.get_or_init(|| unsafe { windows::Win32::UI::Shell::IsUserAnAdmin() }.as_bool())
    }
}

#[cfg(unix)]
fn safe_target(_: u32) -> bool {
    true
}

#[cfg(windows)]
fn safe_target(pid: u32) -> bool {
    use windows::Win32::{Foundation::CloseHandle, System::Threading::*};
    if pid <= 4 {
        return false;
    }
    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return false;
        };
        let mut critical = windows::core::BOOL(1);
        let safe = IsProcessCritical(handle, &mut critical).is_ok() && !critical.as_bool();
        let _ = CloseHandle(handle);
        safe
    }
}

pub fn owner_name(id: &str) -> String {
    if let Ok(users) = sysinfo::Users::new_with_refreshed_list()
        && let Some(owner) = users.iter().find(|user| user.id().to_string() == id)
    {
        return owner.name().replace(char::is_control, " ");
    }
    id.to_string()
}

#[cfg(unix)]
pub fn current_owner() -> Option<String> {
    // SAFETY: getuid has no arguments and cannot fail.
    Some(unsafe { libc::getuid() }.to_string())
}

#[cfg(windows)]
pub fn current_owner() -> Option<String> {
    static OWNER: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    OWNER
        .get_or_init(|| identity(process::id()).map(|(_, owner, _)| owner))
        .clone()
}

#[cfg(target_os = "linux")]
use crate::machine::linux_identity as identity;

#[cfg(not(target_os = "linux"))]
fn identity(pid: u32) -> Option<(u64, String, std::path::PathBuf)> {
    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
    let pid = Pid::from_u32(pid);
    let mut sys = System::new().ok()?;
    sys.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[pid]),
        true,
        ProcessRefreshKind::nothing()
            .with_user(UpdateKind::Always)
            .with_exe(UpdateKind::Always),
    );
    let p = sys.process(pid)?;
    Some((
        p.start_time(),
        p.user_id()?.to_string(),
        p.exe()?.to_owned(),
    ))
}

fn recheck(p: &Process) -> io::Result<()> {
    if allowed(p)
        && let Some((start, owner, exe)) = identity(p.pid)
        && start == p.start
        && Some(owner) == p.owner
        && exe == p.exe
    {
        return Ok(());
    }
    Err(io::Error::new(
        io::ErrorKind::PermissionDenied,
        "protected, changed or exited",
    ))
}

#[cfg(target_os = "linux")]
fn checked_pidfd(pid: u32) -> io::Result<Option<std::os::fd::OwnedFd>> {
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
    // SAFETY: the kernel returns a newly owned fd. Keep it open across validation and signaling.
    let raw = unsafe { libc::syscall(libc::SYS_pidfd_open, pid, 0) };
    if raw < 0 {
        let err = io::Error::last_os_error();
        if err.raw_os_error() == Some(libc::ENOSYS) {
            return Ok(None);
        }
        return Err(err);
    }
    let fd = unsafe { OwnedFd::from_raw_fd(raw as i32) };
    // pidfd_open uses the caller's PID namespace. fdinfo reports that
    // same handle in the mounted procfs namespace used by the sampler.
    let info = std::fs::read_to_string(format!("/proc/self/fdinfo/{}", fd.as_raw_fd()))?;
    let visible = info
        .lines()
        .find_map(|line| line.strip_prefix("Pid:")?.trim().parse::<u32>().ok());
    if visible != Some(pid) {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "process exited or PID namespace mismatch",
        ));
    }
    Ok(Some(fd))
}

#[cfg(target_os = "linux")]
pub fn send(p: &Process, force: bool) -> io::Result<()> {
    use std::os::fd::AsRawFd;
    let Some(fd) = checked_pidfd(p.pid)? else {
        if std::fs::read_link("/proc/self")? != std::path::Path::new(&process::id().to_string()) {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "PID namespace mismatch",
            ));
        }
        return signal(p, force);
    };
    recheck(p)?;
    let sig = if force { libc::SIGKILL } else { libc::SIGTERM };
    // SAFETY: a null siginfo selects the kernel's default information.
    if unsafe {
        libc::syscall(
            libc::SYS_pidfd_send_signal,
            fd.as_raw_fd(),
            sig,
            std::ptr::null::<libc::siginfo_t>(),
            0,
        )
    } < 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(target_os = "macos")]
pub use signal as send;

#[cfg(unix)]
pub fn signal(p: &Process, force: bool) -> io::Result<()> {
    let pid = i32::try_from(p.pid).map_err(io::Error::other)?;
    recheck(p)?;
    // SAFETY: a positive PID targets one process. macOS has no pidfd_send_signal.
    if unsafe { libc::kill(pid, if force { libc::SIGKILL } else { libc::SIGTERM }) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(windows)]
pub fn send(p: &Process, force: bool) -> io::Result<()> {
    use windows::{
        Win32::{Foundation::*, System::Threading::*, UI::WindowsAndMessaging::*},
        core::BOOL,
    };
    struct Close {
        pid: u32,
        sent: bool,
    }
    unsafe extern "system" fn post_close(window: HWND, param: LPARAM) -> BOOL {
        // SAFETY: EnumWindows runs synchronously and receives a pointer to our live Close.
        unsafe {
            let close = &mut *(param.0 as *mut Close);
            let mut pid = 0;
            GetWindowThreadProcessId(window, Some(&mut pid));
            if pid == close.pid
                && IsWindowVisible(window).as_bool()
                && PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)).is_ok()
            {
                close.sent = true;
            }
        }
        BOOL(1)
    }
    let mut access = PROCESS_QUERY_LIMITED_INFORMATION;
    if force {
        access |= PROCESS_TERMINATE;
    }
    // SAFETY: hold the process handle until both identity validation and the action finish.
    let handle = unsafe { OpenProcess(access, false, p.pid) }.map_err(io::Error::other)?;
    let result = recheck(p).and_then(|()| {
        if force {
            return unsafe { TerminateProcess(handle, 1) }.map_err(io::Error::other);
        }
        let mut close = Close {
            pid: p.pid,
            sent: false,
        };
        unsafe {
            EnumWindows(
                Some(post_close),
                LPARAM(std::ptr::from_mut(&mut close) as isize),
            )
        }
        .map_err(io::Error::other)?;
        if close.sent {
            Ok(())
        } else {
            Err(io::Error::other("no closable window"))
        }
    });
    let _ = unsafe { CloseHandle(handle) };
    result
}

#[cfg(all(test, target_os = "linux"))]
pub(crate) fn deny_syscall(n: libc::c_long, errno: i32) -> bool {
    let op = |code, jf, k| libc::sock_filter { code, jt: 0, jf, k };
    let mut filter = [
        op(0x20, 0, 0),
        op(0x15, 1, n as u32),
        op(6, 0, libc::SECCOMP_RET_ERRNO | errno as u32),
        op(6, 0, libc::SECCOMP_RET_ALLOW),
    ];
    let prog = libc::sock_fprog {
        len: filter.len() as _,
        filter: filter.as_mut_ptr(),
    };
    // Applies only to this disposable test thread, never the rest of the harness.
    unsafe {
        if libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) != 0
            || libc::prctl(libc::PR_SET_SECCOMP, libc::SECCOMP_MODE_FILTER, &prog) != 0
        {
            crate::skipped(format_args!(
                "syscall filter: {}",
                io::Error::last_os_error()
            ));
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn protect_self_and_system() {
        for pid in [0, 1, process::id()] {
            assert!(!allowed(&Process {
                pid,
                exe: "test".into(),
                start: 1,
                owner: current_owner(),
                ..Default::default()
            }));
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn pidfd_must_identify_the_same_task_in_procfs() {
        let pid = process::id();
        let result = checked_pidfd(pid);
        if matches!(result, Ok(None)) {
            crate::skipped("pidfd check: pidfd_open not implemented");
            return;
        }
        let visible = std::fs::read_link("/proc/self").unwrap();
        if visible == std::path::Path::new(&pid.to_string()) {
            result.unwrap();
        } else {
            assert_eq!(result.unwrap_err().kind(), io::ErrorKind::PermissionDenied);
        }
    }

    #[test]
    fn reject_stale_then_end_own_test_child() {
        #[cfg(unix)]
        let mut child = process::Command::new("/bin/sleep")
            .arg("10")
            .spawn()
            .unwrap();
        #[cfg(windows)]
        let mut child = process::Command::new(std::env::current_exe().unwrap())
            .args(["--ignored", "--exact", "actions::tests::windows_child"])
            .env("MINTOP_TEST_CHILD", "1")
            .stdout(process::Stdio::null())
            .spawn()
            .unwrap();
        let pid = child.id();
        let (start, owner, exe) = identity(pid).unwrap();
        let mut p = Process {
            pid,
            start: start + 1,
            owner: Some(owner),
            exe,
            ..Default::default()
        };
        assert!(send(&p, false).is_err());
        assert!(child.try_wait().unwrap().is_none());
        p.start = start;
        let result = send(&p, cfg!(windows));
        if result.is_err() {
            let _ = child.kill();
        }
        assert!(!child.wait().unwrap().success());
        result.unwrap();
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn only_enosys_allows_signal_by_pid() {
        for errno in [libc::ENOSYS, libc::EPERM] {
            std::thread::spawn(move || {
                if !crate::actions::deny_syscall(libc::SYS_pidfd_open, errno) {
                    return;
                }
                let result = checked_pidfd(process::id());
                if errno == libc::ENOSYS {
                    assert!(result.unwrap().is_none());
                    reject_stale_then_end_own_test_child();
                } else {
                    assert_eq!(result.unwrap_err().raw_os_error(), Some(errno));
                }
            })
            .join()
            .unwrap();
        }
    }

    #[cfg(unix)]
    #[test]
    #[ignore = "requires root to start a child with a different UID"]
    fn root_can_end_another_users_child() {
        use std::os::unix::process::CommandExt;
        if !privileged() {
            crate::skipped("other-owner test: requires root");
            return;
        }
        let uid = if cfg!(target_os = "macos") { 1 } else { 65534 };
        let mut child = process::Command::new("/bin/sleep")
            .arg("15")
            .uid(uid)
            .spawn()
            .unwrap();
        let (start, owner, exe) = identity(child.id()).expect("child identity");
        assert_ne!(Some(&owner), current_owner().as_ref());
        let p = Process {
            pid: child.id(),
            start,
            owner: Some(owner),
            exe,
            ..Default::default()
        };
        let mut app = crate::app::App::default();
        app.update(crate::model::Snapshot {
            processes: vec![p.clone()],
            ..Default::default()
        });
        app.event(ratatui::crossterm::event::Event::Key(
            ratatui::crossterm::event::KeyCode::Char('x').into(),
        ));
        assert_eq!(
            app.confirm.unwrap().foreign_owner,
            p.owner.as_deref().map(owner_name)
        );
        send(&p, false).unwrap();
        assert!(!child.wait().unwrap().success());
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "launched by the process action test"]
    fn windows_child() {
        if std::env::var_os("MINTOP_TEST_CHILD").is_some() {
            std::thread::sleep(std::time::Duration::from_secs(10));
        }
    }
}
