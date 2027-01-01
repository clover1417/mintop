mod bpf;

use crate::{gpu::linux::drm_fds, model::Process, tcp};
use std::collections::HashMap;

pub struct Network {
    links: Option<bpf::Links>,
    tcp: tcp::Tcp,
    previous: HashMap<u64, (u64, u64)>,
    owners: HashMap<u64, (u32, u64)>,
}

impl Default for Network {
    fn default() -> Self {
        let links = if crate::actions::privileged()
            && std::path::Path::new("/sys/fs/cgroup/cgroup.controllers").exists()
        {
            bpf::Links::open().ok()
        } else {
            None
        };
        Self {
            links,
            tcp: Default::default(),
            previous: HashMap::new(),
            owners: HashMap::new(),
        }
    }
}

impl Network {
    pub fn sample(
        &mut self,
        tasks: &mut Vec<Process>,
        elapsed: f64,
    ) -> (Vec<crate::gpu::linux::DrmFd>, bool) {
        let mut changes = Vec::new();
        let mut current = HashMap::with_capacity(self.previous.len());
        if let Some(links) = &self.links {
            if links
                .read(|key, c| {
                    let (rx, tx) = self.previous.get(&key).copied().unwrap_or_default();
                    current.insert(key, (c.rx, c.tx));
                    if elapsed > 0. && (rx, tx) != (c.rx, c.tx) {
                        changes.push((key, c, c.rx.saturating_sub(rx), c.tx.saturating_sub(tx)));
                    }
                })
                .is_err()
            {
                self.links = None;
            }
            self.previous = current;
        }
        let net = self.links.is_some();
        let mut rates = if net {
            HashMap::new()
        } else {
            self.tcp.sample(elapsed)
        };
        let mut cookies = if net { tcp::cookies() } else { HashMap::new() };
        let mut owners = HashMap::new();
        let pids: Vec<_> = tasks.iter().map(|p| p.pid).collect();
        let by_pid: HashMap<_, _> = pids
            .iter()
            .copied()
            .enumerate()
            .map(|(i, p)| (p, i))
            .collect();
        let fds = drm_fds(&pids, |pid, path| {
            if !rates.is_empty() {
                tcp::attribute(&mut tasks[by_pid[&pid]], path, &mut rates);
            } else if net && let Some(key) = path.to_str().and_then(|s| cookies.remove(s)) {
                owners.insert(key, tasks[by_pid[&pid]].id());
            }
        });
        if net {
            let hz = unsafe { libc::sysconf(libc::_SC_CLK_TCK) } as u64;
            let mut exited = HashMap::new();
            for (key, c, rx, tx) in changes {
                let pid = c.pid as u32;
                let (pid, start) = owners
                    .get(&key)
                    .or_else(|| self.owners.get(&key))
                    .copied()
                    .unwrap_or((pid, 0));
                if pid == 0 {
                    continue;
                }
                let index = if let Some(&i) = by_pid.get(&pid) {
                    let born = tasks[i].start;
                    if (start != 0 && start != born)
                        || (start == 0 && born > c.created / (1_000_000_000 / hz))
                    {
                        continue;
                    }
                    i
                } else {
                    // Keep a short-lived sender visible for this interval only.
                    *exited.entry(pid).or_insert_with(|| {
                        let name = String::from_utf8_lossy(&c.name)
                            .trim_end_matches('\0')
                            .replace(char::is_control, " ");
                        tasks.push(Process {
                            pid,
                            name: format!("{name} (exited)"),
                            state: "exited".into(),
                            ..Default::default()
                        });
                        tasks.len() - 1
                    })
                };
                let p = &mut tasks[index];
                *p.rx.get_or_insert(0.) += rx as f64 / elapsed;
                *p.tx.get_or_insert(0.) += tx as f64 / elapsed;
            }
            self.owners = owners;
        }
        (fds, net)
    }
}

#[cfg(test)]
pub(super) fn live_hooks(test: &str) -> bool {
    // The Debian guest must exercise the hooks, even if a local sandbox cannot.
    if std::env::var_os("MINTOP_TEST_PEER").is_some() {
        return true;
    }
    let reason = if !crate::actions::privileged() {
        "requires root"
    } else if !std::path::Path::new("/sys/fs/cgroup/cgroup.controllers").exists() {
        "cgroup v2 unavailable"
    } else if bpf::map()
        .is_err_and(|e| matches!(e.raw_os_error(), Some(libc::EPERM | libc::ENOSYS)))
    {
        "kernel refused BPF map creation"
    } else {
        return true;
    };
    crate::skipped(format_args!("BPF {test}: {reason}"));
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refused_bpf_keeps_tcp() {
        std::thread::spawn(|| {
            if !crate::actions::deny_syscall(libc::SYS_bpf, libc::EPERM) {
                return;
            }
            assert_eq!(
                bpf::Links::open().err().unwrap().raw_os_error(),
                Some(libc::EPERM)
            );
            let mut net = Network::default();
            assert!(!net.sample(&mut vec![], 1.).1);
        })
        .join()
        .unwrap();
    }

    #[test]
    #[ignore = "requires BPF on a cgroup v2 runner"]
    fn kill_releases_links() {
        use std::{
            io::{BufRead, BufReader},
            process::{Command, Stdio},
            thread,
            time::Duration,
        };
        if !live_hooks("SIGKILL cleanup") {
            return;
        }
        if std::env::var_os("MINTOP_LINK_CHILD").is_some() {
            let _net = Network::default().links.expect("attach");
            println!("links attached");
            thread::sleep(Duration::from_secs(20));
            return;
        }
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args([
                "--ignored",
                "--exact",
                "network::linux::tests::kill_releases_links",
                "--nocapture",
            ])
            .env("MINTOP_LINK_CHILD", "1")
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let pipe = BufReader::new(child.stdout.take().unwrap());
        assert!(
            pipe.lines()
                .any(|line| line.unwrap().contains("links attached"))
        );
        let ids: Vec<u32> = std::fs::read_dir(format!("/proc/{}/fdinfo", child.id()))
            .unwrap()
            .filter_map(|e| {
                let s = std::fs::read_to_string(e.ok()?.path()).ok()?;
                s.lines()
                    .find_map(|l| l.strip_prefix("link_id:")?.trim().parse().ok())
            })
            .collect();
        child.kill().unwrap();
        child.wait().unwrap();
        assert_eq!(ids.len(), 4, "{ids:?}");
        for id in ids {
            for _ in 0..20 {
                if bpf::gone(id) {
                    break;
                }
                thread::sleep(Duration::from_millis(20));
            }
            assert!(bpf::gone(id), "link {id} survived SIGKILL");
        }
    }
}
