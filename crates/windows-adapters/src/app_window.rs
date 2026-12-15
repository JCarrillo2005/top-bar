//! Brings a media app's window to the front, from the app id its media session reports.
//!
//! A session only names its app, by AppUserModelID: `Spotify.exe`, `Chrome`,
//! `MSEdge`, or `Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic` for a
//! packaged app. So the window is found by comparing that id with each window's
//! own app id first, then with its process's exe name. Packaged apps with no
//! visible window are activated through the shell instead.

use std::cell::Cell;

use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
use windows::Win32::System::Com::StructuredStorage::{PropVariantClear, PropVariantToBSTR};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GW_OWNER, GWL_EXSTYLE, GetWindow, GetWindowLongPtrW, GetWindowThreadProcessId, IsIconic,
    IsWindowVisible, SW_RESTORE, SW_SHOWNORMAL, SetForegroundWindow, ShowWindow, WS_EX_TOOLWINDOW,
};
use windows::core::{BOOL, HSTRING, PCWSTR, PWSTR, w};

/// Brings `app_id`'s window to the front. Returns `false` when no window was found.
///
/// Call it from the thread that received the click: Windows only lets the
/// process that got the last input hand the foreground to another window.
pub fn focus(app_id: &str) -> bool {
    if let Some(window) = find_window(app_id) {
        activate(window);
        return true;
    }
    is_packaged(app_id) && activate_packaged(app_id)
}

/// How well a window matches the app id a media session reported.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Match {
    /// The window carries the same app id: the best evidence there is.
    AppId,
    /// The window's process exe has the app id's name (`Spotify.exe`, `chrome.exe` for `Chrome`).
    Exe,
    None,
}

fn window_match(app_id: &str, window_app_id: Option<&str>, exe: Option<&str>) -> Match {
    if window_app_id.is_some_and(|id| id.eq_ignore_ascii_case(app_id)) {
        Match::AppId
    } else if exe.is_some_and(|exe| exe_matches(app_id, exe)) {
        Match::Exe
    } else {
        Match::None
    }
}

fn exe_matches(app_id: &str, exe: &str) -> bool {
    let stem = exe
        .len()
        .checked_sub(".exe".len())
        .filter(|&cut| exe.get(cut..).is_some_and(|ext| ext.eq_ignore_ascii_case(".exe")))
        .and_then(|cut| exe.get(..cut))
        .unwrap_or(exe);
    app_id.eq_ignore_ascii_case(exe) || app_id.eq_ignore_ascii_case(stem)
}

/// Packaged (Store) app ids are `PackageFamilyName!AppId`.
fn is_packaged(app_id: &str) -> bool {
    app_id.contains('!')
}

struct Search<'a> {
    app_id: &'a str,
    by_app_id: Option<HWND>,
    by_exe: Option<HWND>,
}

/// Windows are enumerated front to back, so the first match is the one used last.
fn find_window(app_id: &str) -> Option<HWND> {
    ensure_com();
    let mut search = Search {
        app_id,
        by_app_id: None,
        by_exe: None,
    };
    // SAFETY: `visit` only runs during this call, while `search` is alive.
    let _ = unsafe { EnumWindows(Some(visit), LPARAM(&raw mut search as isize)) };
    search.by_app_id.or(search.by_exe)
}

