//! Win32 application desktop toolbar ("app bar").
//!
//! Registering a window as an app bar makes the shell shrink the work area,
//! so maximized and snapped windows stop at the bar instead of covering it.
//! See <https://learn.microsoft.com/windows/win32/shell/application-desktop-toolbars>.

mod fullscreen;
mod monitor;
mod shell;
mod window;

use std::cell::Cell;
use std::ffi::c_void;
use std::fmt;

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use topbar_core::bar::{BarSpec, Rect, ScreenReserver};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Accessibility::HWINEVENTHOOK;
use windows::Win32::UI::WindowsAndMessaging::RegisterWindowMessageW;
use windows::core::w;

/// Shared between `AppBar` and the window subclass procedure.
///
/// Every field is a `Cell` because the subclass procedure re-enters while
/// `AppBar` methods run (for example `SetWindowPos` sends messages synchronously),
/// so only shared references may ever exist.
struct State {
    hwnd: HWND,
    callback_msg: u32,
    taskbar_created_msg: u32,
    spec: Cell<BarSpec>,
    rect: Cell<Rect>,
    registered: Cell<bool>,
    placing: Cell<bool>,
    /// A full-screen app is in front: the bar sits behind it instead of on top.
    full_screen: Cell<bool>,
    foreground_hook: Cell<HWINEVENTHOOK>,
}

/// A window registered with the shell as a top app bar.
pub struct AppBar {
    state: Box<State>,
}

impl AppBar {
    /// Turns an already created window into a fixed, non-activating app bar.
    ///
    /// The window must have been shown at least once so its native handle exists.
    pub fn attach(window: &impl HasWindowHandle) -> Result<Self, AppBarError> {
        let hwnd = native_hwnd(window)?;

        // SAFETY: plain calls with static, NUL-terminated wide strings.
        let (callback_msg, taskbar_created_msg) = unsafe {
            (
                RegisterWindowMessageW(w!("TopBar.AppBarNotify")),
                RegisterWindowMessageW(w!("TaskbarCreated")),
            )
        };

        let state = Box::new(State {
            hwnd,
            callback_msg,
            taskbar_created_msg,
            spec: Cell::new(BarSpec { height: 0 }),
            rect: Cell::new(Rect::default()),
            registered: Cell::new(false),
            placing: Cell::new(false),
            full_screen: Cell::new(false),
            foreground_hook: Cell::new(HWINEVENTHOOK::default()),
        });

        window::install(&state)?;
        window::apply_bar_styles(&state);

        Ok(Self { state })
    }

    /// Where the bar currently sits, in physical pixels.
    pub fn rect(&self) -> Rect {
        self.state.rect.get()
    }
}

impl ScreenReserver for AppBar {
    type Error = AppBarError;

    fn reserve(&mut self, spec: BarSpec) -> Result<Rect, AppBarError> {
        self.state.spec.set(spec);
        if !self.state.registered.get() {
            shell::register(&self.state)?;
        }
        shell::place(&self.state)
    }

    fn release(&mut self) {
        shell::remove(&self.state);
    }
}

impl Drop for AppBar {
    fn drop(&mut self) {
        self.release();
        window::uninstall(&self.state);
    }
}

fn native_hwnd(window: &impl HasWindowHandle) -> Result<HWND, AppBarError> {
    let handle = window
        .window_handle()
        .map_err(|_| AppBarError::NoWindowHandle)?;
    match handle.as_raw() {
        RawWindowHandle::Win32(win32) => Ok(HWND(win32.hwnd.get() as *mut c_void)),
        _ => Err(AppBarError::NoWindowHandle),
    }
}

#[derive(Debug)]
pub enum AppBarError {
    /// The UI toolkit has not created the native window yet.
    NoWindowHandle,
    /// The shell refused to register the window (it may already be an app bar).
    Rejected,
    Win32(windows::core::Error),
}

impl fmt::Display for AppBarError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoWindowHandle => f.write_str("native window handle is not available yet"),
            Self::Rejected => f.write_str("the shell rejected the app bar registration"),
            Self::Win32(err) => write!(f, "win32 call failed: {err}"),
        }
    }
}

impl std::error::Error for AppBarError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Win32(err) => Some(err),
            _ => None,
        }
    }
}

impl From<windows::core::Error> for AppBarError {
    fn from(err: windows::core::Error) -> Self {
        Self::Win32(err)
    }
}
