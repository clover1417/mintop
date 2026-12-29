use crate::model::Process;
use std::{io, process};

pub fn allowed(p: &Process) -> bool {
    p.pid > 1
        && p.pid != process::id()
        && !p.exe.as_os_str().is_empty()
        && p.start != 0
        && p.owner.is_some()
        && p.owner == current_owner()
}

#[cfg(unix)]
fn current_owner() -> Option<String> {
    // SAFETY: getuid has no arguments and cannot fail.
    Some(unsafe { libc::getuid() }.to_string())
}

#[cfg(windows)]
fn current_owner() -> Option<String> {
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
fn checked_pidfd(pid: u32) -> io::Result<std::os::fd::OwnedFd> {
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
    // SAFETY: the kernel returns a newly owned fd. Keep it open across validation and signaling.
    let raw = unsafe { libc::syscall(libc::SYS_pidfd_open, pid, 0) };
    if raw < 0 {
        let err = io::Error::last_os_error();
        if err.raw_os_error() == Some(libc::ENOSYS) {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "kernel lacks pidfd support",
            ));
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
    Ok(fd)
}

#[cfg(target_os = "linux")]
pub fn send(p: &Process, force: bool) -> io::Result<()> {
    use std::os::fd::AsRawFd;
    let fd = checked_pidfd(p.pid)?;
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

#[cfg(all(unix, not(target_os = "linux")))]
pub fn send(p: &Process, force: bool) -> io::Result<()> {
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
        if result
            .as_ref()
            .is_err_and(|e| e.kind() == io::ErrorKind::Unsupported)
        {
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
        #[cfg(target_os = "linux")]
        if result
            .as_ref()
            .is_err_and(|e| e.kind() == io::ErrorKind::Unsupported)
        {
            return;
        }
        result.unwrap();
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
