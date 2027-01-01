//! XNU bsd/net/ntstat.h. Parse the bytes rather than casting a private ABI
//! to host structs. A poll is committed only after its final success marker.
use super::Traffic;
use std::collections::HashMap;

fn bytes<const N: usize>(m: &[u8], at: usize) -> Option<[u8; N]> {
    m.get(at..at + N)?.try_into().ok()
}
fn word(m: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_ne_bytes(bytes(m, at)?))
}
fn wide(m: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_ne_bytes(bytes(m, at)?))
}

fn loopback(m: &[u8], at: usize) -> Option<bool> {
    match bytes(m, at)? {
        [16, 2] => Some(m.get(at + 4) == Some(&127)),
        [28, 30] => Some(
            std::net::Ipv6Addr::from(bytes::<16>(m, at + 8)?)
                .to_canonical()
                .is_loopback(),
        ),
        [0, 0] => Some(false),
        _ => None,
    }
}

#[derive(Default)]
struct Sources {
    // source reference -> (unique process ID, PID, cumulative bytes)
    last: HashMap<u64, (u64, u32, [u64; 2])>,
    ready: bool,
}

impl Sources {
    fn update(&mut self, m: &[u8], totals: &mut Traffic) -> Option<()> {
        let key = wide(m, 16)?;
        let d = m.get(152..)?;
        // Ventura predates the two uid fields near the end of each descriptor.
        let (owner, local, flags) = match (word(m, 144)?, d.len()) {
            (2, 336 | 344) => (116, 124, d.len() - 8),
            (4, 272 | 280) => (128, 56, d.len() - 8),
            _ => return None,
        };
        let pid = word(d, owner)?;
        let unique = wide(d, 0)?;
        let counters = [wide(m, 40)?, wide(m, 56)?];
        let old = self.last.insert(key, (unique, pid, counters));
        if !self.ready
            || pid == 0
            || word(d, flags)? & 2 != 0
            || loopback(d, local)?
            || loopback(d, local + 28)?
        {
            return Some(());
        }
        let prev = match old {
            None => [0, 0],
            Some((id, p, prev)) if (id, p) == (unique, pid) => prev,
            _ => return Some(()),
        };
        let rate = totals.entry(pid).or_default();
        for i in 0..2 {
            rate[i] = rate[i].checked_add(counters[i].checked_sub(prev[i])?)?;
        }
        Some(())
    }

    fn packet(
        &mut self,
        mut data: &[u8],
        context: u64,
        totals: &mut Traffic,
    ) -> Option<Option<bool>> {
        let mut done = None;
        while !data.is_empty() {
            let len = u16::from_ne_bytes(bytes(data, 12)?) as usize;
            if len < 16 {
                return None;
            }
            let (m, tail) = data.split_at_checked(len)?;
            data = tail;
            match word(m, 8)? {
                0 if wide(m, 0)? == context && len == 16 => {
                    done = Some(u16::from_ne_bytes(bytes(m, 14)?) & 2 != 0)
                }
                10006 => self.update(m, totals)?,
                10002 => {
                    self.last.remove(&wide(m, 16)?);
                }
                _ => return None,
            }
        }
        Some(done)
    }
}

#[cfg(target_os = "macos")]
pub use socket::Network;

#[cfg(target_os = "macos")]
mod socket {
    use super::*;
    use std::{
        os::fd::{AsRawFd, FromRawFd, OwnedFd},
        time::{Duration, Instant},
    };

