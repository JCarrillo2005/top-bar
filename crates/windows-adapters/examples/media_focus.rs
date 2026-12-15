//! Prints the current media session and tries to bring its app to the front.
//! Usage: `cargo run -p topbar-windows --example media_focus`
//!
//! Windows may refuse the final step from a console that did not get the last
//! click (the taskbar button flashes instead); a "no window found" line on
//! stderr means the lookup itself failed.

use std::time::Duration;

use topbar_core::media::MediaSource;
use topbar_windows::WindowsMedia;

fn main() {
    let media = WindowsMedia::new();
    media.watch(Box::new(|now_playing| println!("now playing: {now_playing:?}")));
    std::thread::sleep(Duration::from_millis(1500));

    media.focus_source();
    std::thread::sleep(Duration::from_millis(500));
}
