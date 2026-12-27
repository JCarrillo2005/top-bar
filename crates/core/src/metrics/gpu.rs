use std::collections::HashMap;

use super::{MemoryUsage, Temperature};

/// What the GPU is doing right now.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GpuUsage {
    /// Busy fraction of the busiest engine, in `0.0..=1.0`.
    pub utilization: f32,
    /// Dedicated video memory.
    pub memory: MemoryUsage,
    /// `None` when the driver does not report it.
    pub temperature: Option<Temperature>,
}

/// Turns per-process engine readings into one GPU utilization, the way Task Manager does.
///
/// Each sample is `(engine, percent)`: the same engine shows up once per process
/// using it, so readings are summed per engine. The GPU is then as busy as its
/// busiest engine (3D, video decode, copy...), not the average of all of them.
pub fn gpu_utilization<'a>(samples: impl IntoIterator<Item = (&'a str, f64)>) -> f32 {
    let mut per_engine: HashMap<&str, f64> = HashMap::new();
    for (engine, percent) in samples {
        if percent.is_finite() && percent > 0.0 {
            *per_engine.entry(engine).or_default() += percent;
        }
    }

    let busiest = per_engine.into_values().fold(0.0, f64::max);
    (busiest / 100.0).clamp(0.0, 1.0) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_gpu_reports_zero() {
        assert_eq!(gpu_utilization([]), 0.0);
        assert_eq!(gpu_utilization([("3d", 0.0), ("copy", 0.0)]), 0.0);
    }

    #[test]
    fn processes_sharing_an_engine_add_up() {
        let samples = [("eng_0", 30.0), ("eng_0", 25.0), ("eng_1", 40.0)];

        assert!((gpu_utilization(samples) - 0.55).abs() < 1e-6);
    }

    #[test]
    fn busiest_engine_wins_over_the_average() {
        let samples = [("3d", 80.0), ("video", 10.0), ("copy", 0.0)];

        assert!((gpu_utilization(samples) - 0.80).abs() < 1e-6);
    }

    #[test]
    fn rounding_overshoot_is_capped() {
        assert_eq!(gpu_utilization([("3d", 70.0), ("3d", 40.0)]), 1.0);
    }

    #[test]
    fn garbage_readings_are_ignored() {
        assert_eq!(gpu_utilization([("3d", f64::NAN), ("3d", -5.0)]), 0.0);
    }
}