    fn connect() -> Option<OwnedFd> {
        unsafe {
            let fd = libc::socket(libc::PF_SYSTEM, libc::SOCK_DGRAM, libc::SYSPROTO_CONTROL);
            if fd < 0 {
                return None;
            }
            let socket = OwnedFd::from_raw_fd(fd);
            let mut info: libc::ctl_info = std::mem::zeroed();
            for (dest, b) in info
                .ctl_name
                .iter_mut()
                .zip(b"com.apple.network.statistics")
            {
                *dest = *b as _;
            }
            if libc::ioctl(fd, libc::CTLIOCGINFO, &mut info) < 0
                || libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC) < 0
            {
                return None;
            }
            let mut addr: libc::sockaddr_ctl = std::mem::zeroed();
            addr.sc_len = size_of_val(&addr) as _;
            addr.sc_family = libc::AF_SYSTEM as _;
            addr.ss_sysaddr = libc::AF_SYS_CONTROL as _;
            addr.sc_id = info.ctl_id;
            if libc::connect(fd, (&raw const addr).cast(), addr.sc_len.into()) < 0
                || libc::fcntl(fd, libc::F_SETFL, libc::O_NONBLOCK) < 0
            {
                return None;
            }
            Some(socket)
        }
    }

    pub struct Network {
        socket: Option<OwnedFd>,
        sources: Sources,
        buffer: Vec<u8>,
        context: u64,
    }

    impl Default for Network {
        fn default() -> Self {
            Self {
                socket: connect(),
                sources: Sources::default(),
                buffer: vec![0; 65536],
                context: 0,
            }
        }
    }

    impl Network {
        pub fn sample(&mut self) -> Option<Traffic> {
            let socket = self.socket.take()?;
            let fd = socket.as_raw_fd();
            let start = Instant::now();
            let mut totals = Traffic::new();
            if !self.sources.ready {
                for provider in [2u32, 4] {
                    let mut add = [0u8; 56];
                    add[8..12].copy_from_slice(&1002u32.to_ne_bytes());
                    add[16..24].copy_from_slice(&(1u64 << 20).to_ne_bytes()); // suppress SRC_ADDED
                    add[32..36].copy_from_slice(&provider.to_ne_bytes());
                    self.request(fd, &mut add, start, &mut totals)?;
                }
            }
            let mut poll = [0u8; 24];
            poll[8..12].copy_from_slice(&1007u32.to_ne_bytes());
            poll[14..16].copy_from_slice(&3u16.to_ne_bytes());
            poll[16..].fill(255);
            self.request(fd, &mut poll, start, &mut totals)?;
            self.sources.ready = true;
            self.socket = Some(socket);
            Some(totals)
        }

        fn request(
            &mut self,
            fd: i32,
            msg: &mut [u8],
            start: Instant,
            totals: &mut Traffic,
        ) -> Option<()> {
            self.context += 1;
            let len = msg.len();
            msg[..8].copy_from_slice(&self.context.to_ne_bytes());
            msg[12..14].copy_from_slice(&(len as u16).to_ne_bytes());
            let mut send = true;
            while start.elapsed() < Duration::from_millis(30) {
                if send && unsafe { libc::send(fd, msg.as_ptr().cast(), len, 0) } != len as isize {
                    return None;
                }
                let mut p = libc::pollfd {
                    fd,
                    events: libc::POLLIN,
                    revents: 0,
                };
                if unsafe { libc::poll(&mut p, 1, 5) } < 0 {
                    return None;
                }
                send = false;
                if p.revents == 0 {
                    continue;
                }
                let n = unsafe {
                    libc::recv(
                        fd,
                        self.buffer.as_mut_ptr().cast(),
                        self.buffer.len(),
                        libc::MSG_DONTWAIT,
                    )
                };
                if n <= 0 {
                    return None;
                }
                match self
                    .sources
                    .packet(&self.buffer[..n as usize], self.context, totals)?
                {
                    Some(false) => return Some(()),
                    Some(true) => send = true,
                    None => {}
                }
            }
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn aggregate_continuations_and_private_layout_changes() {
        let mut s = Sources {
            ready: true,
            ..Default::default()
        };
        let mut totals = Traffic::new();
        for (provider, len, owner, addr) in [(2u32, 344usize, 116, 124), (4, 280, 128, 56)] {
            let mut msg = vec![0u8; 152 + len];
            msg[8..12].copy_from_slice(&10006u32.to_ne_bytes());
            msg[12..14].copy_from_slice(&((152 + len) as u16).to_ne_bytes());
            msg[16] = provider as u8;
            msg[56..64].copy_from_slice(&4096u64.to_ne_bytes());
            msg[144..148].copy_from_slice(&provider.to_ne_bytes());
            msg[152 + owner..156 + owner].copy_from_slice(&17u32.to_ne_bytes());
            msg[152 + addr..154 + addr].copy_from_slice(&[16, 2]);
            msg.extend([0; 16]);
            msg[164 + len..166 + len].copy_from_slice(&16u16.to_ne_bytes());
            msg[166 + len..168 + len].copy_from_slice(&2u16.to_ne_bytes());
            assert_eq!(s.packet(&msg, 0, &mut totals), Some(Some(true)));
            assert!(s.packet(&msg[..120], 0, &mut totals).is_none());
            msg[156 + addr] = 127;
            msg[56..64].copy_from_slice(&8000u64.to_ne_bytes());
            s.packet(&msg, 0, &mut totals).unwrap();
            msg[12..14].copy_from_slice(&300u16.to_ne_bytes());
            assert!(s.packet(&msg, 0, &mut totals).is_none());
        }
        assert_eq!(totals, Traffic::from([(17, [0, 8192])]));
    }
}
