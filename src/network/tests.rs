use super::*;
use crate::model::Process;
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream, UdpSocket},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

const SIZE: usize = 913;
const PACKETS: usize = 7;
#[cfg(target_os = "linux")]
const SENT: usize = 32768;
#[cfg(not(target_os = "linux"))]
const SENT: usize = 4096;

fn send_udp(addr: &str) -> UdpSocket {
    let socket = UdpSocket::bind("0.0.0.0:0").unwrap();
    for _ in 0..PACKETS {
        assert_eq!(socket.send_to(&[0; SIZE], addr).unwrap(), SIZE);
    }
    socket
}

/// Only the Linux guest has a peer of its own. Elsewhere a public mirror
/// answers, because traffic to one's own address counts as loopback.
#[cfg(not(target_os = "linux"))]
fn fetch(peer: &str) -> usize {
    use std::net::ToSocketAddrs;
    let addr = peer.to_socket_addrs().unwrap().find(|a| a.is_ipv4());
    let mut stream = TcpStream::connect_timeout(&addr.unwrap(), Duration::from_secs(5)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let host = peer.split(':').next().unwrap();
    let mut request =
        format!("GET /debian/README HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\nX-Pad: ");
    request += &"0".repeat(SENT - request.len() - 4);
    request += "\r\n\r\n";
    stream.write_all(request.as_bytes()).unwrap();
    let mut reply = Vec::new();
    stream.read_to_end(&mut reply).unwrap();
    assert!(reply.starts_with(b"HTTP/1.1 200"));
    reply.len()
}

fn read(net: &mut Network, mut tasks: Vec<Process>) -> Vec<Process> {
    let t = Instant::now();
    #[cfg(target_os = "linux")]
    assert!(
        net.sample(&mut tasks, 1.).1,
        "root network hooks unavailable"
    );
    #[cfg(not(target_os = "linux"))]
    {
        let bytes = net.sample().expect("network provider unavailable");
        for (&pid, &[_, tx]) in &bytes {
            if tx == (SIZE * PACKETS) as u64 {
                assert!(
                    tasks.iter().any(|p| p.pid == pid),
                    "unrelated PID {pid} received demo traffic"
                );
            }
        }
        attribute(&mut tasks, bytes, 1.);
    }
    eprintln!("network reading: {:?}", t.elapsed());
    tasks
}

#[test]
#[ignore = "uses the live OS network provider"]
fn live_traffic() {
    if let Ok(mode) = std::env::var("MINTOP_TEST_SEND") {
        let start = Instant::now();
        let _held;
        if mode == "tcp" || mode == "short_tcp" {
            let peer = std::env::var("MINTOP_TEST_PEER").unwrap();
            #[cfg(target_os = "linux")]
            {
                use std::os::fd::AsRawFd;
                let mut stream =
                    TcpStream::connect_timeout(&peer.parse().unwrap(), Duration::from_secs(3))
                        .unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(5)))
                    .unwrap();
                let file = std::fs::File::open(std::env::current_exe().unwrap()).unwrap();
                assert_eq!(
                    unsafe {
                        libc::sendfile(
                            stream.as_raw_fd(),
                            file.as_raw_fd(),
                            std::ptr::null_mut(),
                            SENT,
                        )
                    },
                    SENT as isize
                );
                stream.read_exact(&mut [0; SENT]).unwrap();
            }
            #[cfg(not(target_os = "linux"))]
            {
                let file = std::env::var_os("MINTOP_TEST_REPLY").unwrap();
                std::fs::write(file, fetch(&peer).to_string()).unwrap();
            }
        } else {
            let local = TcpListener::bind("127.0.0.1:0").unwrap();
            let mut sender = TcpStream::connect(local.local_addr().unwrap()).unwrap();
            let (mut receiver, _) = local.accept().unwrap();
            sender.write_all(&[1; 4096]).unwrap();
            receiver.read_exact(&mut [0; 4096]).unwrap();
            _held = (
                send_udp("127.0.0.1:39187"),
                send_udp("192.0.2.1:39187"),
                sender,
                receiver,
            );
        }
        if !mode.starts_with("short") {
            std::io::stdin().read_exact(&mut [0]).unwrap();
        } else {
            assert!(start.elapsed() < Duration::from_millis(100));
        }
        return;
    }
    #[cfg(target_os = "linux")]
    if !linux::live_hooks("traffic") {
        return;
    }
    #[cfg(windows)]
    if !crate::actions::privileged() {
        crate::skipped("ETW: run as administrator");
        return;
    }
    let mut net = Network::default();
    #[cfg(windows)]
    let mut second = Network::default();
    read(&mut net, Vec::new());
    for mode in ["udp", "short", "tcp", "short_tcp"] {
        if mode.starts_with("short") && !cfg!(target_os = "linux") {
            continue;
        }
        if mode.ends_with("tcp") && std::env::var_os("MINTOP_TEST_PEER").is_none() {
            crate::skipped(format_args!("{mode}: no peer outside this machine"));
            continue;
        }
        let reply = std::env::temp_dir().join(format!("mintop-reply-{}", std::process::id()));
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args(["--ignored", "--exact", "network::tests::live_traffic"])
            .env("MINTOP_TEST_SEND", mode)
            .env("MINTOP_TEST_REPLY", &reply)
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        let pid = child.id();
        if mode.starts_with("short") {
            assert!(child.wait().unwrap().success());
        }
        let target = if mode.ends_with("tcp") {
            SENT as f64
        } else {
            (SIZE * PACKETS) as f64
        };
        let received = || {
            if cfg!(target_os = "linux") {
                return Some(target);
            }
            std::fs::read_to_string(&reply).ok()?.parse().ok()
        };
        let mut total = [0., 0.];
        let mut done = false;
        for _ in 0..if mode == "tcp" { 24 } else { 8 } {
            thread::sleep(Duration::from_millis(300));
            let mut tasks = vec![Process {
                pid: std::process::id(),
                ..Default::default()
            }];
            if !mode.starts_with("short") {
                tasks.push(Process {
                    pid,
                    ..Default::default()
                });
            }
            let tasks = read(&mut net, tasks);
            assert_eq!(tasks[0].tx.unwrap_or(0.), 0.);
            if !mode.ends_with("tcp") {
                assert!(!tasks.iter().any(|p| p.pid != pid && p.tx == Some(target)));
            }
            if let Some(p) = tasks.iter().find(|p| p.pid == pid) {
                total[0] += p.rx.unwrap_or(0.);
                total[1] += p.tx.unwrap_or(0.);
            }
            if total[1] >= target
                && (!mode.ends_with("tcp") || received().is_some_and(|n| total[0] >= n))
            {
                done = true;
                break;
            }
        }
        if !mode.starts_with("short") {
            child.stdin.take().unwrap().write_all(&[1]).unwrap();
        }
        assert!(child.wait().unwrap().success());
        eprintln!("{mode} PID {pid}: {total:?}");
        assert!(done);
        assert_eq!(total[1], target);
        if mode.ends_with("tcp") {
            assert_eq!(Some(total[0]), received());
            let _ = std::fs::remove_file(&reply);
        } else {
            assert_eq!(total[0], 0., "loopback RX");
        }
        #[cfg(windows)]
        {
            thread::sleep(Duration::from_millis(1100));
            let tasks = read(
                &mut second,
                vec![Process {
                    pid,
                    ..Default::default()
                }],
            );
            assert_eq!(tasks[0].tx, Some(target));
        }
    }
}
