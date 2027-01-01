//! Linux uapi/linux/bpf.h. No pinned objects or legacy PROG_ATTACH: the last
//! close of each link removes that hook, including on an uncatchable signal.
use std::{
    fs::File,
    io,
    os::fd::{AsRawFd, FromRawFd, OwnedFd},
};

#[repr(C)]
#[derive(Default, Clone, Copy)]
pub(super) struct Counter {
    pub rx: u64,
    pub tx: u64,
    pub pid: u64,
    pub created: u64,
    pub name: [u8; 16],
}

#[derive(Clone, Copy, Default)]
#[repr(C)]
struct Insn {
    op: u8,
    regs: u8,
    off: i16,
    imm: i32,
}

fn ins(op: u8, dst: u8, src: u8, off: i16, imm: i32) -> Insn {
    let regs = if cfg!(target_endian = "little") {
        src << 4 | dst
    } else {
        dst << 4 | src
    };
    Insn { op, regs, off, imm }
}
fn mov(dst: u8, src: u8) -> Insn {
    ins(0xbf, dst, src, 0, 0)
}
fn set(dst: u8, n: i32) -> Insn {
    ins(0xb7, dst, 0, 0, n)
}
fn add(dst: u8, n: i32) -> Insn {
    ins(0x07, dst, 0, 0, n)
}
fn call(helper: i32) -> Insn {
    ins(0x85, 0, 0, 0, helper)
}
fn byte(dst: u8, offset: i16) -> Insn {
    ins(0x71, dst, 10, offset, 0)
}
fn skip(op: u8, reg: u8, n: i32) -> Insn {
    ins(op, reg, 0, -1, n)
}

// r6: skb, r7: packet length, r8: transport offset, r9: protocol.
// Use load_bytes even for non-linear skbs. A failed load must allow the packet.
fn payload(p: &mut Vec<Insn>) {
    p.extend([
        mov(6, 1),
        ins(0x61, 2, 6, 40, 0), // ifindex
        skip(0x15, 2, 1),       // lo
        ins(0x61, 7, 6, 0, 0),
        set(2, 0),
        mov(3, 10),
        add(3, -32),
        set(4, 20),
        call(26),
        skip(0x55, 0, 0),
        byte(8, -32),
        mov(2, 8),
        ins(0x77, 2, 0, 0, 4),
        ins(0x15, 2, 0, 4, 4),
        skip(0x55, 2, 6),
        set(8, 40),
        byte(9, -26),
        ins(0x15, 2, 0, 3, 6),
        ins(0x57, 8, 0, 0, 15),
        ins(0x67, 8, 0, 0, 2),
        byte(9, -23),
    ]);
    // Hop-by-hop, routing and destination options, before TCP or UDP.
    let mut plain = vec![];
    for _ in 0..4 {
        plain.push(p.len());
        p.extend([
            ins(0x15, 9, 0, 0, 6),
            ins(0x15, 9, 0, 0, 17),
            ins(0x15, 9, 0, 2, 0),
            ins(0x15, 9, 0, 1, 43),
            skip(0x55, 9, 60),
            mov(1, 6),
            mov(2, 8),
            mov(3, 10),
            add(3, -32),
            set(4, 2),
            call(26),
            skip(0x55, 0, 0),
            byte(9, -32),
            byte(2, -31),
            add(2, 1),
            ins(0x67, 2, 0, 0, 3),
            ins(0x0f, 8, 2, 0, 0),
        ]);
    }
    for i in plain {
        p[i].off = (p.len() - i - 1) as i16;
        p[i + 1].off = p[i].off - 1;
    }
    p.extend([
        ins(0x1f, 7, 8, 0, 0), // subtract IP header
        set(2, 8),
        ins(0x15, 9, 0, 12, 17),
        skip(0x55, 9, 6),
        mov(1, 6),
        mov(2, 8),
        add(2, 12),
        mov(3, 10),
        add(3, -32),
        set(4, 1),
        call(26),
        skip(0x55, 0, 0),
        byte(2, -32),
        ins(0x77, 2, 0, 0, 4),
        ins(0x67, 2, 0, 0, 2),
        ins(0x1f, 7, 2, 0, 0), // subtract TCP data offset or UDP header
        skip(0xd5, 7, 0),
        mov(1, 6),
    ]);
}

