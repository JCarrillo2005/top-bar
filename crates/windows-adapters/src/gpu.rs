//! GPU readings from the performance counters Task Manager reads.
//!
//! They come from the WDDM driver model, so NVIDIA, AMD and Intel all report
//! them the same way. GPU load jumps around a lot and every gauge move is a
//! redraw, so a reading is reused for `REFRESH`.
//!
//! The counters report every adapter, so DXGI picks the one to watch:
//! the hardware adapter with the most dedicated memory, i.e. the discrete
//! GPU on a laptop that also has an integrated one.

use std::time::{Duration, Instant};

use topbar_core::metrics::{GpuUsage, MemoryUsage, gpu_utilization};
use windows::Win32::Foundation::LUID;
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, IDXGIFactory1};
use windows::Win32::System::Performance::PDH_HCOUNTER;
use windows::core::{PCWSTR, w};

use crate::pdh::Query;
use crate::temperature::GpuThermometer;

const ENGINE_COUNTER: PCWSTR = w!(r"\GPU Engine(*)\Utilization Percentage");
const DEDICATED_COUNTER: PCWSTR = w!(r"\GPU Adapter Memory(*)\Dedicated Usage");
const SHARED_COUNTER: PCWSTR = w!(r"\GPU Adapter Memory(*)\Shared Usage");

/// Every other 1 s tick; the slack absorbs timer jitter.
const REFRESH: Duration = Duration::from_millis(1900);

pub struct GpuCounters {
    query: Query,
    engines: PDH_HCOUNTER,
    memory: PDH_HCOUNTER,
    /// Instance-name prefix of the watched adapter, e.g. `luid_0x00000000_0x0000fa79`.
    adapter: String,
    total_memory: u64,
    thermometer: Option<GpuThermometer>,
    last: Option<(Instant, GpuUsage)>,
}

impl GpuCounters {
    /// `None` when there is no hardware GPU or its counters are missing.
    pub fn open() -> Option<Self> {
        let (luid, video_memory) = main_adapter()?;

        let query = Query::open()?;
        let engines = query.add(ENGINE_COUNTER)?;
        let memory = query.add(video_memory.counter())?;
        // Utilization is a rate: take the baseline now so the first sample is real.
        query.collect()?;
        Some(Self {
            query,
            engines,
            memory,
            adapter: adapter_prefix(luid.HighPart, luid.LowPart),
            total_memory: video_memory.total(),
            thermometer: GpuThermometer::open(luid),
            last: None,
        })
    }

    pub fn sample(&mut self) -> Option<GpuUsage> {
        if let Some((taken, usage)) = self.last
            && taken.elapsed() < REFRESH
        {
            return Some(usage);
        }
        let usage = self.collect()?;
        self.last = Some((Instant::now(), usage));
        Some(usage)
    }

    fn collect(&mut self) -> Option<GpuUsage> {
        self.query.collect()?;

        let engines = self.query.read(self.engines)?;
        let utilization = gpu_utilization(
            engines
                .iter()
                .filter_map(|(instance, percent)| engine_of(instance, &self.adapter).map(|engine| (engine, *percent))),
        );

        let used = self
            .query
            .read(self.memory)?
            .iter()
            .filter(|(instance, _)| engine_of(instance, &self.adapter).is_some())
            .map(|(_, bytes)| *bytes)
            .sum::<f64>();

        Some(GpuUsage {
            utilization,
            memory: MemoryUsage {
                used: used as u64,
                total: self.total_memory,
            },
            temperature: self.thermometer.as_ref().and_then(GpuThermometer::read),
        })
    }
}

/// Where an adapter keeps its working memory.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VideoMemory {
    /// VRAM of a discrete card, or a big carve-out on an APU.
    Dedicated(u64),
    /// Integrated GPUs reserve little or nothing and work out of system RAM.
    Shared(u64),
}

impl VideoMemory {
    const MIN_DEDICATED: u64 = 512 * 1024 * 1024;

    fn of(dedicated: u64, shared: u64) -> Self {
        if dedicated >= Self::MIN_DEDICATED {
            Self::Dedicated(dedicated)
        } else {
            Self::Shared(shared)
        }
    }

