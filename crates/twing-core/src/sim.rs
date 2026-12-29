//! Deterministic simulated laptop, modelled on the Xiaomi Book Pro 14 (TM2424).
//!
//! Time advances in fixed quanta, so results do not depend on how often the
//! host calls [`Simulator::advance`].

use std::time::Duration;

use crate::{
    Availability, BackendEvent, Battery, Capability, ChargeControl, ChargeLevel, ChargeLimit,
    ChargePolicy, ChargeStatus, Command, Effects, Evidence, Feature, OpError, OperationId,
    PowerSource, Snapshot,
};

const QUANTUM_MS: u64 = 100;
const WRITE_QUANTA: u32 = 4;
const UJ_PER_MWH: u64 = 3_600_000;
const FULL_MWH: u32 = 71_934;
const DESIGN_MWH: u32 = 68_224;
const DISCHARGE_MW: u32 = 7_500;
const FAST_CHARGE_MW: u32 = 45_000;
const SLOW_CHARGE_MW: u32 = 20_000;
/// Energy is reported in steps so that snapshots change only when a user could see it.
const ENERGY_STEP_MWH: u32 = 100;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Speed {
    #[default]
    Realtime,
    Fast,
}

impl Speed {
    pub const fn factor(self) -> u32 {
        match self {
            Self::Realtime => 1,
            Self::Fast => 60,
        }
    }
}

/// Simulator controls. Deliberately separate from the product's [`Command`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SimCommand {
    SetAc(bool),
    FailNextWrite(bool),
    SetLimitExternally(ChargeLevel),
    DropLimit,
    SetSpeed(Speed),
}

/// Control panel state. It is not part of the hardware snapshot.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SimStatus {
    pub fail_next_write: bool,
    pub speed: Speed,
}

#[derive(Clone, Copy, Debug)]
struct PendingWrite {
    target: ChargeLevel,
    quanta_left: u32,
}

#[derive(Clone, Debug)]
pub struct Simulator {
    energy_uj: u64,
    on_ac: bool,
    limit: ChargeLevel,
    pending: Option<PendingWrite>,
    status: SimStatus,
    policy: ChargePolicy,
    unused: Duration,
    last: Snapshot,
}

impl Default for Simulator {
    fn default() -> Self {
        Self::new(64, ChargeLevel::new(80).expect("valid level"), true)
    }
}

impl Simulator {
    pub fn new(percent: u8, limit: ChargeLevel, on_ac: bool) -> Self {
        let supported = [40, 50, 60, 70, 80, 100]
            .into_iter()
            .filter_map(ChargeLevel::new)
            .collect();
        let policy = ChargePolicy::new(limit, supported, on_ac);
        let energy_uj = energy_at(percent.min(100));
        let last = Snapshot {
            revision: 0,
            battery: battery(energy_uj, on_ac, limit),
            power_source: power_source(on_ac),
            charge: Ok(charge_control(&policy)),
            capabilities: capabilities(),
        };
        Self {
            energy_uj,
            on_ac,
            limit,
            pending: None,
            status: SimStatus::default(),
            policy,
            unused: Duration::ZERO,
            last,
        }
    }

    pub fn snapshot(&self) -> &Snapshot {
        &self.last
    }

    pub fn status(&self) -> SimStatus {
        self.status
    }

    pub fn is_writing(&self) -> bool {
        self.pending.is_some()
    }

    pub fn command(&mut self, id: OperationId, command: Command) -> Vec<BackendEvent> {
        let effects = self.policy.command(id, command);
        let mut events = Vec::new();
        self.apply(effects, &mut events);
        events
    }

    pub fn control(&mut self, command: SimCommand) -> Vec<BackendEvent> {
        let effects = match command {
            SimCommand::SetAc(on_ac) => {
                self.on_ac = on_ac;
                self.policy.power_source_changed(on_ac)
            }
            SimCommand::SetLimitExternally(level) => self.change_limit_externally(level),
            SimCommand::DropLimit => self.change_limit_externally(ChargeLevel::FULL),
            SimCommand::FailNextWrite(fail) => {
                self.status.fail_next_write = fail;
                Effects::default()
            }
            SimCommand::SetSpeed(speed) => {
                self.status.speed = speed;
                Effects::default()
            }
        };
        let mut events = Vec::new();
        self.apply(effects, &mut events);
        events
    }

