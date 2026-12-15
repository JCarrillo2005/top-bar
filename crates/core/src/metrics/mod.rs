//! System metrics: what the bar shows about the machine and the port that provides it.

mod cpu;
mod level;
mod memory;

pub use cpu::{CpuTimes, cpu_usage};
pub use level::Level;
pub use memory::MemoryUsage;

/// One reading of every metric, taken at the same moment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SystemSnapshot {
    /// CPU busy fraction since the previous sample, in `0.0..=1.0`.
    pub cpu: f32,
    pub memory: MemoryUsage,
}

/// Port: reads the current state of the machine.
///
/// CPU usage is a rate, so implementations remember the previous reading
/// and each `sample` reports the usage since the last call.
pub trait MetricsProvider {
    type Error: std::error::Error;

    fn sample(&mut self) -> Result<SystemSnapshot, Self::Error>;
}
