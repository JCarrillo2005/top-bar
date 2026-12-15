//! The bar itself: where it lives on screen and how it claims that space.

mod geometry;
mod reserver;

pub use geometry::{BASE_DPI, BarSpec, Rect, settle_below_shell_offset, top_strip};
pub use reserver::ScreenReserver;