    pub fn advance(&mut self, elapsed: Duration) -> Vec<BackendEvent> {
        const QUANTUM: Duration = Duration::from_millis(QUANTUM_MS);
        let mut events = Vec::new();
        self.unused += elapsed;
        while self.unused >= QUANTUM {
            self.unused -= QUANTUM;
            self.step(&mut events);
        }
        events
    }

    /// When `advance` next has work to do. `None` means nothing will change
    /// until the next command, so the host needs no timer.
    pub fn next_wakeup(&self) -> Option<Duration> {
        if let Some(write) = self.pending {
            let due = Duration::from_millis(QUANTUM_MS * u64::from(write.quanta_left));
            return Some(due.saturating_sub(self.unused));
        }
        self.power_mw()?;
        Some(match self.status.speed {
            Speed::Realtime => Duration::from_secs(5),
            Speed::Fast => Duration::from_secs(1),
        })
    }

    fn change_limit_externally(&mut self, level: ChargeLevel) -> Effects {
        self.limit = level;
        self.policy.limit_observed(level)
    }

    fn step(&mut self, events: &mut Vec<BackendEvent>) {
        self.step_battery();
        let mut effects = Effects::default();
        if let Some(write) = &mut self.pending {
            write.quanta_left -= 1;
            if write.quanta_left == 0 {
                let target = write.target;
                self.pending = None;
                let outcome = if std::mem::take(&mut self.status.fail_next_write) {
                    Err(OpError::WriteFailed)
                } else {
                    self.limit = target;
                    Ok(target)
                };
                effects = self.policy.write_finished(outcome);
            }
        }
        self.apply(effects, events);
    }

    fn step_battery(&mut self) {
        let Some(power) = self.power_mw() else {
            return;
        };
        let delta = u64::from(power) * QUANTUM_MS * u64::from(self.status.speed.factor());
        self.energy_uj = if self.on_ac {
            (self.energy_uj + delta).min(energy_at(self.limit.percent()))
        } else {
            self.energy_uj.saturating_sub(delta)
        };
    }

    /// Power flowing in or out of the battery; `None` when energy is constant.
    fn power_mw(&self) -> Option<u32> {
        match status(self.energy_uj, self.on_ac, self.limit) {
            ChargeStatus::Discharging if self.energy_uj > 0 => Some(DISCHARGE_MW),
            ChargeStatus::Charging => Some(charge_power(self.energy_uj)),
            _ => None,
        }
    }

    /// Schedules a write and reports what changed, snapshot before result.
    fn apply(&mut self, effects: Effects, events: &mut Vec<BackendEvent>) {
        if let Some(target) = effects.write {
            debug_assert!(self.pending.is_none(), "the policy allows one write");
            self.pending = Some(PendingWrite {
                target,
                quanta_left: WRITE_QUANTA,
            });
        }
        self.refresh(events);
        if let Some((id, result)) = effects.finished {
            events.push(BackendEvent::OperationFinished { id, result });
        }
    }

    fn refresh(&mut self, events: &mut Vec<BackendEvent>) {
        let battery = battery(self.energy_uj, self.on_ac, self.limit);
        let power_source = power_source(self.on_ac);
        let charge = Ok(charge_control(&self.policy));
        let last = &mut self.last;
        if last.battery == battery && last.power_source == power_source && last.charge == charge {
            return;
        }
        last.revision += 1;
        last.battery = battery;
        last.power_source = power_source;
        last.charge = charge;
        events.push(BackendEvent::Snapshot(last.clone()));
    }
}

fn energy_at(percent: u8) -> u64 {
    u64::from(FULL_MWH) * UJ_PER_MWH * u64::from(percent) / 100
}

fn percent(energy_uj: u64) -> u8 {
    let percent = energy_uj * 100 / (u64::from(FULL_MWH) * UJ_PER_MWH);
    u8::try_from(percent).unwrap_or(100)
}

fn charge_power(energy_uj: u64) -> u32 {
    if energy_uj < energy_at(80) {
        FAST_CHARGE_MW
    } else {
        SLOW_CHARGE_MW
    }
}

fn status(energy_uj: u64, on_ac: bool, limit: ChargeLevel) -> ChargeStatus {
    if !on_ac {
        ChargeStatus::Discharging
    } else if energy_uj >= energy_at(100) {
        ChargeStatus::Full
    } else if energy_uj < energy_at(limit.percent()) {
        ChargeStatus::Charging
    } else {
        ChargeStatus::NotCharging
    }
}

