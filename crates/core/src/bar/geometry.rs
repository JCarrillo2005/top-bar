/// DPI that corresponds to a 100% scale factor on Windows.
pub const BASE_DPI: u32 = 96;

/// Rectangle in physical screen pixels. `right` and `bottom` are exclusive.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    pub fn width(&self) -> i32 {
        self.right - self.left
    }

    pub fn height(&self) -> i32 {
        self.bottom - self.top
    }

    /// Whether this rectangle reaches every edge of `other`, as a full-screen
    /// window does with its monitor.
    pub fn covers(&self, other: Rect) -> bool {
        self.left <= other.left
            && self.top <= other.top
            && self.right >= other.right
            && self.bottom >= other.bottom
    }
}

/// What the bar asks for, in device-independent pixels (100% scale).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BarSpec {
    pub height: u32,
}

impl BarSpec {
    /// Height in physical pixels for a monitor with the given DPI, rounded to nearest.
    pub fn height_px(&self, dpi: u32) -> i32 {
        let scaled = (self.height * dpi + BASE_DPI / 2) / BASE_DPI;
        scaled as i32
    }
}

/// Full-width strip anchored to the top edge of `monitor`.
pub fn top_strip(monitor: Rect, height_px: i32) -> Rect {
    Rect {
        bottom: monitor.top + height_px,
        ..monitor
    }
}

/// The shell may push a proposed top bar down (for example when another top bar
/// already exists). Keep its adjusted top edge and re-apply our own height.
pub fn settle_below_shell_offset(adjusted_by_shell: Rect, height_px: i32) -> Rect {
    Rect {
        bottom: adjusted_by_shell.top + height_px,
        ..adjusted_by_shell
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPEC: BarSpec = BarSpec { height: 32 };

    const MONITOR: Rect = Rect {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1080,
    };

    #[test]
    fn full_screen_window_covers_its_monitor() {
        assert!(MONITOR.covers(MONITOR));
        // Exclusive full-screen and some borderless games overshoot the edges.
        let overshoot = Rect {
            left: -8,
            top: -8,
            right: 1928,
            bottom: 1088,
        };
        assert!(overshoot.covers(MONITOR));
    }

    #[test]
    fn maximized_window_below_the_bar_does_not_cover_the_monitor() {
        // Maximized windows stop at the work area, under the bar.
        let maximized = Rect {
            left: -8,
            top: 32,
            right: 1928,
            bottom: 1040,
        };
        assert!(!maximized.covers(MONITOR));
    }

    #[test]
    fn window_on_another_monitor_does_not_cover_this_one() {
        let right_monitor = Rect {
            left: 1920,
            top: 0,
            right: 3840,
            bottom: 1080,
        };
        assert!(!right_monitor.covers(MONITOR));
    }

    #[test]
    fn height_scales_with_common_windows_dpis() {
        assert_eq!(SPEC.height_px(96), 32); // 100%
        assert_eq!(SPEC.height_px(120), 40); // 125%
        assert_eq!(SPEC.height_px(144), 48); // 150%
        assert_eq!(SPEC.height_px(168), 56); // 175%
        assert_eq!(SPEC.height_px(192), 64); // 200%
    }

    #[test]
    fn height_rounds_to_nearest_pixel() {
        // 30 * 1.25 = 37.5 -> 38
        assert_eq!(BarSpec { height: 30 }.height_px(120), 38);
    }

    #[test]
    fn top_strip_spans_the_whole_monitor_width() {
        let monitor = Rect {
            left: 0,
            top: 0,
            right: 2560,
            bottom: 1440,
        };

        let strip = top_strip(monitor, 48);

        assert_eq!(
            strip,
            Rect {
                left: 0,
                top: 0,
                right: 2560,
                bottom: 48
            }
        );
    }

    #[test]
    fn top_strip_respects_negative_monitor_origin() {
        // Secondary monitor placed to the left of and above the primary one.
        let monitor = Rect {
            left: -1920,
            top: -200,
            right: 0,
            bottom: 880,
        };

        let strip = top_strip(monitor, 32);

        assert_eq!(
            strip,
            Rect {
                left: -1920,
                top: -200,
                right: 0,
                bottom: -168
            }
        );
        assert_eq!(strip.width(), 1920);
        assert_eq!(strip.height(), 32);
    }

    #[test]
    fn settle_keeps_shell_offset_and_restores_height() {
        // The shell moved us below an existing 40px bar and squashed our height.
        let adjusted = Rect {
            left: 0,
            top: 40,
            right: 1920,
            bottom: 48,
        };

        let settled = settle_below_shell_offset(adjusted, 32);

        assert_eq!(
            settled,
            Rect {
                left: 0,
                top: 40,
                right: 1920,
                bottom: 72
            }
        );
    }
}
