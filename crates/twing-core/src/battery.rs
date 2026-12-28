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
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Battery {
    pub percent: u8,
    pub status: ChargeStatus,
    pub power_mw: Option<u32>,
    pub energy_now_mwh: u32,
    pub energy_full_mwh: u32,
    pub energy_design_mwh: u32,
    pub cycles: Option<u32>,
}

impl Battery {
    /// Measured capacity relative to design. New batteries can exceed 100%.
    pub fn health_percent(&self) -> Option<u32> {
        if self.energy_design_mwh == 0 {
            return None;
        }
        let rounded = (u64::from(self.energy_full_mwh) * 100
            + u64::from(self.energy_design_mwh) / 2)
            / u64::from(self.energy_design_mwh);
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

    fn battery(full: u32, design: u32) -> Battery {
        Battery {
            percent: 64,
            status: ChargeStatus::Discharging,
            power_mw: None,
            energy_now_mwh: 0,
            energy_full_mwh: full,
            energy_design_mwh: design,
            cycles: None,
        }
    }

    #[test]
    fn bat_013_health_can_exceed_100_percent() {
        assert_eq!(battery(71_934, 68_224).health_percent(), Some(105));
    }

    #[test]
    fn health_is_unknown_without_design_capacity() {
        assert_eq!(battery(71_934, 0).health_percent(), None);
    }

    #[test]
    fn level_rejects_values_above_100() {
        assert_eq!(ChargeLevel::new(101), None);
        assert_eq!(ChargeLevel::new(100), Some(ChargeLevel::FULL));
    }
}
