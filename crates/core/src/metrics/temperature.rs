use std::collections::HashMap;

use super::Level;

/// A believable hardware temperature. Broken sensors report values such as
/// 0 K, 0 °C or 255 °C; those never become a `Temperature`.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct Temperature(f32);

impl Temperature {
    const MIN: f32 = 1.0;
    const MAX: f32 = 125.0;
    const HIGH: f32 = 80.0;
    const CRITICAL: f32 = 90.0;

    pub fn from_celsius(celsius: f32) -> Option<Self> {
        (Self::MIN..=Self::MAX).contains(&celsius).then_some(Self(celsius))
    }

    pub fn celsius(self) -> f32 {
        self.0
    }

    pub fn level(self) -> Level {
        if self.0 >= Self::CRITICAL {
            Level::Critical
        } else if self.0 >= Self::HIGH {
            Level::High
        } else {
            Level::Normal
        }
    }
}

/// Picks the temperature to show out of the firmware's thermal zones.
///
/// Some firmware declares zones that always report the same made-up value, so a
/// zone only counts once it has been seen changing. Of those, the hottest wins.
#[derive(Debug, Default)]
pub struct ThermalZones {
    zones: HashMap<String, Zone>,
}

#[derive(Debug)]
struct Zone {
    first: Temperature,
    live: bool,
}

impl ThermalZones {
    /// Takes one reading per zone; `None` while no zone has proved to be live.
    pub fn hottest<'a>(
        &mut self,
        readings: impl IntoIterator<Item = (&'a str, Option<Temperature>)>,
    ) -> Option<Temperature> {
        readings
            .into_iter()
            .filter_map(|(name, reading)| Some((name, reading?)))
            .filter(|&(name, reading)| self.is_live(name, reading))
            .map(|(_, reading)| reading)
            .max_by(|a, b| a.0.total_cmp(&b.0))
    }

    fn is_live(&mut self, name: &str, reading: Temperature) -> bool {
        if let Some(zone) = self.zones.get_mut(name) {
            zone.live |= zone.first != reading;
            return zone.live;
        }
        let zone = Zone {
            first: reading,
            live: false,
        };
        self.zones.insert(name.to_owned(), zone);
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn celsius(value: f32) -> Option<Temperature> {
        Temperature::from_celsius(value)
    }

    #[test]
    fn broken_sensor_values_are_rejected() {
        for value in [-273.15, 0.0, 255.0, f32::NAN, f32::INFINITY] {
            assert_eq!(celsius(value), None);
        }
        assert_eq!(celsius(57.0).map(Temperature::celsius), Some(57.0));
    }

    #[test]
    fn thresholds_are_inclusive() {
        let level = |value| celsius(value).map(Temperature::level);

        assert_eq!(level(79.9), Some(Level::Normal));
        assert_eq!(level(80.0), Some(Level::High));
        assert_eq!(level(89.9), Some(Level::High));
        assert_eq!(level(90.0), Some(Level::Critical));
    }

    #[test]
    fn a_zone_that_never_changes_is_not_shown() {
        let mut zones = ThermalZones::default();

        for _ in 0..10 {
            assert_eq!(zones.hottest([("fake", celsius(27.8))]), None);
        }
    }

    #[test]
    fn a_zone_counts_from_its_first_change_on() {
        let mut zones = ThermalZones::default();

        assert_eq!(zones.hottest([("cpu", celsius(50.0))]), None);
        assert_eq!(zones.hottest([("cpu", celsius(51.0))]), celsius(51.0));
        assert_eq!(zones.hottest([("cpu", celsius(50.0))]), celsius(50.0));
    }

    #[test]
    fn hottest_live_zone_wins_over_a_hotter_fake_one() {
        let mut zones = ThermalZones::default();
        zones.hottest([("cpu", celsius(50.0)), ("board", celsius(40.0)), ("fake", celsius(99.0))]);

        let shown = zones.hottest([("cpu", celsius(55.0)), ("board", celsius(41.0)), ("fake", celsius(99.0))]);

        assert_eq!(shown, celsius(55.0));
    }

    #[test]
    fn a_broken_reading_does_not_make_a_zone_live() {
        let mut zones = ThermalZones::default();
        zones.hottest([("fake", None)]);

        assert_eq!(zones.hottest([("fake", celsius(27.8))]), None);
        assert_eq!(zones.hottest([("fake", None)]), None);
        assert_eq!(zones.hottest([("fake", celsius(27.8))]), None);
    }
}
