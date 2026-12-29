//! Turns domain state into display text. Pure functions, computed during render.

use twing_core::{
    Availability, Battery, Capability, ChargeLevel, ChargeStatus, Command, Feature, OpError,
    PolicyState, PowerSource, Snapshot, TopUpPhase,
};

use crate::{components::Tone, store::FailedOperation};

pub const NOT_AVAILABLE: &str = "Not available";

pub fn power_source(source: Option<PowerSource>) -> &'static str {
    match source {
        Some(PowerSource::Ac) => "Power adapter",
        Some(PowerSource::Battery) => "Battery",
        None => NOT_AVAILABLE,
    }
}

pub fn status(snapshot: &Snapshot) -> (String, Tone) {
    match (snapshot.battery.status, snapshot.limit()) {
        (Some(ChargeStatus::Charging), Some(limit)) => (format!("Charging to {limit}"), Tone::Ok),
        (Some(ChargeStatus::Charging), None) => ("Charging".into(), Tone::Ok),
        (Some(ChargeStatus::Discharging), _) => ("Discharging".into(), Tone::Neutral),
        (Some(ChargeStatus::NotCharging), _) => ("Plugged in, not charging".into(), Tone::Neutral),
        (Some(ChargeStatus::Full), _) => ("Fully charged".into(), Tone::Ok),
        // The charge next to it says so already if nothing is known.
        (None, _) if snapshot.battery.percent.is_none() => (String::new(), Tone::Neutral),
        (None, _) => ("Status unknown".into(), Tone::Neutral),
    }
}

pub fn percent(battery: &Battery) -> String {
    or_not_available(battery.percent.map(|percent| format!("{percent}%")))
}

pub fn limit(snapshot: &Snapshot) -> String {
    or_not_available(snapshot.limit().map(|limit| limit.to_string()))
}

fn or_not_available(text: Option<String>) -> String {
    text.unwrap_or_else(|| NOT_AVAILABLE.into())
}

pub fn power(battery: &Battery) -> String {
    or_not_available(battery.power_mw.map(|mw| tenths(mw, "W")))
}

pub fn energy(mwh: Option<u32>) -> String {
    or_not_available(mwh.map(|mwh| tenths(mwh, "Wh")))
}

fn tenths(milli: u32, unit: &str) -> String {
    let tenths = (milli + 50) / 100;
    format!("{}.{} {unit}", tenths / 10, tenths % 10)
}

pub fn health(battery: &Battery) -> String {
    or_not_available(
        battery
            .health_percent()
            .map(|percent| format!("{percent}% of design")),
    )
}

pub fn cycles(battery: &Battery) -> String {
    or_not_available(battery.cycles.map(|cycles| cycles.to_string()))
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
    if failure.error == OpError::NoAnswer {
        return format!("Tried to {action}: {}", failure.error);
    }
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
    let charge = snapshot.charge.as_ref().ok()?;
    charge
        .limit
        .supported
        .iter()
        .position(|supported| *supported == level)
}

#[cfg(test)]
mod tests {
    use super::*;
    use twing_core::Simulator;

    #[test]
    fn ui_009_missing_values_are_not_zero() {
        let battery = Battery::default();
        assert_eq!(percent(&battery), NOT_AVAILABLE);
        assert_eq!(energy(battery.energy_now_mwh), NOT_AVAILABLE);
        assert_eq!(power_source(None), NOT_AVAILABLE);
        assert_eq!(power(&battery), NOT_AVAILABLE);
        assert_eq!(health(&battery), NOT_AVAILABLE);
        assert_eq!(cycles(&battery), NOT_AVAILABLE);
    }

    #[test]
    fn app_003_missing_parts_of_the_snapshot() {
        let mut snapshot = Simulator::default().snapshot().clone();
        assert_eq!(status(&snapshot).0, "Charging to 80%");
        snapshot.charge = Err("twingd is not running".into());
        assert_eq!(limit(&snapshot), NOT_AVAILABLE);
        assert_eq!(status(&snapshot).0, "Charging");
        snapshot.battery.status = None;
        assert_eq!(status(&snapshot).0, "Status unknown");
    }

    #[test]
    fn app_004_an_unknown_result_is_not_a_failure() {
        let failed = FailedOperation {
            command: Command::StartTopUp,
            error: OpError::NoAnswer,
        };
        assert_eq!(
            failure(&failed),
            "Tried to start the full charge: twingd did not answer, so the result is unknown"
        );
    }

    #[test]
    fn values_are_rounded_to_tenths() {
        assert_eq!(energy(Some(71_934)), "71.9 Wh");
        assert_eq!(energy(Some(71_950)), "72.0 Wh");
    }
}
