//! Window-level behavior: styles, z-order, and the subclass procedure that
//! receives shell notifications on a window owned by the UI toolkit.

use topbar_core::bar::Rect;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Shell::{
    ABM_ACTIVATE, ABM_WINDOWPOSCHANGED, ABN_FULLSCREENAPP, ABN_POSCHANGED, DefSubclassProc,
    RemoveWindowSubclass, SetWindowSubclass,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GWL_EXSTYLE, GetWindowLongPtrW, HWND_BOTTOM, HWND_TOPMOST, MA_NOACTIVATE, STYLESTRUCT, SW_HIDE,
    SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SetWindowLongPtrW,
    SetWindowPos, ShowWindow, WINDOWPOS, WM_ACTIVATE, WM_DPICHANGED, WM_MOUSEACTIVATE,
    WM_NCDESTROY, WM_STYLECHANGING, WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING, WS_EX_APPWINDOW,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
};

use super::{AppBarError, State, fullscreen, monitor, shell};

const SUBCLASS_ID: usize = 0x7470_6261; // "tpba"

/// Hidden from the taskbar and Alt+Tab, and never steals keyboard focus.
const BAR_EX_STYLE: u32 = WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0;

fn enforce_bar_style(ex_style: u32) -> u32 {
    (ex_style | BAR_EX_STYLE) & !WS_EX_APPWINDOW.0
}

pub(super) fn install(state: &State) -> Result<(), AppBarError> {
    let ref_data = state as *const State as usize;
    // SAFETY: `state` lives in a Box owned by AppBar, which removes the subclass before freeing it.
    unsafe { SetWindowSubclass(state.hwnd, Some(subclass_proc), SUBCLASS_ID, ref_data) }.ok()?;
    fullscreen::watch_foreground(state);
    Ok(())
}

pub(super) fn uninstall(state: &State) {
    fullscreen::stop_watching(state);
    // SAFETY: removing a subclass that may already be gone is harmless.
    unsafe {
        let _ = RemoveWindowSubclass(state.hwnd, Some(subclass_proc), SUBCLASS_ID);
    }
}

/// Re-shows the window so the shell picks up the tool-window style.
pub(super) fn apply_bar_styles(state: &State) {
    // SAFETY: plain calls on a valid window handle.
    unsafe {
        let _ = ShowWindow(state.hwnd, SW_HIDE);
        let current = GetWindowLongPtrW(state.hwnd, GWL_EXSTYLE) as u32;
        SetWindowLongPtrW(state.hwnd, GWL_EXSTYLE, enforce_bar_style(current) as isize);
        let _ = ShowWindow(state.hwnd, SW_SHOWNOACTIVATE);
    }
}

pub(super) fn move_to(state: &State, rect: Rect) -> windows::core::Result<()> {
    state.placing.set(true);
    // SAFETY: plain call on a valid window handle.
    let result = unsafe {
        SetWindowPos(
            state.hwnd,
            Some(HWND_TOPMOST),
            rect.left,
            rect.top,
            rect.width(),
            rect.height(),
            SWP_NOACTIVATE,
        )
    };
    state.placing.set(false);
    result
}

/// Puts the bar behind a full-screen app in front, or back on top of everything else.
///
/// Also repairs the bar when something else took its always-on-top away.
pub(super) fn refresh_z_order(state: &State) {
    let Ok((monitor, _)) = monitor::primary() else {
        return;
    };
    let full_screen = fullscreen::foreground_is_full_screen(state.hwnd, monitor);
    let changed = state.full_screen.replace(full_screen) != full_screen;
    if changed || (!full_screen && !is_topmost(state.hwnd)) {
        set_topmost(state.hwnd, !full_screen);
    }
}

fn is_topmost(hwnd: HWND) -> bool {
    // SAFETY: plain call on a valid window handle.
    let ex_style = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) } as u32;
    ex_style & WS_EX_TOPMOST.0 != 0
}

fn set_topmost(hwnd: HWND, topmost: bool) {
    let insert_after = if topmost { HWND_TOPMOST } else { HWND_BOTTOM };
    // SAFETY: plain call on a valid window handle.
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            Some(insert_after),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }
}

fn on_shell_notification(state: &State, code: u32) {
    match code {
        ABN_POSCHANGED => {
            let _ = shell::place(state);
        }
        // Only a hint: see `fullscreen` for why the bar checks for itself.
        ABN_FULLSCREENAPP => refresh_z_order(state),
        _ => {}
    }
}

unsafe extern "system" fn subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    ref_data: usize,
) -> LRESULT {
    // SAFETY: `ref_data` is the State registered in `install`, alive until `uninstall`.
    let state = unsafe { &*(ref_data as *const State) };

    if msg == state.callback_msg {
        on_shell_notification(state, wparam.0 as u32);
        return LRESULT(0);
    }

    if msg == state.taskbar_created_msg {
        // Explorer restarted and forgot every app bar: register again.
        state.registered.set(false);
        if shell::register(state).is_ok() {
            let _ = shell::place(state);
        }
    }

    match msg {
        // Immovable: only our own placement may move or resize the bar. And
        // always on top: nobody else may push it down, unless a full-screen
        // app is in front (then the bar put itself at the bottom).
        WM_WINDOWPOSCHANGING if !state.placing.get() => {
            // SAFETY: for this message lParam points to a valid WINDOWPOS.
            let pos = unsafe { &mut *(lparam.0 as *mut WINDOWPOS) };
            pos.flags = pos.flags | SWP_NOMOVE | SWP_NOSIZE;
            let reorders = (pos.flags & SWP_NOZORDER).0 == 0;
            if reorders && !state.full_screen.get() && pos.hwndInsertAfter != HWND_TOPMOST {
                pos.hwndInsertAfter = HWND_TOPMOST;
            }
        }
        // Keep the bar styles even if the toolkit rewrites them.
        WM_STYLECHANGING if wparam.0 as i32 == GWL_EXSTYLE.0 => {
            // SAFETY: for this message lParam points to a valid STYLESTRUCT.
            let styles = unsafe { &mut *(lparam.0 as *mut STYLESTRUCT) };
            styles.styleNew = enforce_bar_style(styles.styleNew);
        }
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_ACTIVATE => shell::notify(state, ABM_ACTIVATE),
        WM_WINDOWPOSCHANGED => shell::notify(state, ABM_WINDOWPOSCHANGED),
        WM_DPICHANGED => {
            // SAFETY: forwarding the original message unchanged.
            let result = unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) };
            let _ = shell::place(state);
            return result;
        }
        WM_NCDESTROY => {
            shell::remove(state);
            uninstall(state);
        }
        _ => {}
    }

    // SAFETY: forwarding the original message unchanged.
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}
