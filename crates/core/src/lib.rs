//! Platform-agnostic core of the top bar.
//!
//! Everything here is pure Rust so it can be unit tested without Windows.
//! Platform code lives in adapter crates that implement the ports defined here.

pub mod bar;
pub mod media;
pub mod metrics;
