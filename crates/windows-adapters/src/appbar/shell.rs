//! Thin wrappers over `SHAppBarMessage`.

use std::mem::size_of;

use topbar_core::bar::{Rect, settle_below_shell_offset, top_strip};
use windows::Win32::UI::Shell::{
    ABE_TOP, ABM_NEW, ABM_QUERYPOS, ABM_REMOVE, ABM_SETPOS, APPBARDATA, SHAppBarMessage,
};

use super::monitor::{self, from_win, to_win};
use super::{AppBarError, State, window};

fn data(state: &State) -> APPBARDATA {
    APPBARDATA {
        cbSize: size_of::<APPBARDATA>() as u32,
        hWnd: state.hwnd,
        uCallbackMessage: state.callback_msg,
        ..Default::default()
    }
}

fn send(message: u32, data: &mut APPBARDATA) -> usize {
    // SAFETY: `data` is a valid, fully initialized APPBARDATA.
    unsafe { SHAppBarMessage(message, data) }
}

pub(super) fn register(state: &State) -> Result<(), AppBarError> {
    if send(ABM_NEW, &mut data(state)) == 0 {
        return Err(AppBarError::Rejected);
    }
    state.registered.set(true);
    Ok(())
}

pub(super) fn remove(state: &State) {
    if state.registered.replace(false) {
        send(ABM_REMOVE, &mut data(state));
    }
}

/// Forwards activation and position changes, as the shell expects from app bars.
pub(super) fn notify(state: &State, message: u32) {
    if state.registered.get() {
        send(message, &mut data(state));
    }
}

/// Negotiates the bar rectangle with the shell and moves the window there.
pub(super) fn place(state: &State) -> Result<Rect, AppBarError> {
    let (monitor, dpi) = monitor::primary()?;
    let height = state.spec.get().height_px(dpi);

    let mut abd = data(state);
    abd.uEdge = ABE_TOP;
    abd.rc = to_win(top_strip(monitor, height));
    send(ABM_QUERYPOS, &mut abd);

    abd.rc = to_win(settle_below_shell_offset(from_win(abd.rc), height));
    send(ABM_SETPOS, &mut abd);

    let rect = from_win(abd.rc);
    state.rect.set(rect);
    window::move_to(state, rect)?;
    Ok(rect)
}
