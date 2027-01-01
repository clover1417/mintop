use crate::gpu::Gpu;
use std::collections::HashMap;

pub(super) type Adapters = HashMap<(u32, u32), Gpu>;

pub(super) fn clients(
    gpus: &mut Adapters,
    engines: Option<Vec<(String, f64)>>,
    processes: Option<Vec<(String, f64)>>,
) {
    for gpu in gpus.values_mut() {
        gpu.client_status = match (engines.is_some(), !gpu.shared && processes.is_some()) {
            (false, false) => "Per-process GPU counters unavailable",
            (true, false) if gpu.shared => "",
            (true, true) => "",
            _ => "Partial GPU process data",
        }
        .into();
    }
    if let Some(values) = engines {
        activity(gpus, values);
    }
    if let Some(values) = processes {
        memory(gpus, values);
    }
}

struct Instance<'a> {
    pid: Option<u32>,
    luid: (u32, u32),
    node: &'a str,
}

fn parse(name: &str) -> Option<Instance<'_>> {
    let (pid, id) = match name.strip_prefix("pid_") {
        Some(rest) => {
            let (pid, suffix) = rest.split_once('_')?;
            (Some(pid.parse().ok()?), suffix)
        }
        None => (None, name),
    };
    let (high, low) = id.strip_prefix("luid_0x")?.split_once("_0x")?;
    let (low, node) = low.split_once("_phys_")?;
    Some(Instance {
        pid,
        luid: (
            u32::from_str_radix(high, 16).ok()?,
            u32::from_str_radix(low, 16).ok()?,
        ),
        node,
    })
}

fn peak(value: &mut Option<f64>, load: f64) {
    *value = Some(value.unwrap_or(0.).max(load.min(100.)));
}

fn activity(gpus: &mut Adapters, readings: Vec<(String, f64)>) {
    let mut engines = HashMap::new();
    for (name, value) in &readings {
        let Some(Instance {
            pid: Some(pid),
            luid,
            node,
        }) = parse(name)
        else {
            continue;
        };
        let Some(gpu) = gpus.get_mut(&luid) else {
            continue;
        };
        if !node.contains("_eng_") || *value < 0. {
            continue;
        }
        peak(&mut gpu.clients.entry(pid).or_default().load, *value);
        // Distinct physical nodes can both have engine 0. Add PIDs on one
        // engine, then select the busiest engine, as Windows Task Manager does.
        *engines.entry((luid, node)).or_insert(0.) += value;
    }
    for ((luid, node), value) in engines {
        if let Some(gpu) = gpus.get_mut(&luid) {
            peak(&mut gpu.load, value);
            if node.ends_with("_engtype_VideoEncode") {
                peak(&mut gpu.encoder, value);
            } else if node.ends_with("_engtype_VideoDecode") {
                peak(&mut gpu.decoder, value);
            }
        }
    }
}

pub(super) fn shared_memory(gpus: &mut Adapters, readings: Vec<(String, f64)>) {
    for (name, value) in readings {
        if let Some(Instance {
            pid: Some(pid),
            luid,
            ..
        }) = parse(&name)
            && let Some(gpu) = gpus.get_mut(&luid)
            && gpu.shared
            && value >= 0.
        {
            gpu.shared_counters = true;
            *gpu.shared_bytes.entry(pid).or_default() += value as u64;
            if value > 0. || gpu.clients.contains_key(&pid) {
                gpu.client_status.clear();
                gpu.clients.entry(pid).or_default();
            }
        }
    }
}

pub(super) fn memory(gpus: &mut Adapters, readings: Vec<(String, f64)>) {
    for (name, value) in readings {
        let Some(instance) = parse(&name) else {
            continue;
        };
        let Some(gpu) = gpus.get_mut(&instance.luid) else {
            continue;
        };
        if gpu.shared || value < 0. {
            continue;
        }
        let bytes = value as u64;
        let target = match instance.pid {
            Some(pid) => {
                if bytes == 0 && !gpu.clients.contains_key(&pid) {
                    continue;
                }
                &mut gpu.clients.entry(pid).or_default().memory
            }
            None => &mut gpu.used,
        };
        *target = Some(target.unwrap_or(0).saturating_add(bytes));
    }
}

