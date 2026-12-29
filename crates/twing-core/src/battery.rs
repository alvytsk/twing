use std::fmt;

/// A charge limit level in percent. Whether hardware accepts it is decided by
/// [`ChargeLimit::supported`], not by this type.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ChargeLevel(u8);

impl ChargeLevel {
    pub const FULL: Self = Self(100);

    /// Returns `None` above 100%.
    pub const fn new(percent: u8) -> Option<Self> {
        if percent <= 100 {
            Some(Self(percent))
        } else {
            None
        }
    }

    pub const fn percent(self) -> u8 {
        self.0
    }

    pub fn is_full(self) -> bool {
        self == Self::FULL
    }
}

impl fmt::Display for ChargeLevel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}%", self.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChargeStatus {
    Charging,
    Discharging,
    NotCharging,
    Full,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PowerSource {
    Ac,
    Battery,
}

/// Battery readings in whole units. `None` means the hardware reports no data.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Battery {
    pub percent: Option<u8>,
    pub status: Option<ChargeStatus>,
    pub power_mw: Option<u32>,
    pub energy_now_mwh: Option<u32>,
    pub energy_full_mwh: Option<u32>,
    pub energy_design_mwh: Option<u32>,
    pub cycles: Option<u32>,
}

impl Battery {
    /// Measured capacity relative to design. New batteries can exceed 100%.
    pub fn health_percent(&self) -> Option<u32> {
        let full = u64::from(self.energy_full_mwh?);
        let design = u64::from(self.energy_design_mwh.filter(|design| *design != 0)?);
        let rounded = (full * 100 + design / 2) / design;
        u32::try_from(rounded).ok()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChargeLimit {
    pub current: ChargeLevel,
    pub supported: Vec<ChargeLevel>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn battery(full: u32, design: Option<u32>) -> Battery {
        Battery {
            energy_full_mwh: Some(full),
            energy_design_mwh: design,
            ..Battery::default()
        }
    }

    #[test]
    fn bat_013_health_can_exceed_100_percent() {
        assert_eq!(battery(71_934, Some(68_224)).health_percent(), Some(105));
    }

    #[test]
    fn health_is_unknown_without_design_capacity() {
        assert_eq!(battery(71_934, Some(0)).health_percent(), None);
        assert_eq!(battery(71_934, None).health_percent(), None);
    }

    #[test]
    fn level_rejects_values_above_100() {
        assert_eq!(ChargeLevel::new(101), None);
        assert_eq!(ChargeLevel::new(100), Some(ChargeLevel::FULL));
    }
}
