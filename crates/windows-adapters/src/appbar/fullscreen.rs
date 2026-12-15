//! Knowing when a full-screen app is in front, so the bar can step behind it.
//!
//! The shell's `ABN_FULLSCREENAPP` notification is only a hint: it also fires
//! when "Show desktop" (Win+D) brings up the desktop window, which covers the
//! screen too, and a missed "full screen ended" would leave the bar buried.
//! So the bar checks the foreground window itself, on that notification and
//! on every foreground change.

use std::cell::Cell;
use std::ptr;

use topbar_core::bar::Rect;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::WindowsAndMessaging::{
    EVENT_SYSTEM_FOREGROUND, GetClassNameW, GetForegroundWindow, GetWindowRect, IsWindowVisible,
    WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS,
};

use super::monitor::from_win;
use super::{State, window};

/// Shell windows that cover the screen without being an app: the desktop that
/// Win+D brings up, the wallpaper host behind it, and the taskbars.
const SHELL_CLASSES: [&str; 4] = [
    "Progman",
    "WorkerW",
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
];

fn is_shell_class(class: &str) -> bool {
    SHELL_CLASSES.contains(&class)
}

/// Whether the foreground window is an app covering the whole `monitor`.
pub(super) fn foreground_is_full_screen(own: HWND, monitor: Rect) -> bool {
    // SAFETY: plain queries; a window that vanishes meanwhile just fails them.
    unsafe {
        let foreground = GetForegroundWindow();
        if foreground.is_invalid() || foreground == own || !IsWindowVisible(foreground).as_bool() {
            return false;
        }
        if is_shell_class(&class_name(foreground)) {
            return false;
        }
        let mut rect = RECT::default();
        GetWindowRect(foreground, &mut rect).is_ok() && from_win(rect).covers(monitor)
    }
}

fn class_name(window: HWND) -> String {
    let mut buffer = [0u16; 64];
    // SAFETY: the buffer outlives the call and its length is passed along.
    let len = unsafe { GetClassNameW(window, &mut buffer) };
    String::from_utf16_lossy(&buffer[..len.max(0) as usize])
}

thread_local! {
    /// The bar that follows foreground changes. Win event callbacks carry no
    /// user data, and out-of-context hooks run on the thread that set them.
    static WATCHED: Cell<*const State> = const { Cell::new(ptr::null()) };
}

/// Re-checks the z-order every time another window comes to the foreground.
pub(super) fn watch_foreground(state: &State) {
    WATCHED.with(|watched| watched.set(state));
    // SAFETY: the callback is a plain function; the hook is removed in `stop_watching`.
    let hook = unsafe {
        SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            None,
            Some(on_foreground),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        )
    };
    state.foreground_hook.set(hook);
}

/// Safe to call more than once.
pub(super) fn stop_watching(state: &State) {
    let hook = state.foreground_hook.replace(HWINEVENTHOOK::default());
    if !hook.is_invalid() {
        // SAFETY: `hook` came from SetWinEventHook and is removed only once.
        let _ = unsafe { UnhookWinEvent(hook) };
    }
    WATCHED.with(|watched| {
        if ptr::eq(watched.get(), state) {
            watched.set(ptr::null());
        }
    });
}

unsafe extern "system" fn on_foreground(
    _: HWINEVENTHOOK,
    _: u32,
    _: HWND,
    _: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    let state = WATCHED.with(Cell::get);
    if !state.is_null() {
        // SAFETY: `stop_watching` clears the pointer before the State is freed.
        window::refresh_z_order(unsafe { &*state });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_shown_by_win_d_is_not_a_full_screen_app() {
        assert!(is_shell_class("Progman"));
        assert!(is_shell_class("WorkerW"));
    }

    #[test]
    fn taskbars_are_not_full_screen_apps() {
        assert!(is_shell_class("Shell_TrayWnd"));
        assert!(is_shell_class("Shell_SecondaryTrayWnd"));
    }

    #[test]
    fn games_and_browsers_can_be_full_screen() {
        assert!(!is_shell_class("GLFW30"));
        assert!(!is_shell_class("Chrome_WidgetWin_1"));
    }
}