pub(super) fn merge(adapters: Adapters, nvidia: Vec<Gpu>) -> Vec<Gpu> {
    let mut devices: Vec<_> = adapters.into_values().collect();
    for mut gpu in nvidia {
        // Match by PCI address. Two cards with the same product name must stay distinct.
        if let Some(i) = devices.iter().position(|d| d.id == gpu.id) {
            let dxgi = devices.swap_remove(i);
            gpu.load = gpu.load.or(dxgi.load);
            gpu.encoder = gpu.encoder.or(dxgi.encoder);
            gpu.decoder = gpu.decoder.or(dxgi.decoder);
            if dxgi.client_status.is_empty() {
                gpu.client_status.clear();
            }
            gpu.shared |= dxgi.shared;
            gpu.shared_counters = dxgi.shared_counters;
            gpu.shared_bytes = dxgi.shared_bytes;
            if gpu.shared {
                gpu.total = None;
                gpu.used = None;
                gpu.reserved = None;
                for client in gpu.clients.values_mut() {
                    client.memory = None;
                }
            } else if gpu.total.is_none() {
                gpu.total = dxgi.total;
                gpu.used = dxgi.used;
            }
            for (pid, client) in dxgi.clients {
                let entry = gpu.clients.entry(pid).or_default();
                entry.load = entry.load.or(client.load);
                if !gpu.shared {
                    entry.memory = entry.memory.or(client.memory);
                }
            }
        }
        devices.push(gpu);
    }
    devices
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_allocations_never_become_vram() {
        let mut devices = Adapters::from([(
            (0, 1),
            Gpu {
                shared: true,
                ..Default::default()
            },
        )]);
        shared_memory(
            &mut devices,
            vec![("pid_17_luid_0x0_0x1_phys_0".into(), 1024.)],
        );
        let g = &devices[&(0, 1)];
        assert_eq!(g.shared_bytes[&17], 1024);
        assert_eq!(g.clients[&17].memory, None);
    }

    #[test]
    fn clients_distinguish_unavailable_partial_and_empty_counters() {
        let intel = Gpu {
            shared: true,
            ..Gpu::default()
        };
        let mut gpus = Adapters::from([((0, 1), Gpu::default()), ((0, 2), intel)]);
        clients(&mut gpus, None, None);
        assert!(
            gpus.values()
                .all(|g| g.client_status.contains("unavailable"))
        );
        clients(
            &mut gpus,
            None,
            Some(vec![("pid_17_luid_0x0_0x1_phys_0".into(), 1024.)]),
        );
        assert_eq!(gpus[&(0, 1)].clients[&17].memory, Some(1024));
        assert!(gpus[&(0, 1)].client_status.contains("Partial"));
        assert!(gpus[&(0, 2)].client_status.contains("unavailable"));
        clients(&mut gpus, Some(vec![]), None);
        assert!(gpus[&(0, 1)].client_status.contains("Partial"));
        assert!(gpus[&(0, 2)].client_status.is_empty());
        clients(&mut gpus, Some(vec![]), Some(vec![]));
        assert!(gpus.values().all(|g| g.client_status.is_empty()));
    }

    #[test]
    fn client_data_can_come_from_either_provider() {
        let mut dxgi = Gpu {
            id: "0000:01:00.0".into(),
            ..Gpu::default()
        };
        let mut nvml = Gpu {
            client_status: "Partial NVML process data".into(),
            ..dxgi.clone()
        };
        dxgi.clients.entry(13).or_default().load = Some(25.);
        let devices = merge(Adapters::from([((0, 1), dxgi.clone())]), vec![nvml.clone()]);
        assert!(devices[0].client_status.is_empty());
        assert_eq!(devices[0].clients[&13].load, Some(25.));
        dxgi.clients.clear();
        dxgi.client_status = "Per-process GPU counters unavailable".into();
        nvml.client_status.clear();
        nvml.clients.entry(14).or_default().load = Some(10.);
        let devices = merge(Adapters::from([((0, 1), dxgi)]), vec![nvml]);
        assert!(devices[0].client_status.is_empty());
        assert_eq!(devices[0].clients[&14].load, Some(10.));
    }

    #[test]
    fn nvml_and_dxgi_match_only_the_same_card_and_respect_unified_memory() {
        let mut first = Gpu {
            id: "0000:01:00.0".into(),
            name: "NVIDIA".into(),
            shared: true,
            ..Gpu::default()
        };
        first.clients.entry(10).or_default().load = Some(70.);
        let second = Gpu {
            id: "0000:02:00.0".into(),
            shared: false,
            ..first.clone()
        };
        let mut nvml = Gpu {
            shared: false,
            total: Some(256),
            used: Some(45),
            ..first.clone()
        };
        nvml.clients.entry(10).or_default().memory = Some(20);
        let gpus = merge(
            Adapters::from([((0, 1), first), ((0, 2), second.clone())]),
            vec![nvml],
        );
        assert_eq!(gpus.len(), 2);
        assert_eq!(gpus[0], second);
        assert!(gpus[1].shared);
        assert_eq!(
            (gpus[1].total, gpus[1].used, gpus[1].clients[&10].memory),
            (None, None, None)
        );
    }

    #[test]
    fn engines_are_grouped_by_adapter_and_physical_node() {
        let mut gpus = Adapters::from([((0, 1), Gpu::default()), ((0, 2), Gpu::default())]);
        activity(
            &mut gpus,
            vec![
                (
                    "pid_3_luid_0x00000000_0x00000001_phys_0_eng_0_engtype_3D".into(),
                    35.,
                ),
                (
                    "pid_7_luid_0x00000000_0x00000001_phys_0_eng_0_engtype_3D".into(),
                    30.,
                ),
                (
                    "pid_7_luid_0x00000000_0x00000001_phys_1_eng_0_engtype_3D".into(),
                    15.,
                ),
                (
                    "pid_7_luid_0x00000000_0x00000001_phys_0_eng_1_engtype_VideoDecode".into(),
                    60.,
                ),
                (
                    "pid_7_luid_0x00000000_0x00000002_phys_0_eng_0_engtype_3D".into(),
                    11.,
                ),
                ("_Total".into(), 100.),
            ],
        );
        let a = &gpus[&(0, 1)];
        assert_eq!(a.load, Some(65.));
        assert_eq!(a.decoder, Some(60.));
        assert_eq!(a.clients[&7].load, Some(60.));
        assert_eq!(gpus[&(0, 2)].load, Some(11.));
    }

    #[test]
    fn dedicated_memory_is_per_adapter_without_shared_allocations() {
        let mut gpus = Adapters::from([
            ((u32::MAX, 10), Gpu::default()),
            (
                (0, 11),
                Gpu {
                    shared: true,
                    ..Gpu::default()
                },
            ),
        ]);
        memory(
            &mut gpus,
            vec![
                ("luid_0xffffffff_0x0000000a_phys_0".into(), 1024.),
                ("pid_7_luid_0xffffffff_0x0000000a_phys_0".into(), 512.),
                ("pid_7_luid_0x00000000_0x0000000b_phys_0".into(), 512.),
                ("pid_bad_luid_0xffffffff_0x0000000a_phys_0".into(), 512.),
            ],
        );
        let a = &gpus[&(u32::MAX, 10)];
        assert_eq!(a.used, Some(1024));
        assert_eq!(a.clients[&7].memory, Some(512));
        assert!(gpus[&(0, 11)].clients.is_empty());
    }
}
