use super::{Gpu, pci_id, percent};
use libloading::Library;
use std::cell::OnceCell;
use std::ffi::{CStr, CString, c_char, c_void};
use std::ptr;

#[cfg(test)]
mod tests;

// Signatures and layouts follow Moore Threads' pymtml.py.
type Handle = *mut c_void;
type Init = unsafe extern "system" fn(*mut Handle) -> u32;
type Free = unsafe extern "system" fn(Handle) -> u32;
type Query<T> = unsafe extern "system" fn(Handle, *mut T) -> u32;
type ByPci = unsafe extern "system" fn(Handle, *const c_char, *mut Handle) -> u32;
type ByIndex = unsafe extern "system" fn(Handle, u32, *mut Handle) -> u32;
type Name = unsafe extern "system" fn(Handle, *mut c_char, u32) -> u32;

#[repr(C)]
#[derive(Default)]
struct PciInfo {
    sbdf: [u8; 32],
    segment: u32,
    bus: u32,
    device: u32,
    device_id: u32,
    subsystem_id: u32,
    bus_width: u32,
    max_speed: f32,
    speed: f32,
    max_width: u32,
    width: u32,
    max_gen: u32,
    generation: u32,
    reserved: [i32; 6],
}

#[repr(C)]
#[derive(Default)]
struct CodecUtil {
    utilization: u32,
    period: u32,
    encode: u32,
    decode: u32,
    reserved: [i32; 2],
}

struct Api {
    init: Init,
    shutdown: Free,
    free_device: Free,
    by_pci: Option<ByPci>,
    count: Option<Query<u32>>,
    by_index: Option<ByIndex>,
    pci: Option<Query<PciInfo>>,
    name: Option<Name>,
    power: Option<Query<u32>>,
    gpu: Option<Query<Handle>>,
    free_gpu: Option<Free>,
    load: Option<Query<u32>>,
    temp: Option<Query<u32>>,
    clock: Option<Query<u32>>,
    memory: Option<Query<Handle>>,
    free_memory: Option<Free>,
    total: Option<Query<u64>>,
    used: Option<Query<u64>>,
    memory_clock: Option<Query<u32>>,
    vpu: Option<Query<Handle>>,
    free_vpu: Option<Free>,
    video_clock: Option<Query<u32>>,
    codec: Option<Query<CodecUtil>>,
}

impl Api {
    unsafe fn load(module: &Library) -> Option<Self> {
        macro_rules! symbol {
            ($name:literal) => {
                unsafe {
                    module
                        .get(concat!("mtml", $name, "\0").as_bytes())
                        .ok()
                        .map(|s| *s)
                }
            };
        }
        Some(Self {
            init: symbol!("LibraryInit")?,
            shutdown: symbol!("LibraryShutDown")?,
            free_device: symbol!("LibraryFreeDevice")?,
            by_pci: symbol!("LibraryInitDeviceByPciSbdf"),
            count: symbol!("LibraryCountDevice"),
            by_index: symbol!("LibraryInitDeviceByIndex"),
            pci: symbol!("DeviceGetPciInfo"),
            name: symbol!("DeviceGetName"),
            power: symbol!("DeviceGetPowerUsage"),
            gpu: symbol!("DeviceInitGpu"),
            free_gpu: symbol!("DeviceFreeGpu"),
            load: symbol!("GpuGetUtilization"),
            temp: symbol!("GpuGetTemperature"),
            clock: symbol!("GpuGetClock"),
            memory: symbol!("DeviceInitMemory"),
            free_memory: symbol!("DeviceFreeMemory"),
            total: symbol!("MemoryGetTotal"),
            used: symbol!("MemoryGetUsed"),
            memory_clock: symbol!("MemoryGetClock"),
            vpu: symbol!("DeviceInitVpu"),
            free_vpu: symbol!("DeviceFreeVpu"),
            video_clock: symbol!("VpuGetClock"),
            codec: symbol!("VpuGetUtilization"),
        })
    }
}

struct Resource {
    ptr: Handle,
    free: Free,
}

impl Resource {
    fn open(free: Free, init: impl FnOnce(*mut Handle) -> u32) -> Option<Self> {
        let mut ptr = ptr::null_mut();
        if init(&mut ptr) != 0 || ptr.is_null() {
            return None;
        }
        Some(Self { ptr, free })
    }

    fn child(&self, init: Option<Query<Handle>>, free: Option<Free>) -> Option<Self> {
        let init = init?;
        Self::open(free?, |out| unsafe { init(self.ptr, out) })
    }

