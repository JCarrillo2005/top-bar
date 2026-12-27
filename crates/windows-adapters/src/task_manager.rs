//! Opens Task Manager.

use windows::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{HSTRING, PCWSTR, w};

/// Starts Task Manager, or brings it to the front if it is already open.
/// Returns `false` when Windows refused to start it.
///
/// It goes through the shell because Task Manager asks for elevation, which
/// `CreateProcess` cannot grant. It opens on the start page set in its own settings.
pub fn open() -> bool {
    let Some(path) = path() else { return false };
    // SAFETY: every string argument outlives the call.
    let result = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            &path,
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    // ShellExecute reports success as any value above 32.
    result.0 as usize > 32
}

/// The full path, so a `taskmgr.exe` elsewhere in the search path never runs instead.
fn path() -> Option<HSTRING> {
    let mut buffer = [0u16; 260];
    // SAFETY: the buffer is valid for the call.
    let len = unsafe { GetSystemDirectoryW(Some(&mut buffer)) } as usize;
    let directory = buffer.get(..len).filter(|directory| !directory.is_empty())?;
    Some(HSTRING::from(format!(r"{}\Taskmgr.exe", String::from_utf16_lossy(directory))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn task_manager_is_where_we_look_for_it() {
        let path = path().expect("Windows has a system directory").to_string();

        assert!(std::path::Path::new(&path).is_file(), "{path}");
    }
}