unsafe extern "system" fn visit(window: HWND, data: LPARAM) -> BOOL {
    // SAFETY: `data` is the `Search` that `find_window` passed in.
    let search = unsafe { &mut *(data.0 as *mut Search<'_>) };
    if search.by_app_id.is_none() && is_app_window(window) {
        match window_match(search.app_id, window_app_id(window).as_deref(), process_exe(window).as_deref()) {
            Match::AppId => search.by_app_id = Some(window),
            Match::Exe if search.by_exe.is_none() => search.by_exe = Some(window),
            _ => {}
        }
    }
    true.into()
}

/// A window the user would call "the app": visible, top-level, not a tool palette,
/// and not cloaked (suspended Store apps leave invisible cloaked frames around).
fn is_app_window(window: HWND) -> bool {
    // SAFETY: plain queries on a window handle; a stale handle just fails them.
    unsafe {
        if !IsWindowVisible(window).as_bool() {
            return false;
        }
        if GetWindow(window, GW_OWNER).is_ok_and(|owner| !owner.is_invalid()) {
            return false;
        }
        if GetWindowLongPtrW(window, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0 {
            return false;
        }
        let mut cloaked = 0u32;
        let cloak_known = DwmGetWindowAttribute(
            window,
            DWMWA_CLOAKED,
            (&raw mut cloaked).cast(),
            size_of::<u32>() as u32,
        )
        .is_ok();
        !(cloak_known && cloaked != 0)
    }
}

/// The app id a window declares for taskbar grouping; browsers set one per window.
fn window_app_id(window: HWND) -> Option<String> {
    // SAFETY: the property store and PROPVARIANT are owned here and released before returning.
    unsafe {
        let store: IPropertyStore = SHGetPropertyStoreForWindow(window).ok()?;
        let mut value = store.GetValue(&PKEY_AppUserModel_ID).ok()?;
        let id = PropVariantToBSTR(&value).ok().map(|id| id.to_string());
        let _ = PropVariantClear(&mut value);
        id.filter(|id| !id.is_empty())
    }
}

/// File name of the exe that owns `window`, e.g. `Spotify.exe`.
fn process_exe(window: HWND) -> Option<String> {
    let mut pid = 0;
    // SAFETY: `pid` is a valid out-parameter.
    unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
    if pid == 0 {
        return None;
    }

    // SAFETY: the handle is closed below; the buffer outlives the call.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut path = [0u16; 1024];
        let mut len = path.len() as u32;
        let read = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut len);
        let _ = CloseHandle(process);
        read.ok()?;

        let path = String::from_utf16_lossy(&path[..len as usize]);
        path.rsplit('\\').next().map(str::to_owned)
    }
}

fn activate(window: HWND) {
    // SAFETY: plain window calls; failures only mean the window stays where it is.
    unsafe {
        if IsIconic(window).as_bool() {
            let _ = ShowWindow(window, SW_RESTORE);
        }
        let _ = SetForegroundWindow(window);
    }
}

fn activate_packaged(app_id: &str) -> bool {
    let target = HSTRING::from(format!(r"shell:AppsFolder\{app_id}"));
    // SAFETY: every string argument outlives the call.
    let result = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            &target,
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    // ShellExecute reports success as any value above 32.
    result.0 as usize > 32
}

/// The shell property APIs need COM on the calling thread. Joins whatever
/// apartment the UI thread already has and never leaves it.
fn ensure_com() {
    thread_local!(static READY: Cell<bool> = const { Cell::new(false) });
    READY.with(|ready| {
        if !ready.replace(true) {
            // SAFETY: no reserved pointer; an already-initialized thread just reports so.
            let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_app_id_is_the_strongest_match() {
        assert_eq!(window_match("Chrome", Some("chrome"), Some("chrome.exe")), Match::AppId);
    }

    #[test]
    fn exe_name_with_extension_matches() {
        assert_eq!(window_match("Spotify.exe", None, Some("Spotify.exe")), Match::Exe);
    }

    #[test]
    fn exe_name_without_extension_matches() {
        assert_eq!(window_match("MSEdge", None, Some("msedge.exe")), Match::Exe);
    }

    #[test]
    fn unrelated_windows_do_not_match() {
        assert_eq!(window_match("Spotify.exe", Some("Chrome"), Some("chrome.exe")), Match::None);
        assert_eq!(window_match("Spotify.exe", None, None), Match::None);
    }

    #[test]
    fn short_or_unicode_exe_names_do_not_panic() {
        assert!(!exe_matches("Spotify.exe", "a"));
        assert!(!exe_matches("Spotify.exe", "ñandú.exe"));
        assert!(exe_matches("ñandú", "ñandú.exe"));
    }

    #[test]
    fn store_app_ids_are_packaged() {
        assert!(is_packaged("Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic"));
        assert!(!is_packaged("Spotify.exe"));
    }
}
