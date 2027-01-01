use super::Traffic;

fn packet(id: u16, data: &[u8], totals: &mut Traffic) {
    // Microsoft-Windows-Kernel-Network v0: PID, size, destination, source.
    // The header PID can belong to the thread handling an interrupt.
    let local = match id {
        10 | 11 | 42 | 43 if data.len() >= 16 => {
            data[8] == 127 || data[12] == 127 || data[8..12] == data[12..16]
        }
        26 | 27 | 58 | 59 if data.len() >= 40 => {
            data[8..24] == data[24..40]
                || data[8..40]
                    .as_chunks::<16>()
                    .0
                    .iter()
                    .any(|b| std::net::Ipv6Addr::from(*b).to_canonical().is_loopback())
        }
        _ => return,
    };
    let pid = u32::from_le_bytes(data[..4].try_into().unwrap());
    if local || pid == 0 {
        return;
    }
    let len = u32::from_le_bytes(data[4..8].try_into().unwrap());
    let tx = usize::from(id.is_multiple_of(2));
    let n = &mut totals.entry(pid).or_default()[tx];
    *n = n.saturating_add(u64::from(len));
}

#[cfg(windows)]
pub use session::Network;

#[cfg(windows)]
mod session {
    use super::*;
    use std::{
        sync::{
            Arc, Mutex, OnceLock,
            atomic::{AtomicU64, Ordering},
        },
        thread,
    };
    use windows::{
        Win32::{
            Foundation::*,
            System::{Console::*, Diagnostics::Etw::*, Threading::CreateMutexW},
        },
        core::{BOOL, GUID, PCWSTR, PWSTR},
    };

    const PROVIDER: GUID = GUID::from_u128(0x7dd42a49_5329_4832_8dfd_43d979153a88);
    static HANDLES: [AtomicU64; 8] = [const { AtomicU64::new(0) }; 8];

    #[repr(C)]
    #[derive(Default)]
    struct Properties {
        trace: EVENT_TRACE_PROPERTIES,
        name: [u16; 32],
    }

    impl Properties {
        fn new() -> Self {
            let mut p = Self::default();
            p.trace.Wnode.BufferSize = size_of::<Self>() as u32;
            p.trace.Wnode.Flags = WNODE_FLAG_TRACED_GUID;
            p.trace.Wnode.ClientContext = 1;
            p.trace.LoggerNameOffset = std::mem::offset_of!(Self, name) as _;
            p.trace.LogFileMode =
                EVENT_TRACE_REAL_TIME_MODE | EVENT_TRACE_NO_PER_PROCESSOR_BUFFERING;
            p.trace.FlushTimer = 1;
            p
        }
    }

    fn stop(slot: &AtomicU64) {
        let value = slot.swap(0, Ordering::SeqCst);
        if value != 0 {
            let _ = unsafe {
                ControlTraceW(
                    CONTROLTRACE_HANDLE { Value: value },
                    PCWSTR::null(),
                    &mut Properties::new().trace,
                    EVENT_TRACE_CONTROL_STOP,
                )
            };
        }
    }

    unsafe extern "system" fn closing(code: u32) -> BOOL {
        if matches!(
            code,
            CTRL_C_EVENT
                | CTRL_BREAK_EVENT
                | CTRL_CLOSE_EVENT
                | CTRL_LOGOFF_EVENT
                | CTRL_SHUTDOWN_EVENT
        ) {
            for h in &HANDLES {
                stop(h);
            }
        }
        BOOL(0)
    }

    type Data = Mutex<Traffic>;

    unsafe extern "system" fn event(ptr: *mut EVENT_RECORD) {
        // ProcessTrace owns the callback thread and a strong reference to Context.
        let record = unsafe { &*ptr };
        let header = &record.EventHeader;
        if header.ProviderId != PROVIDER
            || header.EventDescriptor.Version != 0
            || record.UserData.is_null()
            || record.UserContext.is_null()
        {
            return;
        }
        let data = unsafe {
            std::slice::from_raw_parts(record.UserData.cast::<u8>(), record.UserDataLength.into())
        };
        let counts = unsafe { &*record.UserContext.cast::<Data>() };
        if let Ok(mut totals) = counts.lock() {
            packet(header.EventDescriptor.Id, data, &mut totals);
        }
    }

    struct Session {
        slot: &'static AtomicU64,
        lease: HANDLE,
        data: Arc<Data>,
        reader: Option<(PROCESSTRACE_HANDLE, thread::JoinHandle<()>)>,
    }

    impl Drop for Session {
        fn drop(&mut self) {
            stop(self.slot);
            if let Some((handle, thread)) = self.reader.take() {
                let _ = unsafe { CloseTrace(handle) };
                let _ = thread.join();
            }
            let _ = unsafe { CloseHandle(self.lease) };
        }
    }

