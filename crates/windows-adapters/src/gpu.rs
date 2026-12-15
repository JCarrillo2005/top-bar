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
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, IDXGIFactory1};
use windows::Win32::System::Performance::{
    PDH_CSTATUS_NEW_DATA, PDH_CSTATUS_VALID_DATA, PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_HCOUNTER,
    PDH_HQUERY, PDH_MORE_DATA, PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData,
    PdhGetFormattedCounterArrayW, PdhOpenQueryW,
};
use windows::core::{PCWSTR, w};

const ENGINE_COUNTER: PCWSTR = w!(r"\GPU Engine(*)\Utilization Percentage");
const DEDICATED_COUNTER: PCWSTR = w!(r"\GPU Adapter Memory(*)\Dedicated Usage");
const SHARED_COUNTER: PCWSTR = w!(r"\GPU Adapter Memory(*)\Shared Usage");

/// Every other 1 s tick; the slack absorbs timer jitter.
const REFRESH: Duration = Duration::from_millis(1900);

pub struct GpuCounters {
    query: PDH_HQUERY,
    engines: PDH_HCOUNTER,
    memory: PDH_HCOUNTER,
    /// Instance-name prefix of the watched adapter, e.g. `luid_0x00000000_0x0000fa79`.
    adapter: String,
    total_memory: u64,
    /// Reused between samples: the engine list has a few hundred entries.
    buffer: Vec<u64>,
    last: Option<(Instant, GpuUsage)>,
}

impl GpuCounters {
    /// `None` when there is no hardware GPU or its counters are missing.
    pub fn open() -> Option<Self> {
        let (adapter, video_memory) = main_adapter()?;

        let mut query = PDH_HQUERY::default();
        // SAFETY: `query` is a valid out-parameter.
        check(unsafe { PdhOpenQueryW(PCWSTR::null(), 0, &mut query) })?;
        // From here on, Drop closes the query on every exit path.
        let mut counters = Self {
            query,
            engines: PDH_HCOUNTER::default(),
            memory: PDH_HCOUNTER::default(),
            adapter,
            total_memory: video_memory.total(),
            buffer: Vec::new(),
            last: None,
        };

        // SAFETY: the query is open and the out-parameters are valid fields.
        unsafe {
            check(PdhAddEnglishCounterW(query, ENGINE_COUNTER, 0, &mut counters.engines))?;
            check(PdhAddEnglishCounterW(query, video_memory.counter(), 0, &mut counters.memory))?;
            // Utilization is a rate: take the baseline now so the first sample is real.
            check(PdhCollectQueryData(query))?;
        }
        Some(counters)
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
        // SAFETY: the query stays open for the lifetime of `self`.
        check(unsafe { PdhCollectQueryData(self.query) })?;

        let engines = read_counter(self.engines, &mut self.buffer)?;
        let utilization = gpu_utilization(
            engines
                .iter()
                .filter_map(|(instance, percent)| engine_of(instance, &self.adapter).map(|engine| (engine, *percent))),
        );

        let used = read_counter(self.memory, &mut self.buffer)?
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
        })
    }
}

impl Drop for GpuCounters {
    fn drop(&mut self) {
        // SAFETY: closing the query also frees its counters; nothing uses them afterwards.
        unsafe { PdhCloseQuery(self.query) };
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

fn main_adapter() -> Option<(String, VideoMemory)> {
    // SAFETY: plain DXGI calls; every returned interface is owned and released by its wrapper.
    unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
        (0..)
            .map_while(|index| factory.EnumAdapters1(index).ok())
            .filter_map(|adapter| adapter.GetDesc1().ok())
            .filter(|desc| desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 == 0)
            .max_by_key(|desc| desc.DedicatedVideoMemory)
            .map(|desc| {
                let luid = desc.AdapterLuid;
                let memory = VideoMemory::of(desc.DedicatedVideoMemory as u64, desc.SharedSystemMemory as u64);
                (adapter_prefix(luid.HighPart, luid.LowPart), memory)
            })
    }
}

/// Every instance of a wildcard counter with its value, from the last collection.
fn read_counter(counter: PDH_HCOUNTER, buffer: &mut Vec<u64>) -> Option<Vec<(String, f64)>> {
    let (mut size, mut count) = (0u32, 0u32);
    // SAFETY: asking for the needed size only; no buffer is written.
    let status = unsafe { PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut size, &mut count, None) };
    match status {
        PDH_MORE_DATA => {}
        0 => return Some(Vec::new()),
        _ => return None,
    }

    // Names are stored after the items, so the buffer is sized in bytes;
    // u64 words keep it aligned for the f64 and pointer fields.
    buffer.resize((size as usize).div_ceil(8), 0);
    let items = buffer.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
    // SAFETY: `buffer` holds at least `size` bytes, as PDH asked for.
    check(unsafe { PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut size, &mut count, Some(items)) })?;

    // SAFETY: PDH wrote `count` items, whose names point inside `buffer`.
    let items = unsafe { std::slice::from_raw_parts(items, count as usize) };
    let readings = items
        .iter()
        .filter(|item| matches!(item.FmtValue.CStatus, PDH_CSTATUS_VALID_DATA | PDH_CSTATUS_NEW_DATA))
        // SAFETY: valid items carry a double and a NUL-terminated name.
        .filter_map(|item| unsafe { Some((item.szName.to_string().ok()?, item.FmtValue.Anonymous.doubleValue)) })
        .collect();
    Some(readings)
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

fn check(status: u32) -> Option<()> {
    (status == 0).then_some(())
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