fn battery(energy_uj: u64, on_ac: bool, limit: ChargeLevel) -> Battery {
    let status = status(energy_uj, on_ac, limit);
    let mwh = u32::try_from(energy_uj / UJ_PER_MWH).unwrap_or(FULL_MWH);
    Battery {
        percent: Some(percent(energy_uj)),
        status: Some(status),
        power_mw: Some(match status {
            ChargeStatus::Charging => charge_power(energy_uj),
            ChargeStatus::Discharging => DISCHARGE_MW,
            ChargeStatus::NotCharging | ChargeStatus::Full => 0,
        }),
        energy_now_mwh: Some(mwh / ENERGY_STEP_MWH * ENERGY_STEP_MWH),
        energy_full_mwh: Some(FULL_MWH),
        energy_design_mwh: Some(DESIGN_MWH),
        cycles: None,
    }
}

fn power_source(on_ac: bool) -> Option<PowerSource> {
    Some(if on_ac {
        PowerSource::Ac
    } else {
        PowerSource::Battery
    })
}

fn charge_control(policy: &ChargePolicy) -> ChargeControl {
    ChargeControl {
        limit: ChargeLimit {
            current: policy.current(),
            supported: policy.supported().to_vec(),
        },
        policy: policy.state(),
        warning: None,
    }
}

