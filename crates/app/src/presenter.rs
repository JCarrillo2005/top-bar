//! Turns domain readings into what the widgets display.

use topbar_core::media::{NowPlaying, PlaybackStatus};
use topbar_core::metrics::{GpuUsage, Level, MemoryUsage, Temperature};

use crate::{MediaView, MetricLevel, MetricView};

const GIB: f64 = 1024.0 * 1024.0 * 1024.0;

/// Keeps the per-metric display state between ticks.
#[derive(Default)]
pub struct MetricsPresenter {
    cpu_gauge: Gauge,
    memory_gauge: Gauge,
    gpu_gauge: Gauge,
    cpu_temperature: TemperatureSlot,
    gpu_temperature: TemperatureSlot,
}

impl MetricsPresenter {
    pub fn cpu(&mut self, fraction: f32, temperature: Option<Temperature>) -> MetricView {
        let (temperature, temperature_level) = self.cpu_temperature.show(temperature);
        MetricView {
            value: percent(fraction).into(),
            detail: Default::default(),
            gauge: self.cpu_gauge.follow(fraction),
            level: level(Level::from_fraction(fraction)),
            temperature: temperature.into(),
            temperature_level,
        }
    }

    pub fn memory(&mut self, memory: MemoryUsage) -> MetricView {
        let fraction = memory.fraction();
        MetricView {
            value: percent(fraction).into(),
            detail: gigabytes(memory).into(),
            gauge: self.memory_gauge.follow(fraction),
            level: level(Level::from_fraction(fraction)),
            ..Default::default()
        }
    }

    /// Utilization as the value, video memory on hover. Without counters the
    /// widget keeps its place and shows a dash, so nothing beside it moves.
    pub fn gpu(&mut self, gpu: Option<GpuUsage>) -> MetricView {
        let (temperature, temperature_level) = self.gpu_temperature.show(gpu.and_then(|gpu| gpu.temperature));
        let Some(gpu) = gpu else {
            return MetricView {
                value: "\u{2014}".into(),
                detail: "Unavailable".into(),
                gauge: self.gpu_gauge.follow(0.0),
                level: MetricLevel::Normal,
                temperature: temperature.into(),
                temperature_level,
            };
        };
        MetricView {
            value: percent(gpu.utilization).into(),
            detail: gigabytes(gpu.memory).into(),
            gauge: self.gpu_gauge.follow(gpu.utilization),
            level: level(Level::from_fraction(gpu.utilization)),
            temperature: temperature.into(),
            temperature_level,
        }
    }
}

/// Opens with the first temperature and stays open: a reading that goes missing
/// later becomes a dash, so nothing beside it moves.
#[derive(Default)]
struct TemperatureSlot {
    open: bool,
}

impl TemperatureSlot {
    fn show(&mut self, temperature: Option<Temperature>) -> (String, MetricLevel) {
        self.open |= temperature.is_some();
        match temperature {
            Some(temperature) => (format!("{:.0}°", temperature.celsius()), level(temperature.level())),
            None if self.open => ("\u{2014}".into(), MetricLevel::Normal),
            None => (String::new(), MetricLevel::Normal),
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

/// Stopped sessions fold the widget away; paused ones stay so you can resume.
pub fn media_view(now_playing: Option<&NowPlaying>) -> MediaView {
    let Some(track) = now_playing.filter(|track| track.status != PlaybackStatus::Stopped) else {
        return MediaView::default();
    };

    let (title, artist) = if track.title.trim().is_empty() {
        (track.artist.trim(), "")
    } else {
        (track.title.trim(), track.artist.trim())
    };

    MediaView {
        active: true,
        title: title.into(),
        artist: artist.into(),
        playing: track.status == PlaybackStatus::Playing,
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

fn level(level: Level) -> MetricLevel {
    match level {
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
        let view = MetricsPresenter::default().cpu(0.426, None);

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
    fn gpu_shows_utilization_and_video_memory_on_hover() {
        let gpu = GpuUsage {
            utilization: 0.92,
            memory: MemoryUsage {
                used: 1024 * 1024 * 1024,
                total: 4 * 1024 * 1024 * 1024,
            },
            temperature: Temperature::from_celsius(50.2),
        };

        let view = MetricsPresenter::default().gpu(Some(gpu));

        assert_eq!(view.value, "92%");
        assert_eq!(view.detail, "1.0 / 4.0 GB");
        assert_eq!(view.temperature, "50°");
        assert_eq!(view.level, MetricLevel::Critical);
    }

    #[test]
    fn missing_gpu_keeps_the_widget_with_a_dash() {
        let view = MetricsPresenter::default().gpu(None);

        assert_eq!(view.value, "\u{2014}");
        assert_eq!(view.gauge, 0.0);
        assert_eq!(view.level, MetricLevel::Normal);
    }

    #[test]
    fn critical_usage_maps_to_critical_level() {
        assert_eq!(MetricsPresenter::default().cpu(0.95, None).level, MetricLevel::Critical);
    }

    #[test]
    fn temperature_has_its_own_level() {
        let view = MetricsPresenter::default().cpu(0.10, Temperature::from_celsius(91.4));

        assert_eq!(view.temperature, "91°");
        assert_eq!(view.temperature_level, MetricLevel::Critical);
        assert_eq!(view.level, MetricLevel::Normal);
    }

    #[test]
    fn without_a_sensor_there_is_no_temperature_slot() {
        assert_eq!(MetricsPresenter::default().cpu(0.10, None).temperature, "");
    }

    #[test]
    fn a_lost_temperature_keeps_its_slot_with_a_dash() {
        let mut presenter = MetricsPresenter::default();
        presenter.cpu(0.10, Temperature::from_celsius(57.0));

        assert_eq!(presenter.cpu(0.10, None).temperature, "\u{2014}");
    }

    fn track(title: &str, artist: &str, status: PlaybackStatus) -> NowPlaying {
        NowPlaying {
            title: title.into(),
            artist: artist.into(),
            status,
        }
    }

    #[test]
    fn nothing_playing_folds_the_widget() {
        assert!(!media_view(None).active);
    }

    #[test]
    fn stopped_session_folds_the_widget() {
        let stopped = track("Song", "Band", PlaybackStatus::Stopped);

        assert!(!media_view(Some(&stopped)).active);
    }

    #[test]
    fn playing_track_shows_title_and_artist() {
        let playing = track(" Song ", "Band", PlaybackStatus::Playing);

        let view = media_view(Some(&playing));

        assert!(view.active);
        assert!(view.playing);
        assert_eq!(view.title, "Song");
        assert_eq!(view.artist, "Band");
    }

    #[test]
    fn paused_track_stays_visible_to_resume() {
        let paused = track("Song", "Band", PlaybackStatus::Paused);

        let view = media_view(Some(&paused));

        assert!(view.active);
        assert!(!view.playing);
    }

    #[test]
    fn artist_takes_the_title_slot_when_title_is_missing() {
        let untitled = track("", "Podcast Show", PlaybackStatus::Playing);

        let view = media_view(Some(&untitled));

        assert_eq!(view.title, "Podcast Show");
        assert_eq!(view.artist, "");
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
