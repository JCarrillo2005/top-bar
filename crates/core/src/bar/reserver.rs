use super::{BarSpec, Rect};

/// Port: claims a strip of the screen so that maximized windows never cover the bar.
///
/// Implementations own the window placement: after `reserve` returns, the bar
/// window already sits on the returned rectangle.
pub trait ScreenReserver {
    type Error: std::error::Error;

    /// Reserves space for the bar and returns the final rectangle in physical pixels.
    fn reserve(&mut self, spec: BarSpec) -> Result<Rect, Self::Error>;

    /// Gives the space back to the desktop. Safe to call more than once.
    fn release(&mut self);
}
