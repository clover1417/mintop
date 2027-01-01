mod counters;
mod dxcore;
mod mtml;

use self::{counters::Adapters, dxcore::DxCore};
use super::{Gpu, mtml::MooreThreads, nvml::Nvidia};
use crate::pdh::Query;
use std::time::{Duration, Instant};

use windows::Wdk::Graphics::Direct3D::{
    D3DKMT_ADAPTERADDRESS, D3DKMT_CLOSEADAPTER, D3DKMT_OPENADAPTERFROMLUID,
    D3DKMT_QUERYADAPTERINFO, D3DKMTCloseAdapter, D3DKMTOpenAdapterFromLuid, D3DKMTQueryAdapterInfo,
    KMTQAITYPE_ADAPTERADDRESS, KMTQUERYADAPTERINFOTYPE,
};
use windows::Win32::Foundation::LUID;
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, IDXGIFactory1,
};
use windows::Win32::System::Performance::PDH_HCOUNTER;

#[derive(Default)]
pub struct Native {
    counters: Option<Counters>,
    dxcore: std::cell::OnceCell<Option<DxCore>>,
    nvidia: Nvidia,
    moore: MooreThreads,
}

impl Native {
    pub fn sample(&mut self) -> Vec<Gpu> {
        let mut moore = Vec::new();
        let mut adapters = enumerate(self.dxcore.get_or_init(DxCore::open).as_ref(), &mut moore);
        if adapters.is_empty() {
            self.counters = None;
        } else {
            if self.counters.is_none() {
                self.counters = Counters::new();
            }
            if let Some(c) = &mut self.counters {
                c.update(&mut adapters);
            } else {
                counters::clients(&mut adapters, None, None);
            }
        }
        mtml::update(&mut self.moore, &mut adapters, &mut moore);
        counters::merge(adapters, self.nvidia.sample(None))
    }
}

struct Counters {
    query: Query,
    engine: Option<PDH_HCOUNTER>,
    adapter: Option<PDH_HCOUNTER>,
    process: Option<PDH_HCOUNTER>,
    shared: Option<PDH_HCOUNTER>,
    retry_at: Option<Instant>,
}

impl Counters {
    const ENGINE: &str = r"\GPU Engine(*)\Utilization Percentage";
    const ADAPTER: &str = r"\GPU Adapter Memory(*)\Dedicated Usage";
    const SHARED: &str = r"\GPU Process Memory(*)\Shared Usage";
    const PROCESS: &str = r"\GPU Process Memory(*)\Dedicated Usage";

    fn new() -> Option<Self> {
        let query = Query::new()?;
        Some(Self {
            engine: query.add(Self::ENGINE),
            adapter: query.add(Self::ADAPTER),
            process: query.add(Self::PROCESS),
            shared: query.add(Self::SHARED),
            retry_at: None,
            query,
        })
    }

    fn update(&mut self, gpus: &mut Adapters) {
        let collected = self.query.collect();
        let read = |handle: Option<PDH_HCOUNTER>| {
            handle
                .filter(|_| collected)
                .and_then(|h| self.query.try_values(h))
        };
        let engine = read(self.engine);
        let adapter = read(self.adapter);
        let process = read(self.process);
        let integrated = gpus.values().any(|g| g.shared);
        let shared = if integrated { read(self.shared) } else { None };
        let missing = (
            engine.is_none(),
            adapter.is_none(),
            process.is_none(),
            integrated && shared.is_none(),
        );
        counters::clients(gpus, engine, process);
        if let Some(values) = shared {
            counters::shared_memory(gpus, values);
        }
        if let Some(values) = adapter {
            counters::memory(gpus, values);
        }

        // Newly opened rate counters need two samples. Give them time to warm
        // up and avoid losing history for working counters on a partial retry.
        if missing == (false, false, false, false) {
            self.retry_at = None;
            return;
        }
        let now = Instant::now();
        let retry = self
            .retry_at
            .get_or_insert_with(|| now + Duration::from_secs(5));
        if now < *retry {
            return;
        }
        self.retry_at = None;
        if !collected {
            if let Some(new) = Self::new() {
                *self = new;
            }
            return;
        }
        for (failed, handle, path) in [
            (missing.0, &mut self.engine, Self::ENGINE),
            (missing.1, &mut self.adapter, Self::ADAPTER),
            (missing.2, &mut self.process, Self::PROCESS),
            (missing.3, &mut self.shared, Self::SHARED),
        ] {
            if failed {
                self.query.replace(handle, path);
            }
        }
    }
}

