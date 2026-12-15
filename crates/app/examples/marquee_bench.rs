//! Renders the bar UI with a long, playing title so the marquee scrolls, without
//! touching the real app bar or media session. Used to measure the marquee's CPU cost:
//!
//! cargo run --release --example marquee_bench
//! BENCH_PAUSED=1 cargo run --release --example marquee_bench   (baseline)

slint::include_modules!();

fn main() -> Result<(), slint::PlatformError> {
    slint::BackendSelector::new()
        .backend_name("winit".into())
        .renderer_name("software".into())
        .select()?;

    let ui = TopBar::new()?;
    ui.window().set_size(slint::PhysicalSize::new(1920, 40));
    ui.set_revealed(true);
    ui.set_time("19:56".into());
    ui.set_date("Mon 14 Dec".into());
    ui.set_media(MediaView {
        active: true,
        title: "A Deliberately Very Long Song Title That Cannot Possibly Fit".into(),
        artist: "Some Artist".into(),
        // BENCH_PAUSED=1 renders the same UI with the marquee stopped, as a baseline.
        playing: std::env::var_os("BENCH_PAUSED").is_none(),
    });
    ui.run()
}
