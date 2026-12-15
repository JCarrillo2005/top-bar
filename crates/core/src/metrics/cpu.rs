/// Cumulative CPU time counters, summed over all cores, in any consistent unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CpuTimes {
    pub idle: u64,
    pub busy: u64,
}

/// Busy fraction between two readings, in `0.0..=1.0`.
///
/// Returns `0.0` when no time elapsed or a counter went backwards
/// (which happens if the provider is reset), instead of a bogus spike.
pub fn cpu_usage(previous: CpuTimes, current: CpuTimes) -> f32 {
    let (Some(idle), Some(busy)) = (
        current.idle.checked_sub(previous.idle),
        current.busy.checked_sub(previous.busy),
    ) else {
        return 0.0;
    };

    let total = idle + busy;
    if total == 0 {
        return 0.0;
    }
    (busy as f64 / total as f64) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn times(idle: u64, busy: u64) -> CpuTimes {
        CpuTimes { idle, busy }
    }

    #[test]
    fn usage_is_busy_share_of_elapsed_time() {
        let usage = cpu_usage(times(1_000, 500), times(1_750, 750));

        assert_eq!(usage, 0.25);
    }

    #[test]
    fn fully_idle_and_fully_busy_are_bounds() {
        assert_eq!(cpu_usage(times(0, 0), times(100, 0)), 0.0);
        assert_eq!(cpu_usage(times(0, 0), times(0, 100)), 1.0);
    }

    #[test]
    fn no_elapsed_time_reports_zero() {
        assert_eq!(cpu_usage(times(10, 10), times(10, 10)), 0.0);
    }

    #[test]
    fn counters_going_backwards_report_zero() {
        assert_eq!(cpu_usage(times(500, 500), times(100, 900)), 0.0);
    }
}