    fn query<T: Default>(&self, get: Option<Query<T>>) -> Option<T> {
        let mut value = T::default();
        (unsafe { get?(self.ptr, &mut value) } == 0).then_some(value)
    }

    fn clock(&self, get: Option<Query<u32>>) -> Option<f64> {
        self.query(get).filter(|&n| n <= 100_000).map(f64::from)
    }
}

impl Drop for Resource {
    fn drop(&mut self) {
        unsafe { (self.free)(self.ptr) };
    }
}

#[derive(Default)]
pub(super) struct MooreThreads {
    // Shut down MTML before unloading the module that owns its function pointers.
    cached: OnceCell<Option<(Session, Library)>>,
}

impl MooreThreads {
    #[cfg(windows)]
    pub(super) fn unavailable(&self) -> bool {
        matches!(self.cached.get(), Some(None))
    }

    pub(super) fn session(
        &mut self,
        active: bool,
        open: impl FnOnce() -> Option<Library>,
    ) -> Option<&Session> {
        if !active {
            if matches!(self.cached.get(), Some(Some(_))) {
                self.cached.take();
            }
            return None;
        }
        let (session, _) = self
            .cached
            .get_or_init(|| {
                let module = open()?;
                let api = unsafe { Api::load(&module) }?;
                Some((Session::new(api)?, module))
            })
            .as_ref()?;
        Some(session)
    }
}

pub(super) struct Session {
    library: Resource,
    api: Api,
}

fn text(buffer: &[u8]) -> Option<&str> {
    CStr::from_bytes_until_nul(buffer).ok()?.to_str().ok()
}

impl Session {
    fn new(api: Api) -> Option<Self> {
        let library = Resource::open(api.shutdown, |out| unsafe { (api.init)(out) })?;
        Some(Self { library, api })
    }

    fn device(&self, id: &str, sleeping: bool) -> Option<Resource> {
        let api = &self.api;
        if let Some(open) = api.by_pci {
            let address = CString::new(id).ok()?;
            return Resource::open(api.free_device, |out| unsafe {
                open(self.library.ptr, address.as_ptr(), out)
            });
        }
        // Old libraries may only support enumeration. Never probe a sleeping sibling.
        if sleeping {
            return None;
        }
        let open = api.by_index?;
        let pci = api.pci?;
        let count = self.library.query(api.count).filter(|&n| n <= 256)?;
        (0..count).find_map(|i| {
            let device = Resource::open(api.free_device, |out| unsafe {
                open(self.library.ptr, i, out)
            })?;
            let info = device.query(Some(pci))?;
            (pci_id(text(&info.sbdf)?)? == id).then_some(device)
        })
    }

    pub(super) fn update(&self, card: &mut Gpu, sleeping: bool) {
        let Some(device) = self.device(&card.id, sleeping) else {
            return;
        };
        let api = &self.api;
        let mut name = [0u8; 32];
        if let Some(get) = api.name
            && unsafe { get(device.ptr, name.as_mut_ptr().cast(), name.len() as u32) } == 0
            && let Some(s) = text(&name)
            && !s.trim().is_empty()
            && !s.contains(char::is_control)
        {
            card.name = s.trim().into();
        }

        // pymtml's NVML compatibility getters pass through mW, MHz, °C, bytes and %.
        card.power = device
            .query(api.power)
            .filter(|&n| n <= 10_000_000)
            .map(|n| f64::from(n) / 1000.)
            .or(card.power);
        if let Some(gpu) = device.child(api.gpu, api.free_gpu) {
            card.load = gpu.query(api.load).and_then(percent).or(card.load);
            card.temp = gpu
                .query(api.temp)
                .filter(|&n| n <= 200)
                .map(f64::from)
                .or(card.temp);
            card.clock = gpu.clock(api.clock).or(card.clock);
        }
        if let Some(memory) = device.child(api.memory, api.free_memory) {
            card.memory_clock = memory.clock(api.memory_clock);
            if !card.shared {
                const MAX_BYTES: u64 = 1 << 50;
                card.total = memory
                    .query(api.total)
                    .filter(|&n| n > 0 && n <= MAX_BYTES)
                    .or(card.total);
                let valid = |&n: &u64| n <= card.total.unwrap_or(MAX_BYTES);
                card.used = memory
                    .query(api.used)
                    .filter(valid)
                    .or(card.used.filter(valid));
            }
        }
        if let Some(vpu) = device.child(api.vpu, api.free_vpu) {
            card.video_clock = vpu.clock(api.video_clock);
            if let Some(util) = vpu.query(api.codec) {
                card.encoder = percent(util.encode).or(card.encoder);
                card.decoder = percent(util.decode).or(card.decoder);
            }
        }
    }
}
