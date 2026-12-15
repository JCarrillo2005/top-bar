//! Composition root: builds the UI, plugs the Windows adapters into it and runs the loop.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::cell::RefCell;
use std::error::Error;
use std::rc::Rc;
use std::time::Duration;

use slint::{ComponentHandle, Timer, Weak};
use topbar_core::bar::{BarSpec, ScreenReserver};
use topbar_windows::{AppBar, AppBarError};

slint::include_modules!();

const BAR: BarSpec = BarSpec { height: 32 };

fn main() -> Result<(), Box<dyn Error>> {
    select_renderer()?;
    let ui = TopBar::new()?;
    let app_bar: Rc<RefCell<Option<AppBar>>> = Rc::default();

    ui.on_quit_requested(|| {
        let _ = slint::quit_event_loop();
    });
    quit_on_ctrl_c()?;

    ui.show()?;
    attach_when_ready(ui.as_weak(), Rc::clone(&app_bar), 0);

    slint::run_event_loop()?;

    // Give the screen space back before the window goes away.
    drop(app_bar.take());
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

/// Ctrl+C must not kill the process before the app bar is unregistered.
fn quit_on_ctrl_c() -> Result<(), ctrlc::Error> {
    ctrlc::set_handler(|| {
        let _ = slint::invoke_from_event_loop(|| {
            let _ = slint::quit_event_loop();
        });
    })
}