fn capabilities() -> Vec<Capability> {
    let capability = |feature, availability, evidence| Capability {
        feature,
        availability,
        evidence,
        source: "Simulator".into(),
    };
    vec![
        capability(
            Feature::ChargeLimit,
            Availability::ReadWrite,
            Evidence::Unverified,
        ),
        capability(
            Feature::CycleCount,
            Availability::ReadOnly,
            Evidence::Verified,
        ),
        capability(
            Feature::FanSpeed,
            Availability::Unsupported {
                reason: "The firmware does not report fan speed".into(),
            },
            Evidence::Verified,
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{PolicyState, TopUpPhase};
    use proptest::prelude::*;

    const OP: OperationId = OperationId(1);
    const WRITE_TIME: Duration = Duration::from_millis(400);

    fn level(percent: u8) -> ChargeLevel {
        ChargeLevel::new(percent).unwrap()
    }

    fn fast(percent: u8, limit: u8, on_ac: bool) -> Simulator {
        let mut sim = Simulator::new(percent, level(limit), on_ac);
        let _ = sim.control(SimCommand::SetSpeed(Speed::Fast));
        sim
    }

    fn minutes(minutes: u64) -> Duration {
        Duration::from_secs(minutes * 60)
    }

    #[test]
    fn sim_002_charging_stops_at_the_limit() {
        let mut sim = fast(64, 80, true);
        sim.advance(minutes(5));
        let battery = &sim.snapshot().battery;
        assert_eq!(battery.percent, Some(80));
        assert_eq!(battery.status, Some(ChargeStatus::NotCharging));
        assert_eq!(battery.power_mw, Some(0));
    }

    #[test]
    fn sim_002_battery_above_the_limit_does_not_charge() {
        let mut sim = fast(75, 60, true);
        assert_eq!(
            sim.snapshot().battery.status,
            Some(ChargeStatus::NotCharging)
        );
        assert!(sim.advance(minutes(5)).is_empty());
        assert_eq!(sim.snapshot().battery.percent, Some(75));
    }

    #[test]
    fn discharge_stops_at_zero() {
        let mut sim = fast(1, 80, false);
        sim.advance(minutes(10));
        assert_eq!(sim.snapshot().battery.percent, Some(0));
        assert_eq!(sim.next_wakeup(), None);
    }

    #[test]
    fn perf_010_no_wakeup_when_nothing_changes() {
        assert_eq!(Simulator::new(80, level(80), true).next_wakeup(), None);
    }

    #[test]
    fn wakeup_matches_the_pending_write() {
        let mut sim = Simulator::new(80, level(80), true);
        let _ = sim.command(OP, Command::SetLimit(level(60)));
        assert_eq!(sim.next_wakeup(), Some(WRITE_TIME));
        sim.advance(Duration::from_millis(150));
        assert_eq!(sim.next_wakeup(), Some(Duration::from_millis(250)));
    }

    #[test]
    fn bat_002_limit_changes_only_after_the_write() {
        let mut sim = Simulator::new(80, level(80), true);
        assert!(sim.command(OP, Command::SetLimit(level(60))).is_empty());
        assert_eq!(sim.snapshot().limit(), Some(level(80)));
        let events = sim.advance(WRITE_TIME);
        assert!(
            matches!(
                &events[..],
                [
                    BackendEvent::Snapshot(snapshot),
                    BackendEvent::OperationFinished { id: OP, result: Ok(()) },
                ] if snapshot.limit() == Some(level(60))
            ),
            "{events:?}"
        );
    }

    #[test]
    fn sim_003_failure_applies_to_one_write() {
        let mut sim = Simulator::new(80, level(80), true);
        let _ = sim.control(SimCommand::FailNextWrite(true));
        let _ = sim.command(OP, Command::SetLimit(level(60)));
        assert_eq!(
            sim.advance(WRITE_TIME),
            [BackendEvent::OperationFinished {
                id: OP,
                result: Err(OpError::WriteFailed)
            }]
        );
        assert!(!sim.status().fail_next_write);
        let _ = sim.command(OP, Command::SetLimit(level(60)));
        sim.advance(WRITE_TIME);
        assert_eq!(sim.snapshot().limit(), Some(level(60)));
    }

    #[test]
    fn acceptance_3_travel_charge() {
        let mut sim = fast(80, 80, true);
        let _ = sim.command(OP, Command::StartTopUp);
        sim.advance(minutes(5));
        assert_eq!(sim.snapshot().battery.status, Some(ChargeStatus::Full));
        assert_eq!(
            sim.snapshot().policy(),
            Some(&PolicyState::TopUp {
                restore: level(80),
                phase: TopUpPhase::Active
            })
        );
        let _ = sim.control(SimCommand::SetAc(false));
        sim.advance(WRITE_TIME);
        assert_eq!(sim.snapshot().policy(), Some(&PolicyState::Limited));
        assert_eq!(sim.snapshot().limit(), Some(level(80)));
    }

    #[test]
    fn acceptance_4_external_change_ends_top_up() {
        let mut sim = Simulator::new(80, level(80), true);
        let _ = sim.command(OP, Command::StartTopUp);
        sim.advance(WRITE_TIME);
        let _ = sim.control(SimCommand::SetLimitExternally(level(70)));
        assert_eq!(sim.snapshot().policy(), Some(&PolicyState::Limited));
        assert_eq!(sim.snapshot().limit(), Some(level(70)));
    }

    #[test]
    fn acceptance_5_lost_limit_returns() {
        let mut sim = Simulator::default();
        let _ = sim.control(SimCommand::DropLimit);
        assert_eq!(sim.snapshot().limit(), Some(ChargeLevel::FULL));
        sim.advance(WRITE_TIME);
        assert_eq!(sim.snapshot().limit(), Some(level(80)));
    }

    #[test]
    fn revisions_increase() {
        let mut sim = fast(64, 80, true);
        let revisions: Vec<_> = sim
            .advance(minutes(5))
            .iter()
            .filter_map(|event| match event {
                BackendEvent::Snapshot(snapshot) => Some(snapshot.revision),
                BackendEvent::OperationFinished { .. } => None,
            })
            .collect();
        assert!(revisions.len() > 10);
        assert!(revisions.is_sorted_by(|a, b| a < b));
    }

    #[test]
    fn sim_006_levels_match_tm2424() {
        let supported = &Simulator::default().last.charge.unwrap().limit.supported;
        let percents: Vec<_> = supported.iter().map(|l| l.percent()).collect();
        assert_eq!(percents, [40, 50, 60, 70, 80, 100]);
    }

    proptest! {
        /// Splitting the same time differently must not change the outcome.
        #[test]
        fn sim_001_result_is_independent_of_call_pattern(
            chunks in prop::collection::vec(1u64..3_000, 1..60),
            unplug in any::<bool>(),
        ) {
            let run = |chunks: &[u64]| {
                let mut sim = fast(70, 80, true);
                let _ = sim.command(OP, Command::StartTopUp);
                let _ = sim.control(SimCommand::SetAc(!unplug));
                let events: Vec<_> = chunks
                    .iter()
                    .flat_map(|ms| sim.advance(Duration::from_millis(*ms)))
                    .collect();
                (events, sim.last)
            };
            prop_assert_eq!(run(&chunks), run(&[chunks.iter().sum()]));
        }
    }
}