    impl Session {
        fn start() -> Option<Self> {
            static HANDLER: OnceLock<bool> = OnceLock::new();
            if !crate::actions::privileged()
                || !*HANDLER.get_or_init(|| unsafe {
                    SetConsoleCtrlHandler(Some(closing), true).is_ok()
                        || GetLastError() == ERROR_INVALID_HANDLE
                })
            {
                return None;
            }
            // A global lease dies with its process. Only its new holder may
            // reclaim this fixed session name after an abnormal exit.
            let mut claimed = None;
            for (index, slot) in HANDLES.iter().enumerate() {
                let name = format!("mintop-network-{index}");
                let key: Vec<_> = format!("Global\\{name}\0").encode_utf16().collect();
                let name: Vec<_> = name.encode_utf16().chain([0]).collect();
                unsafe {
                    let Ok(lease) = CreateMutexW(None, false, PCWSTR(key.as_ptr())) else {
                        continue;
                    };
                    if GetLastError() != ERROR_ALREADY_EXISTS {
                        // Reap every abandoned slot, even if a lower number is free.
                        let _ = ControlTraceW(
                            CONTROLTRACE_HANDLE::default(),
                            PCWSTR(name.as_ptr()),
                            &mut Properties::new().trace,
                            EVENT_TRACE_CONTROL_STOP,
                        );
                        if claimed.is_none() {
                            claimed = Some((slot, lease, name));
                            continue;
                        }
                    }
                    let _ = CloseHandle(lease);
                }
            }
            let (slot, lease, mut name) = claimed?;
            unsafe {
                let mut session = Self {
                    slot,
                    lease,
                    data: Arc::default(),
                    reader: None,
                };
                let id = PCWSTR(name.as_ptr());
                let mut handle = CONTROLTRACE_HANDLE::default();
                let status = StartTraceW(&mut handle, id, &mut Properties::new().trace);
                if status != ERROR_SUCCESS {
                    return None;
                }
                slot.store(handle.Value, Ordering::SeqCst);
                let data = session.data.clone();
                let mut log = EVENT_TRACE_LOGFILEW {
                    LoggerName: PWSTR(name.as_mut_ptr()),
                    Context: Arc::as_ptr(&data).cast_mut().cast(),
                    ..Default::default()
                };
                log.Anonymous1.ProcessTraceMode =
                    PROCESS_TRACE_MODE_REAL_TIME | PROCESS_TRACE_MODE_EVENT_RECORD;
                log.Anonymous2.EventRecordCallback = Some(event);
                let trace = OpenTraceW(&mut log);
                if trace.Value == u64::MAX {
                    return None;
                }
                let worker = thread::Builder::new().spawn(move || {
                    let _ = ProcessTrace(&[trace], None, None);
                    drop(data);
                });
                let Ok(worker) = worker else {
                    let _ = CloseTrace(trace);
                    return None;
                };
                session.reader = Some((trace, worker));
                if EnableTraceEx2(
                    handle,
                    &PROVIDER,
                    EVENT_CONTROL_CODE_ENABLE_PROVIDER.0,
                    4,
                    0x30,
                    0,
                    1000,
                    None,
                ) != ERROR_SUCCESS
                {
                    return None;
                }
                Some(session)
            }
        }
    }

    #[cfg(test)]
    #[test]
    #[ignore = "requires an elevated Windows runner"]
    fn session_lifetime() {
        use std::{
            env,
            process::{self, Command},
        };
        if !crate::actions::privileged() {
            crate::skipped("ETW lifecycle: needs administrator access");
            return;
        }
        if let Ok(mode) = env::var("MINTOP_TRACE_CHILD") {
            let session = Session::start().expect("start child trace");
            let index = HANDLES
                .iter()
                .position(|s| std::ptr::eq(s, session.slot))
                .unwrap();
            if mode == "exit" {
                // Exit without running Drop, as in a crash.
                process::exit(40 + index as i32);
            }
            let code = if mode == "close" {
                CTRL_CLOSE_EVENT
            } else {
                CTRL_C_EVENT
            };
            unsafe {
                let _ = closing(code);
            }
            assert_eq!(session.slot.load(Ordering::SeqCst), 0);
            return;
        }
        let run = |mode: &str| {
            Command::new(env::current_exe().unwrap())
                .args([
                    "--exact",
                    "--ignored",
                    "network::etw::session::session_lifetime",
                ])
                .env("MINTOP_TRACE_CHILD", mode)
                .status()
                .unwrap()
        };
        let slot = run("exit").code().unwrap() - 40;
        assert!((0..HANDLES.len() as i32).contains(&slot));
        drop(Session::start().expect("reclaim after abrupt exit"));
        let name: Vec<_> = format!("mintop-network-{slot}\0").encode_utf16().collect();
        let status = unsafe {
            ControlTraceW(
                CONTROLTRACE_HANDLE::default(),
                PCWSTR(name.as_ptr()),
                &mut Properties::new().trace,
                EVENT_TRACE_CONTROL_QUERY,
            )
        };
        assert_eq!(status, ERROR_WMI_INSTANCE_NOT_FOUND);
        for mode in ["close", "interrupt"] {
            assert!(run(mode).success());
        }
    }

    pub struct Network(Option<Session>);
    impl Default for Network {
        fn default() -> Self {
            Self(Session::start())
        }
    }
    impl Network {
        pub fn sample(&self) -> Option<Traffic> {
            let session = self.0.as_ref()?;
            if session.reader.as_ref()?.1.is_finished() {
                return None;
            }
            Some(std::mem::take(&mut *session.data.lock().ok()?))
        }
    }
}

#[cfg(test)]
#[test]
fn both_families_protocols_and_directions() {
    let mut data = [0; 48];
    data[0] = 25;
    data[4] = 123;
    let mut own = Traffic::new();
    packet(10, &data, &mut own);
    packet(26, &data, &mut own);
    assert!(own.is_empty());
    data[8] = 10;
    let mut totals = Traffic::new();
    for id in [10, 11, 26, 27, 42, 43, 58, 59, 12, 13] {
        packet(id, &data, &mut totals);
    }
    for i in [8, 12] {
        data[i] = 127;
        packet(43, &data, &mut totals);
    }
    data[8..24].copy_from_slice(&std::net::Ipv6Addr::LOCALHOST.octets());
    packet(26, &data, &mut totals);
    data[24..40].copy_from_slice(&std::net::Ipv4Addr::LOCALHOST.to_ipv6_mapped().octets());
    data[8..24].fill(0);
    packet(59, &data, &mut totals);
    packet(11, &data[..12], &mut totals);
    assert_eq!(totals, Traffic::from([(25, [492, 492])]));
}
