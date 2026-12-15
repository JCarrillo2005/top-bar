//! Windows adapters for the ports defined in `topbar-core`.
#![cfg(windows)]

pub mod appbar;

pub use appbar::{AppBar, AppBarError};
