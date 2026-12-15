//! Turns domain readings into what the widgets display.

use topbar_core::metrics::{Level, MemoryUsage};

use crate::{MetricLevel, MetricView};

const GIB: f64 = 1024.0 * 1024.0 * 1024.0;

/// Keeps the per-metric display state between ticks.
#[derive(Default)]
pub struct MetricsPresenter {
    cpu_gauge: Gauge,
    memory_gauge: Gauge,
}

impl MetricsPresenter {
    pub fn cpu(&mut self, fraction: f32) -> MetricView {
        MetricView {
            value: percent(fraction).into(),
            detail: Default::default(),
            gauge: self.cpu_gauge.follow(fraction),
            level: level(fraction),
        }
    }

    pub fn memory(&mut self, memory: MemoryUsage) -> MetricView {
        let fraction = memory.fraction();
        MetricView {
            value: percent(fraction).into(),
            detail: gigabytes(memory).into(),
            gauge: self.memory_gauge.follow(fraction),
            level: level(fraction),
        }
    }
}

/// Gauge position snapped to coarse steps, with hysteresis.
///
/// Every gauge move plays an animation, and animations are what cost CPU in an
/// idle bar. Moving only when the reading drifts a full step away keeps the
/// gauge still under normal jitter (and stops it flapping on a step boundary).
#[derive(Default)]
struct Gauge {
    shown: f32,
}

impl Gauge {
    const STEP: f32 = 0.05;

    fn follow(&mut self, fraction: f32) -> f32 {
        let fraction = fraction.clamp(0.0, 1.0);
        if (fraction - self.shown).abs() >= Self::STEP {
            self.shown = (fraction / Self::STEP).round() * Self::STEP;
        }
        self.shown
    }
}

fn percent(fraction: f32) -> String {
    format!("{:.0}%", (fraction.clamp(0.0, 1.0) * 100.0).round())
}

fn gigabytes(memory: MemoryUsage) -> String {
    format!("{:.1} / {:.1} GB", gib(memory.used), gib(memory.total))
}

fn gib(bytes: u64) -> f64 {
    bytes as f64 / GIB
}

fn level(fraction: f32) -> MetricLevel {
    match Level::from_fraction(fraction) {
        Level::Normal => MetricLevel::Normal,
        Level::High => MetricLevel::High,
        Level::Critical => MetricLevel::Critical,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpu_shows_rounded_percent_without_detail() {
        let view = MetricsPresenter::default().cpu(0.426);

        assert_eq!(view.value, "43%");
        assert_eq!(view.detail, "");
        assert_eq!(view.level, MetricLevel::Normal);
    }

    #[test]
    fn percent_is_clamped_to_valid_range() {
        assert_eq!(percent(-0.2), "0%");
        assert_eq!(percent(1.7), "100%");
    }

    #[test]
    fn memory_shows_percent_and_gigabytes_on_hover() {
        let memory = MemoryUsage {
            used: 12 * 1024 * 1024 * 1024,
            total: 16 * 1024 * 1024 * 1024,
        };

        let view = MetricsPresenter::default().memory(memory);

        assert_eq!(view.value, "75%");
        assert_eq!(view.detail, "12.0 / 16.0 GB");
        assert_eq!(view.level, MetricLevel::High);
    }

    #[test]
    fn critical_usage_maps_to_critical_level() {
        assert_eq!(MetricsPresenter::default().cpu(0.95).level, MetricLevel::Critical);
    }

    #[test]
    fn gauge_snaps_to_steps() {
        let mut gauge = Gauge::default();

        assert!((gauge.follow(0.42) - 0.40).abs() < 1e-6);
    }

    #[test]
    fn gauge_ignores_jitter_within_a_step() {
        let mut gauge = Gauge::default();
        let start = gauge.follow(0.40);

        for jitter in [0.37, 0.43, 0.38, 0.44, 0.36] {
            assert_eq!(gauge.follow(jitter), start);
        }
    }

    #[test]
    fn gauge_does_not_flap_on_a_step_boundary() {
        let mut gauge = Gauge::default();
        let first = gauge.follow(0.074);

        assert_eq!(gauge.follow(0.076), first);
        assert_eq!(gauge.follow(0.074), first);
    }

    #[test]
    fn gauge_moves_on_real_changes() {
        let mut gauge = Gauge::default();
        gauge.follow(0.10);

        assert!((gauge.follow(0.80) - 0.80).abs() < 1e-6);
    }
}
