//! Windows adapters for the ports defined in `topbar-core`.
#![cfg(windows)]

pub mod appbar;
pub mod metrics;

pub use appbar::{AppBar, AppBarError};
pub use metrics::WindowsMetrics;
