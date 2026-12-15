/// How worrying a usage fraction is. Drives the color of a metric.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Normal,
    High,
    Critical,
}

impl Level {
    const HIGH: f32 = 0.70;
    const CRITICAL: f32 = 0.90;

    pub fn from_fraction(fraction: f32) -> Self {
        if fraction >= Self::CRITICAL {
            Self::Critical
        } else if fraction >= Self::HIGH {
            Self::High
        } else {
            Self::Normal
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thresholds_are_inclusive() {
        assert_eq!(Level::from_fraction(0.0), Level::Normal);
        assert_eq!(Level::from_fraction(0.69), Level::Normal);
        assert_eq!(Level::from_fraction(0.70), Level::High);
        assert_eq!(Level::from_fraction(0.89), Level::High);
        assert_eq!(Level::from_fraction(0.90), Level::Critical);
        assert_eq!(Level::from_fraction(1.0), Level::Critical);
    }
}