    fn total(self) -> u64 {
        match self {
            Self::Dedicated(bytes) | Self::Shared(bytes) => bytes,
        }
    }

    fn counter(self) -> PCWSTR {
        match self {
            Self::Dedicated(_) => DEDICATED_COUNTER,
            Self::Shared(_) => SHARED_COUNTER,
        }
    }
}

fn main_adapter() -> Option<(LUID, VideoMemory)> {
    // SAFETY: plain DXGI calls; every returned interface is owned and released by its wrapper.
    unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
        (0..)
            .map_while(|index| factory.EnumAdapters1(index).ok())
            .filter_map(|adapter| adapter.GetDesc1().ok())
            .filter(|desc| desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 == 0)
            .max_by_key(|desc| desc.DedicatedVideoMemory)
            .map(|desc| {
                let memory = VideoMemory::of(desc.DedicatedVideoMemory as u64, desc.SharedSystemMemory as u64);
                (desc.AdapterLuid, memory)
            })
    }
}

/// How PDH names an adapter in instance names.
fn adapter_prefix(high: i32, low: u32) -> String {
    format!("luid_0x{:08x}_0x{low:08x}", high as u32)
}

/// The engine part of an instance name, if it belongs to `adapter`.
///
/// `pid_4242_luid_0x00000000_0x0000fa79_phys_0_eng_0_engtype_3D`
/// gives `luid_0x00000000_0x0000fa79_phys_0_eng_0`, shared by every process using that engine.
fn engine_of<'a>(instance: &'a str, adapter: &str) -> Option<&'a str> {
    let start = instance.find("luid_")?;
    let engine = instance[start..].split("_engtype_").next()?;
    engine
        .get(..adapter.len())?
        .eq_ignore_ascii_case(adapter)
        .then_some(engine)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ADAPTER: &str = "luid_0x00000000_0x0000fa79";

    const GIB: u64 = 1024 * 1024 * 1024;

    #[test]
    fn discrete_cards_report_their_vram() {
        assert_eq!(VideoMemory::of(4 * GIB, 8 * GIB), VideoMemory::Dedicated(4 * GIB));
    }

    #[test]
    fn integrated_gpus_report_shared_memory() {
        assert_eq!(VideoMemory::of(128 * 1024 * 1024, 8 * GIB), VideoMemory::Shared(8 * GIB));
        assert_eq!(VideoMemory::of(0, 8 * GIB), VideoMemory::Shared(8 * GIB));
    }

    #[test]
    fn apu_carve_out_counts_as_dedicated() {
        assert_eq!(VideoMemory::of(2 * GIB, 8 * GIB), VideoMemory::Dedicated(2 * GIB));
    }

    #[test]
    fn adapter_prefix_matches_pdh_naming() {
        assert_eq!(adapter_prefix(0, 0xFA79), ADAPTER);
    }

    #[test]
    fn engine_strips_process_and_engine_type() {
        let instance = "pid_4242_luid_0x00000000_0x0000FA79_phys_0_eng_3_engtype_VideoDecode";

        assert_eq!(engine_of(instance, ADAPTER), Some("luid_0x00000000_0x0000FA79_phys_0_eng_3"));
    }

    #[test]
    fn same_engine_from_two_processes_shares_a_key() {
        let a = engine_of("pid_1_luid_0x00000000_0x0000fa79_phys_0_eng_0_engtype_3D", ADAPTER);
        let b = engine_of("pid_2_luid_0x00000000_0x0000fa79_phys_0_eng_0_engtype_3D", ADAPTER);

        assert!(a.is_some());
        assert_eq!(a, b);
    }

    #[test]
    fn other_adapters_are_ignored() {
        let instance = "pid_1_luid_0x00000000_0x00010c51_phys_0_eng_0_engtype_3D";

        assert_eq!(engine_of(instance, ADAPTER), None);
    }

    #[test]
    fn adapter_memory_instances_match_too() {
        assert!(engine_of("luid_0x00000000_0x0000fa79_phys_0", ADAPTER).is_some());
    }

    #[test]
    fn malformed_names_are_ignored() {
        assert_eq!(engine_of("_Total", ADAPTER), None);
        assert_eq!(engine_of("luid_0x0", ADAPTER), None);
    }
}
