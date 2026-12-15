/// Physical memory in bytes. `used` is what Task Manager calls "In use".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MemoryUsage {
    pub used: u64,
    pub total: u64,
}

impl MemoryUsage {
    /// Used share of physical memory, in `0.0..=1.0`.
    pub fn fraction(&self) -> f32 {
        if self.total == 0 {
            return 0.0;
        }
        (self.used.min(self.total) as f64 / self.total as f64) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fraction_is_used_over_total() {
        let memory = MemoryUsage { used: 4, total: 16 };

        assert_eq!(memory.fraction(), 0.25);
    }

    #[test]
    fn unknown_total_reports_zero() {
        assert_eq!(MemoryUsage { used: 4, total: 0 }.fraction(), 0.0);
    }

    #[test]
    fn fraction_never_exceeds_one() {
        assert_eq!(MemoryUsage { used: 20, total: 16 }.fraction(), 1.0);
    }
}