#[test]
fn missing_pdh_handles_are_not_zero_clients() {
    let mut counters = Counters::new().unwrap();
    counters.engine = None;
    counters.process = None;
    counters.adapter = None;
    let mut gpus = Adapters::from([((0, 1), Gpu::default())]);
    counters.update(&mut gpus);
    assert_eq!(
        gpus[&(0, 1)].client_status,
        "Per-process GPU counters unavailable"
    );
    assert!(counters.retry_at.is_some());
    counters.retry_at = Some(Instant::now());
    counters.update(&mut gpus);
    assert!(counters.retry_at.is_none());
}

fn enumerate(dxcore: Option<&DxCore>, moore: &mut Vec<LUID>) -> Adapters {
    let mut adapters = Adapters::new();
    let Ok(factory) = (unsafe { CreateDXGIFactory1::<IDXGIFactory1>() }) else {
        return adapters;
    };
    for index in 0.. {
        let Ok(adapter) = (unsafe { factory.EnumAdapters1(index) }) else {
            break;
        };
        let Ok(desc) = (unsafe { adapter.GetDesc1() }) else {
            continue;
        };
        if desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
            continue;
        }
        let luid = desc.AdapterLuid;
        let key = (luid.HighPart as u32, luid.LowPart);
        if desc.VendorId == 0x1ed5 {
            moore.push(luid);
        }
        let id = (desc.VendorId == 0x10de)
            .then(|| pci_address(luid))
            .flatten()
            .unwrap_or_else(|| format!("dxgi:{:08x}:{:08x}", key.0, key.1));
        let len = desc
            .Description
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(desc.Description.len());
        let total = desc.DedicatedVideoMemory as u64;
        let shared = dxcore
            .and_then(|api| api.integrated(luid))
            .unwrap_or(total == 0 && desc.SharedSystemMemory > 0);
        adapters.insert(
            key,
            Gpu {
                id,
                name: String::from_utf16_lossy(&desc.Description[..len]),
                shared,
                total: (!shared && total > 0).then_some(total),
                ..Gpu::default()
            },
        );
    }
    adapters
}

unsafe fn query_adapter<T>(luid: LUID, kind: KMTQUERYADAPTERINFOTYPE, data: &mut T) -> Option<()> {
    let mut handle = D3DKMT_OPENADAPTERFROMLUID {
        AdapterLuid: luid,
        hAdapter: 0,
    };
    if unsafe { D3DKMTOpenAdapterFromLuid(&mut handle) }.is_err() {
        return None;
    }
    let mut info = D3DKMT_QUERYADAPTERINFO {
        hAdapter: handle.hAdapter,
        Type: kind,
        pPrivateDriverData: std::ptr::from_mut(data).cast(),
        PrivateDriverDataSize: size_of::<T>() as u32,
    };
    // QueryAdapterInfo writes into the caller's typed buffer before the handle closes.
    let status = unsafe { D3DKMTQueryAdapterInfo(&mut info) };
    unsafe {
        let _ = D3DKMTCloseAdapter(&D3DKMT_CLOSEADAPTER {
            hAdapter: handle.hAdapter,
        });
    }
    status.is_ok().then_some(())
}

fn pci_address(luid: LUID) -> Option<String> {
    let mut address = D3DKMT_ADAPTERADDRESS::default();
    unsafe { query_adapter(luid, KMTQAITYPE_ADAPTERADDRESS, &mut address) }?;
    Some(format!(
        "0000:{:02x}:{:02x}.{}",
        address.BusNumber, address.DeviceNumber, address.FunctionNumber
    ))
}
