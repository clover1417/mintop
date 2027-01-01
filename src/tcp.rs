use crate::model::Process;
use netlink_packet_core::{
    NLM_F_DUMP, NLM_F_REQUEST, NetlinkHeader, NetlinkMessage, NetlinkPayload,
};
use netlink_packet_sock_diag::{
    SockDiagMessage,
    constants::{AF_INET, AF_INET6, IPPROTO_TCP, IPPROTO_UDP},
    inet::{ExtensionFlags, InetRequest, SocketId, StateFlags, nlas::Nla},
};
use netlink_sys::{Socket, SocketAddr, protocols::NETLINK_SOCK_DIAG};
use std::{collections::HashMap, io, path::Path};

#[derive(Default)]
pub struct Tcp {
    previous: HashMap<[u8; 8], (u64, u64)>,
}

// Linux appends fields to struct tcp_info. JetPack 4's kernel reports
// bytes_acked and bytes_received but predates bytes_sent.
fn tcp_bytes(info: &[u8]) -> Option<(u64, u64)> {
    const BYTES_ACKED: usize = 120;
    const BYTES_RECEIVED: usize = 128;
    const BYTES_SENT: usize = 200;
    let counter = |offset| {
        Some(u64::from_ne_bytes(
            info.get(offset..offset + 8)?.try_into().ok()?,
        ))
    };
    let rx = counter(BYTES_RECEIVED)?;
    let tx = counter(BYTES_SENT).or_else(|| counter(BYTES_ACKED))?;
    Some((rx, tx))
}

fn sockets(
    family: u8,
    protocol: u8,
    counters: bool,
    mut visit: impl FnMut([u8; 8], u32, u64, u64),
) -> io::Result<()> {
    let mut socket = Socket::new(NETLINK_SOCK_DIAG)?;
    socket.bind_auto()?;
    socket.connect(&SocketAddr::new(0, 0))?;
    let mut header = NetlinkHeader::default();
    header.flags = NLM_F_REQUEST | NLM_F_DUMP;
    let mut request = NetlinkMessage::new(
        header,
        SockDiagMessage::InetRequest(InetRequest {
            family,
            protocol,
            extensions: if counters {
                ExtensionFlags::INFO
            } else {
                ExtensionFlags::empty()
            },
            states: if protocol == IPPROTO_TCP {
                StateFlags::all() - StateFlags::LISTEN - StateFlags::TIME_WAIT
            } else {
                StateFlags::all()
            },
            socket_id: if family == AF_INET {
                SocketId::new_v4()
            } else {
                SocketId::new_v6()
            },
        })
        .into(),
    );
    request.finalize();
    let mut bytes = vec![0; request.buffer_len()];
    request.serialize(&mut bytes);
    socket.send(&bytes, 0)?;
    loop {
        let (data, sender) = socket.recv_from_full()?;
        if sender.port_number() != 0 || data.is_empty() {
            return Ok(());
        }
        let mut rest = data.as_slice();
        while !rest.is_empty() {
            let msg = NetlinkMessage::<SockDiagMessage>::deserialize(rest)
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
            let len = msg.header.length as usize;
            if len < 16 || len > rest.len() {
                return Ok(());
            }
            rest = rest.get(len.next_multiple_of(4)..).unwrap_or_default();
            match msg.payload {
                NetlinkPayload::InnerMessage(SockDiagMessage::InetResponse(response)) => {
                    let id = response.header.socket_id;
                    let inode = response.header.inode;
                    if inode == 0 || id.destination_address.to_canonical().is_loopback() {
                        continue;
                    }
                    if !counters {
                        visit(id.cookie, inode, 0, 0);
                        continue;
                    }
                    for attr in response.nlas {
                        if let Nla::TcpInfo(info) = attr
                            && let Some((rx, tx)) = tcp_bytes(&info)
                        {
                            visit(id.cookie, inode, rx, tx);
                        }
                    }
                }
                NetlinkPayload::Noop => continue,
                _ => return Ok(()),
            }
        }
    }
}

pub fn cookies() -> HashMap<String, u64> {
    let mut result = HashMap::new();
    for family in [AF_INET, AF_INET6] {
        for protocol in [IPPROTO_TCP, IPPROTO_UDP] {
            let _ = sockets(family, protocol, false, |cookie, inode, _, _| {
                result.insert(format!("socket:[{inode}]"), u64::from_ne_bytes(cookie));
            });
        }
    }
    result
}

impl Tcp {
    pub fn sample(&mut self, elapsed: f64) -> HashMap<String, (f64, f64)> {
        let mut current = HashMap::new();
        let mut rates = HashMap::new();
        for family in [AF_INET, AF_INET6] {
            let _ = sockets(family, IPPROTO_TCP, true, |cookie, inode, rx, tx| {
                current.insert(cookie, (rx, tx));
                if let Some(&(old_rx, old_tx)) = self.previous.get(&cookie)
                    && rx >= old_rx
                    && tx >= old_tx
                    && elapsed > 0.
                {
                    rates.insert(
                        format!("socket:[{inode}]"),
                        (
                            (rx - old_rx) as f64 / elapsed,
                            (tx - old_tx) as f64 / elapsed,
                        ),
                    );
                }
            });
        }
        self.previous = current;
        rates
    }
}

// A shared file descriptor must contribute only once to a group's traffic.
pub fn attribute(process: &mut Process, path: &Path, rates: &mut HashMap<String, (f64, f64)>) {
    if let Some(name) = path.to_str()
        && name.starts_with("socket:[")
        && let Some((rx, tx)) = rates.remove(name)
    {
        *process.rx.get_or_insert(0.) += rx;
        *process.tx.get_or_insert(0.) += tx;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tcp_info_accepts_both_short_and_extended_kernel_payloads() {
        use netlink_packet_core::{NlaBuffer, Parseable};
        use netlink_packet_sock_diag::constants::INET_DIAG_INFO;

        let mut payload = [0u8; 256];
        payload[120..128].copy_from_slice(&1234u64.to_ne_bytes());
        payload[128..136].copy_from_slice(&4321u64.to_ne_bytes());
        payload[200..208].copy_from_slice(&2468u64.to_ne_bytes());
        assert_eq!(tcp_bytes(&payload[..135]), None);
        for size in [136, 168, 200, 208, 224, 232, 256] {
            let mut wire = Vec::from(((size + 4) as u16).to_ne_bytes());
            wire.extend(INET_DIAG_INFO.to_ne_bytes());
            wire.extend(&payload[..size]);
            let attr = NlaBuffer::new_checked(&wire[..]).unwrap();
            let Nla::TcpInfo(info) = Nla::parse(&attr).unwrap() else {
                panic!("missing TCP_INFO for {size}-byte payload");
            };
            let tx = if size < 208 { 1234 } else { 2468 };
            assert_eq!(tcp_bytes(&info), Some((4321, tx)));
        }
    }

    #[test]
    fn shared_descriptors_count_once() {
        let mut p = Process::default();
        let mut map = HashMap::from([("socket:[7]".to_string(), (2., 3.))]);
        for _ in 0..2 {
            attribute(&mut p, Path::new("socket:[7]"), &mut map);
        }
        assert_eq!((p.rx, p.tx), (Some(2.), Some(3.)));
    }
}
