//! Windows adapters for the ports defined in `topbar-core`.
#![cfg(windows)]

pub mod appbar;
mod gpu;
pub mod media;
pub mod metrics;

pub use appbar::{AppBar, AppBarError};
pub use media::WindowsMedia;
pub use metrics::WindowsMetrics;
