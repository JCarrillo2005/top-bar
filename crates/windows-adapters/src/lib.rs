//! Windows adapters for the ports defined in `topbar-core`.
#![cfg(windows)]

mod app_window;
pub mod appbar;
mod gpu;
pub mod media;
pub mod metrics;
mod pdh;
pub mod task_manager;
mod temperature;

pub use appbar::{AppBar, AppBarError};
pub use media::WindowsMedia;
pub use metrics::WindowsMetrics;
