//! Composition root: builds the UI, plugs the Windows adapters into it and runs the loop.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::cell::RefCell;
use std::error::Error;
use std::rc::Rc;
use std::time::Duration;

use slint::{ComponentHandle, Timer, TimerMode, Weak};
use topbar_core::bar::{BarSpec, ScreenReserver};
use topbar_core::media::MediaSource;
use topbar_core::metrics::MetricsProvider;
use topbar_windows::{AppBar, AppBarError, WindowsMedia, WindowsMetrics, task_manager};

mod presenter;

use presenter::MetricsPresenter;

slint::include_modules!();

const BAR: BarSpec = BarSpec { height: 32 };
const TICK: Duration = Duration::from_secs(1);

fn main() -> Result<(), Box<dyn Error>> {
    select_renderer()?;
    let ui = TopBar::new()?;
    let app_bar: Rc<RefCell<Option<AppBar>>> = Rc::default();

    ui.on_quit_requested(|| {
        let _ = slint::quit_event_loop();
    });
    ui.on_metrics_open(|| {
        if !task_manager::open() {
            eprintln!("topbar: could not open Task Manager");
        }
    });
    quit_on_ctrl_c()?;

    let ticker = start_ticker(&ui, WindowsMetrics::new()?);
    let media = connect_media(&ui, WindowsMedia::new());

    ui.show()?;
    attach_when_ready(ui.as_weak(), Rc::clone(&app_bar), 0);

    slint::run_event_loop()?;

    // Give the screen space back before the window goes away.
    drop(app_bar.take());
    drop((ticker, media));
    Ok(())
}

/// A thin bar redraws tiny regions, so CPU rendering beats an OpenGL context:
/// measured ~20 MB working set versus ~80 MB with FemtoVG.
/// `SLINT_BACKEND` still overrides it, e.g. `SLINT_BACKEND=winit-femtovg`.
fn select_renderer() -> Result<(), slint::PlatformError> {
    if std::env::var_os("SLINT_BACKEND").is_some() {
        return Ok(());
    }
    slint::BackendSelector::new()
        .backend_name("winit".into())
        .renderer_name("software".into())
        .select()
}

/// The native window is created by the event loop some iterations after `show()`,
/// so retry with one-shot timers until its handle exists. Nothing keeps ticking afterwards.
fn attach_when_ready(weak_ui: Weak<TopBar>, slot: Rc<RefCell<Option<AppBar>>>, attempt: u32) {
    const RETRY: Duration = Duration::from_millis(16);
    const MAX_ATTEMPTS: u32 = 120; // ~2 s

    let Some(ui) = weak_ui.upgrade() else { return };
    match AppBar::attach(&ui.window().window_handle()) {
        Ok(bar) => match reserve(bar) {
            Ok(bar) => {
                *slot.borrow_mut() = Some(bar);
                ui.set_revealed(true);
            }
            Err(err) => fail(&err),
        },
        Err(AppBarError::NoWindowHandle) if attempt < MAX_ATTEMPTS => {
            Timer::single_shot(RETRY, move || attach_when_ready(weak_ui, slot, attempt + 1));
        }
        Err(err) => fail(&err),
    }
}

fn fail(err: &dyn Error) {
    eprintln!("topbar: could not become an app bar: {err}");
    let _ = slint::quit_event_loop();
}

fn reserve(mut bar: AppBar) -> Result<AppBar, AppBarError> {
    let rect = bar.reserve(BAR)?;
    eprintln!(
        "topbar: reserved {}x{} px at ({}, {})",
        rect.width(),
        rect.height(),
        rect.left,
        rect.top
    );
    Ok(bar)
}

/// One timer drives every polled widget, so the process wakes up once per second at most.
fn start_ticker(ui: &TopBar, mut metrics: impl MetricsProvider + 'static) -> Timer {
    let mut refresh = {
        let weak_ui = ui.as_weak();
        let mut presenter = MetricsPresenter::default();
        move || {
            let Some(ui) = weak_ui.upgrade() else { return };

            let now = chrono::Local::now();
            ui.set_time(now.format("%H:%M").to_string().into());
            ui.set_date(now.format("%a %d %b").to_string().into());

            // On a failed reading keep showing the previous one.
            match metrics.sample() {
                Ok(snapshot) => {
                    ui.set_cpu(presenter.cpu(snapshot.cpu, snapshot.cpu_temperature));
                    ui.set_memory(presenter.memory(snapshot.memory));
                    ui.set_gpu(presenter.gpu(snapshot.gpu));
                }
                Err(err) => eprintln!("topbar: could not read metrics: {err}"),
            }
        }
    };
    refresh();

    let timer = Timer::default();
    timer.start(TimerMode::Repeated, TICK, refresh);
    timer
}

/// Media is pushed by events from a background thread and hopped onto the UI thread.
fn connect_media<M: MediaSource + 'static>(ui: &TopBar, media: M) -> Rc<M> {
    let media = Rc::new(media);

    let source = Rc::clone(&media);
    ui.on_media_toggle(move || source.toggle_play_pause());
    let source = Rc::clone(&media);
    ui.on_media_next(move || source.next());
    let source = Rc::clone(&media);
    ui.on_media_previous(move || source.previous());
    let source = Rc::clone(&media);
    ui.on_media_focus(move || source.focus_source());

    let weak_ui = ui.as_weak();
    media.watch(Box::new(move |now_playing| {
        let _ = weak_ui.upgrade_in_event_loop(move |ui| {
            ui.set_media(presenter::media_view(now_playing.as_ref()));
        });
    }));
    media
}

/// Ctrl+C must not kill the process before the app bar is unregistered.
fn quit_on_ctrl_c() -> Result<(), ctrlc::Error> {
    ctrlc::set_handler(|| {
        let _ = slint::invoke_from_event_loop(|| {
            let _ = slint::quit_event_loop();
        });
    })
}
