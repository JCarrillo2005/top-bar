//! Snapshots the center box while a track plays, as playback stops, and once
//! the media slot has folded, without touching the real app bar or media session.
//!
//! cargo run --release --example fold_preview -- <output folder>
//! Writes playing.bmp, holding.bmp (inside the grace period) and folded.bmp.

use std::path::{Path, PathBuf};
use std::time::Duration;

use slint::{ComponentHandle, Rgba8Pixel, SharedPixelBuffer, Timer};

slint::include_modules!();

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let out: PathBuf = std::env::args().nth(1).unwrap_or_else(|| ".".into()).into();

    slint::BackendSelector::new()
        .backend_name("winit".into())
        .renderer_name("software".into())
        .select()?;

    let ui = TopBar::new()?;
    ui.window().set_size(slint::PhysicalSize::new(1920, 40));
    ui.set_revealed(true);
    ui.set_time("21:58".into());
    ui.set_date("Mon 14 Dec".into());
    ui.set_media(MediaView {
        active: true,
        title: "Sexy Bitch (feat. Akon)".into(),
        artist: "David Guetta".into(),
        playing: true,
    });

    let steps: [(u64, Option<&str>); 4] = [
        (1000, Some("playing")),
        (1100, None), // playback stops
        (1800, Some("holding")),
        (4000, Some("folded")),
    ];
    for (at, shot) in steps {
        let weak = ui.as_weak();
        let out = out.clone();
        Timer::single_shot(Duration::from_millis(at), move || {
            let Some(ui) = weak.upgrade() else { return };
            match shot {
                Some(name) => save(&ui, &out.join(format!("{name}.bmp"))),
                None => ui.set_media(MediaView::default()),
            }
            if shot == Some("folded") {
                let _ = slint::quit_event_loop();
            }
        });
    }

    ui.run()?;
    Ok(())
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