fn program(map: i32, hook: u32) -> Vec<Insn> {
    let mut p = Vec::new();
    if hook < 2 {
        payload(&mut p);
    }
    let lookup = [
        ins(0x18, 1, 1, 0, map),
        Insn::default(),
        mov(2, 10),
        add(2, -8),
        call(1),
    ];
    p.extend([call(46), skip(0x15, 0, 0), ins(0x7b, 10, 0, -8, 0)]); // socket cookie
    p.extend(lookup);
    let found = p.len();
    p.push(ins(0x55, 0, 0, 0, 0));
    for word in 2..=7 {
        p.push(ins(0x7a, 10, 0, -8 * word, 0));
    }
    p.extend([
        ins(0x18, 1, 1, 0, map),
        Insn::default(),
        mov(2, 10),
        add(2, -8),
        mov(3, 10),
        add(3, -56),
        set(4, 1),
        call(2),
    ]); // BPF_NOEXIST
    p.extend(lookup);
    p.push(skip(0x15, 0, 0));
    p[found].off = (p.len() - found - 1) as i16;
    if hook < 2 {
        p.push(ins(0xdb, 0, 7, (hook * 8) as i16, 0)); // atomic add
    } else {
        // Creation runs in process context. Release also covers short-lived
        // accepted sockets, which do not pass through the create hook.
        p.extend([
            mov(6, 0),
            ins(0x79, 2, 6, 16, 0),
            skip(0x55, 2, 0),
            call(125),
            ins(0x7b, 6, 0, 24, 0),
            mov(1, 6),
            add(1, 32),
            set(2, 16),
            call(16),
            call(14),
            ins(0x77, 0, 0, 0, 32),
            ins(0x7b, 6, 0, 16, 0),
        ]);
    }
    let end = p.len();
    for (i, op) in p.iter_mut().enumerate() {
        if op.off == -1 {
            op.off = (end - i - 1) as i16;
        }
    }
    p.extend([set(0, 1), ins(0x95, 0, 0, 0, 0)]);
    p
}

fn syscall(cmd: i32, attr: &mut [u64]) -> io::Result<i32> {
    // All pointed-to buffers remain live for this synchronous call.
    let result = unsafe { libc::syscall(libc::SYS_bpf, cmd, attr.as_mut_ptr(), size_of_val(attr)) };
    if result < 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(result as i32)
    }
}

fn create(cmd: i32, attr: &mut [u64]) -> io::Result<OwnedFd> {
    let fd = syscall(cmd, attr)?;
    Ok(unsafe { OwnedFd::from_raw_fd(fd) })
}

fn pair(a: u32, b: u32) -> u64 {
    if cfg!(target_endian = "little") {
        a as u64 | (b as u64) << 32
    } else {
        (a as u64) << 32 | b as u64
    }
}

pub(super) struct Links {
    _links: Vec<OwnedFd>,
    map: OwnedFd,
}

pub(super) fn map() -> io::Result<OwnedFd> {
    create(
        0,
        &mut [pair(9, 8), pair(size_of::<Counter>() as u32, 16384), 0],
    )
}

impl Links {
    pub fn open() -> io::Result<Self> {
        let root = File::open("/sys/fs/cgroup")?;
        let map = map()?;
        let mut links = Vec::new();
        for hook in [2, 34, 0, 1] {
            let code = program(map.as_raw_fd(), hook);
            let mut attr = [0; 9];
            attr[0] = pair(if hook < 2 { 8 } else { 9 }, code.len() as u32);
            attr[1] = code.as_ptr() as u64;
            attr[2] = c"GPL".as_ptr() as u64;
            attr[8] = pair(0, hook);
            #[cfg(test)]
            let mut log = vec![0u8; 65536];
            #[cfg(test)]
            {
                attr[3] = pair(1, log.len() as u32);
                attr[4] = log.as_mut_ptr() as u64;
            }
            let prog = create(5, &mut attr);
            #[cfg(test)]
            if prog.is_err() {
                eprintln!(
                    "hook {hook}: {}",
                    String::from_utf8_lossy(&log).trim_matches('\0')
                );
            }
            let prog = prog?;
            links.push(create(
                28,
                &mut [
                    pair(prog.as_raw_fd() as u32, root.as_raw_fd() as u32),
                    pair(hook, 0),
                ],
            )?);
        }
        Ok(Self { _links: links, map })
    }

    pub fn read(&self, mut visit: impl FnMut(u64, Counter)) -> io::Result<()> {
        let mut keys = [0u64; 256];
        let mut values = [Counter::default(); 256];
        let mut cursor = 0u64;
        let mut input = 0;
        loop {
            let mut next = 0u64;
            let mut attr = [
                input,
                (&raw mut next) as u64,
                keys.as_mut_ptr() as u64,
                values.as_mut_ptr() as u64,
                pair(256, self.map.as_raw_fd() as u32),
                0,
                0,
            ];
            let last = match syscall(24, &mut attr) {
                Ok(_) => false,
                Err(e) if e.raw_os_error() == Some(libc::ENOENT) => true,
                Err(e) => return Err(e),
            };
            let n = if cfg!(target_endian = "little") {
                attr[4] as u32
            } else {
                (attr[4] >> 32) as u32
            };
            for i in 0..n as usize {
                visit(keys[i], values[i]);
            }
            if last {
                return Ok(());
            }
            if next == cursor {
                return Err(io::Error::other("stalled BPF batch"));
            }
            cursor = next;
            input = (&raw const cursor) as u64;
        }
    }
}

#[cfg(test)]
pub(super) fn gone(id: u32) -> bool {
    create(30, &mut [pair(id, 0), 0]).is_err_and(|e| e.raw_os_error() == Some(libc::ENOENT))
}
