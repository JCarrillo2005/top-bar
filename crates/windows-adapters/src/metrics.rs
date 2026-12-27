//! CPU and memory straight from Win32, GPU and temperatures from their own adapters.

use std::mem::size_of;

use topbar_core::metrics::{CpuTimes, MemoryUsage, MetricsProvider, SystemSnapshot, cpu_usage};
use windows::Win32::Foundation::FILETIME;
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::GetSystemTimes;

use crate::gpu::GpuCounters;
use crate::temperature::CpuThermometer;

pub struct WindowsMetrics {
    previous_cpu: CpuTimes,
    cpu_thermometer: Option<CpuThermometer>,
    gpu: Option<GpuCounters>,
}

impl WindowsMetrics {
    /// Takes a baseline CPU reading so the first `sample` already reports real usage.
    pub fn new() -> windows::core::Result<Self> {
        Ok(Self {
            previous_cpu: read_cpu_times()?,
            cpu_thermometer: CpuThermometer::open(),
            gpu: GpuCounters::open(),
        })
    }
}

impl MetricsProvider for WindowsMetrics {
    type Error = windows::core::Error;

    fn sample(&mut self) -> windows::core::Result<SystemSnapshot> {
        let current = read_cpu_times()?;
        let cpu = cpu_usage(self.previous_cpu, current);
        self.previous_cpu = current;

        Ok(SystemSnapshot {
            cpu,
            cpu_temperature: self.cpu_thermometer.as_mut().and_then(CpuThermometer::sample),
            memory: read_memory()?,
            gpu: self.gpu.as_mut().and_then(GpuCounters::sample),
        })
    }
}

fn read_cpu_times() -> windows::core::Result<CpuTimes> {
    let (mut idle, mut kernel, mut user) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
    // SAFETY: the three out-parameters are valid locals.
    unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user))? };

    // Windows counts idle time inside kernel time.
    let idle = ticks(idle);
    let busy = ticks(kernel).saturating_sub(idle) + ticks(user);
    Ok(CpuTimes { idle, busy })
}

fn read_memory() -> windows::core::Result<MemoryUsage> {
    let mut status = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    // SAFETY: `status` is a valid MEMORYSTATUSEX with its length set.
    unsafe { GlobalMemoryStatusEx(&mut status)? };

    Ok(MemoryUsage {
        used: status.ullTotalPhys.saturating_sub(status.ullAvailPhys),
        total: status.ullTotalPhys,
    })
}

fn ticks(time: FILETIME) -> u64 {
    (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime)
}
