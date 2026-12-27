//! System metrics: what the bar shows about the machine and the port that provides it.

mod cpu;
mod gpu;
mod level;
mod memory;
mod temperature;

pub use cpu::{CpuTimes, cpu_usage};
pub use gpu::{GpuUsage, gpu_utilization};
pub use level::Level;
pub use memory::MemoryUsage;
pub use temperature::{Temperature, ThermalZones};

/// One reading of every metric, taken at the same moment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SystemSnapshot {
    /// CPU busy fraction since the previous sample, in `0.0..=1.0`.
    pub cpu: f32,
    /// `None` when the machine exposes no usable sensor.
    pub cpu_temperature: Option<Temperature>,
    pub memory: MemoryUsage,
    /// `None` when the machine exposes no GPU counters (VMs, remote sessions).
    pub gpu: Option<GpuUsage>,
}

/// Port: reads the current state of the machine.
///
/// CPU usage is a rate, so implementations remember the previous reading
/// and each `sample` reports the usage since the last call.
pub trait MetricsProvider {
    type Error: std::error::Error;

    fn sample(&mut self) -> Result<SystemSnapshot, Self::Error>;
}
