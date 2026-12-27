//! Turns domain state into display text. Pure functions, computed during render.

use tweakwing_core::{
    Availability, Battery, Capability, ChargeLevel, ChargeStatus, Command, Feature, PolicyState,
    PowerSource, Snapshot, TopUpPhase,
};

use crate::{components::Tone, store::FailedOperation};

pub const NOT_AVAILABLE: &str = "Not available";

pub fn power_source(source: PowerSource) -> &'static str {
    match source {
        PowerSource::Ac => "Power adapter",
        PowerSource::Battery => "Battery",
    }
}

pub fn status(snapshot: &Snapshot) -> (String, Tone) {
    let limit = snapshot.charge_limit.current;
    match snapshot.battery.status {
        ChargeStatus::Charging => (format!("Charging to {limit}"), Tone::Ok),
        ChargeStatus::Discharging => ("Discharging".into(), Tone::Neutral),
        ChargeStatus::NotCharging => ("Plugged in, not charging".into(), Tone::Neutral),
        ChargeStatus::Full => ("Fully charged".into(), Tone::Ok),
    }
}

pub fn power(battery: &Battery) -> String {
    battery
        .power_mw
        .map_or(NOT_AVAILABLE.into(), |mw| tenths(mw, "W"))
}

pub fn energy(mwh: u32) -> String {
    tenths(mwh, "Wh")
}

fn tenths(milli: u32, unit: &str) -> String {
    let tenths = (milli + 50) / 100;
    format!("{}.{} {unit}", tenths / 10, tenths % 10)
}

pub fn health(battery: &Battery) -> String {
    battery
        .health_percent()
        .map_or(NOT_AVAILABLE.into(), |percent| {
            format!("{percent}% of design")
        })
}

pub fn cycles(battery: &Battery) -> String {
    battery
        .cycles
        .map_or(NOT_AVAILABLE.into(), |cycles| cycles.to_string())
}

pub fn full_charge(policy: &PolicyState) -> String {
    match policy {
        PolicyState::Limited => "Off".into(),
        PolicyState::TopUp {
            restore,
            phase: TopUpPhase::Active,
        } => format!("On, returns to {restore} after unplugging"),
        PolicyState::TopUp {
            restore,
            phase: TopUpPhase::WaitingForAc,
        } => format!("Waiting for the power adapter, then returns to {restore}"),
        PolicyState::Restoring { target } => format!("Restoring the {target} limit"),
        PolicyState::RestoreFailed { target, .. } => {
            format!("The {target} limit was not restored")
        }
    }
}

pub fn failure(failure: &FailedOperation) -> String {
    let action = match failure.command {
        Command::SetLimit(level) => format!("set the limit to {level}"),
        Command::StartTopUp => "start the full charge".into(),
        Command::CancelTopUp | Command::RetryRestore => "restore the limit".into(),
    };
    format!("Could not {action}: {}", failure.error)
}

pub fn feature(feature: Feature) -> &'static str {
    match feature {
        Feature::ChargeLimit => "Charge limit",
        Feature::CycleCount => "Cycle count",
        Feature::FanSpeed => "Fan speed",
    }
}

pub fn unsupported(snapshot: &Snapshot) -> impl Iterator<Item = (&'static str, String)> {
    snapshot
        .capabilities
        .iter()
        .filter_map(|capability| match &capability.availability {
            Availability::Unsupported { reason } => {
                Some((feature(capability.feature), reason.to_string()))
            }
            Availability::ReadWrite | Availability::ReadOnly => None,
        })
}

pub fn capability(snapshot: &Snapshot, feature: Feature) -> Option<&Capability> {
    snapshot
        .capabilities
        .iter()
        .find(|capability| capability.feature == feature)
}

pub fn level_index(snapshot: &Snapshot, level: ChargeLevel) -> Option<usize> {
    snapshot
        .charge_limit
        .supported
        .iter()
        .position(|supported| *supported == level)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tweakwing_core::Simulator;

    #[test]
    fn ui_009_missing_values_are_not_zero() {
        let mut battery = Simulator::default().snapshot().battery.clone();
        battery.power_mw = None;
        battery.energy_design_mwh = 0;
        assert_eq!(power(&battery), NOT_AVAILABLE);
        assert_eq!(health(&battery), NOT_AVAILABLE);
        assert_eq!(cycles(&battery), NOT_AVAILABLE);
    }

    #[test]
    fn values_are_rounded_to_tenths() {
        assert_eq!(energy(71_934), "71.9 Wh");
        assert_eq!(energy(71_950), "72.0 Wh");
    }
}
