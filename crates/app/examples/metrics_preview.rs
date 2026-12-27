//! Snapshots the metrics with and without temperatures at common screen widths,
//! without touching the real app bar.
//!
//! cargo run --release -p topbar --example metrics_preview -- <output folder>
//! Writes `<case>-<logical width>.bmp` files.

use std::path::{Path, PathBuf};
use std::time::Duration;

use slint::{ComponentHandle, Rgba8Pixel, SharedPixelBuffer, Timer};

slint::include_modules!();

/// Long enough for every animation to finish.
const SETTLE: Duration = Duration::from_millis(1200);
const WIDTHS: [f32; 4] = [1280.0, 1366.0, 1536.0, 1920.0];

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let out: PathBuf = std::env::args().nth(1).unwrap_or_else(|| ".".into()).into();

    slint::BackendSelector::new()
        .backend_name("winit".into())
        .renderer_name("software".into())
        .select()?;

    let ui = TopBar::new()?;
    ui.set_revealed(true);
    ui.set_time("21:58".into());
    ui.set_media(MediaView {
        active: true,
        title: "One Beer".into(),
        artist: "MF DOOM".into(),
        playing: false,
    });
    ui.set_memory(metric("47%", 0.45, "", MetricLevel::Normal));

    let shots = WIDTHS
        .into_iter()
        .flat_map(|width| ["normal", "hot", "cpu-only", "missing"].map(|case| (case, width)))
        .collect();
    next(ui.as_weak(), shots, 0, out);
    ui.run()?;
    Ok(())
}

fn next(weak: slint::Weak<TopBar>, shots: Vec<(&'static str, f32)>, index: usize, out: PathBuf) {
    let Some(ui) = weak.upgrade() else { return };
    let Some(&(case, width)) = shots.get(index) else {
        let _ = slint::quit_event_loop();
        return;
    };

    ui.window().set_size(slint::LogicalSize::new(width, 32.0));
    let (cpu, gpu) = match case {
        "hot" => (
            metric("100%", 1.0, "100°", MetricLevel::Critical),
            metric("100%", 1.0, "84°", MetricLevel::High),
        ),
        "cpu-only" => (
            metric("100%", 1.0, "100°", MetricLevel::Critical),
            metric("17%", 0.15, "", MetricLevel::Normal),
        ),
        "missing" => (
            metric("4%", 0.05, "", MetricLevel::Normal),
            metric("17%", 0.15, "", MetricLevel::Normal),
        ),
        _ => (
            metric("4%", 0.05, "57°", MetricLevel::Normal),
            metric("17%", 0.15, "50°", MetricLevel::Normal),
        ),
    };
    ui.set_cpu(cpu);
    ui.set_gpu(gpu);

    Timer::single_shot(SETTLE, move || {
        save(&ui, &out.join(format!("{case}-{width}.bmp")));
        next(ui.as_weak(), shots, index + 1, out);
    });
}

fn metric(value: &str, gauge: f32, temperature: &str, level: MetricLevel) -> MetricView {
    MetricView {
        value: value.into(),
        detail: Default::default(),
        gauge,
        level,
        temperature: temperature.into(),
        temperature_level: level,
    }
}

fn save(ui: &TopBar, path: &Path) {
    match ui.window().take_snapshot() {
        Ok(buffer) => std::fs::write(path, bmp(&buffer)).unwrap_or_else(|err| eprintln!("{err}")),
        Err(err) => eprintln!("snapshot failed: {err}"),
    }
}

/// Minimal 32-bit top-down BMP.
fn bmp(buffer: &SharedPixelBuffer<Rgba8Pixel>) -> Vec<u8> {
    let (width, height) = (buffer.width(), buffer.height());
    let pixels = width * height * 4;
    let mut file = Vec::with_capacity(54 + pixels as usize);
    file.extend_from_slice(b"BM");
    file.extend_from_slice(&(54 + pixels).to_le_bytes());
    file.extend_from_slice(&[0; 4]);
    file.extend_from_slice(&54u32.to_le_bytes());
    file.extend_from_slice(&40u32.to_le_bytes());
    file.extend_from_slice(&(width as i32).to_le_bytes());
    file.extend_from_slice(&(-(height as i32)).to_le_bytes());
    file.extend_from_slice(&1u16.to_le_bytes());
    file.extend_from_slice(&32u16.to_le_bytes());
    file.extend_from_slice(&[0; 24]);
    for pixel in buffer.as_slice() {
        file.extend_from_slice(&[pixel.b, pixel.g, pixel.r, 255]);
    }
    file
}
