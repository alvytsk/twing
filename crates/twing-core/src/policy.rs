//! The charge policy: a pure state machine that decides which limit to write.
//!
//! It performs no I/O. Every input returns [`Effects`]; the host executes the
//! requested write and reports back through [`ChargePolicy::write_finished`].

use crate::{ChargeLevel, Command, OpError, OperationId};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TopUpPhase {
    WaitingForAc,
    Active,
}

/// The policy as shown to users. `restore` and `target` are the remembered limit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PolicyState {
    Limited,
    TopUp {
        restore: ChargeLevel,
        phase: TopUpPhase,
    },
    Restoring {
        target: ChargeLevel,
    },
    RestoreFailed {
        target: ChargeLevel,
        error: OpError,
    },
}

/// What must survive a restart. Save it whenever it changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Remembered {
    /// The limit that applies outside full charge mode.
    pub wanted: ChargeLevel,
    /// Set while full charge mode is on.
    pub top_up: Option<TopUpPhase>,
}

#[derive(Debug, Default, PartialEq, Eq)]
#[must_use]
pub struct Effects {
    /// Write this level, then call `write_finished`.
    pub write: Option<ChargeLevel>,
    pub finished: Option<(OperationId, Result<(), OpError>)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Mode {
    Limited,
    TopUp(TopUpPhase),
    Restoring,
    RestoreFailed(OpError),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Purpose {
    SetLimit,
    StartTopUp,
    ResumeTopUp,
    Restore,
}

#[derive(Clone, Copy, Debug)]
struct InFlight {
    target: ChargeLevel,
    purpose: Purpose,
    operation: Option<OperationId>,
}

#[derive(Clone, Debug)]
pub struct ChargePolicy {
    /// The limit the user wants outside full charge mode.
    wanted: ChargeLevel,
    /// The limit the hardware last reported.
    current: ChargeLevel,
    /// Whether `current` is the result of our own write. The firmware may
    /// report 100% while it still enforces a lower limit.
    confirmed: bool,
    on_ac: bool,
    supported: Vec<ChargeLevel>,
    mode: Mode,
    in_flight: Option<InFlight>,
}

impl ChargePolicy {
    /// Adopts the reported limit as the wanted one, without writing.
    pub fn new(current: ChargeLevel, supported: Vec<ChargeLevel>, on_ac: bool) -> Self {
        Self {
            wanted: current,
            current,
            confirmed: false,
            on_ac,
            supported,
            mode: Mode::Limited,
            in_flight: None,
        }
    }

    /// Continues after a restart. Always writes, whatever the firmware reports.
    pub fn resume(
        remembered: Remembered,
        reported: ChargeLevel,
        supported: Vec<ChargeLevel>,
        on_ac: bool,
    ) -> (Self, Effects) {
        let mut policy = Self::new(reported, supported, on_ac);
        policy.wanted = remembered.wanted;
        let effects = match remembered.top_up {
            Some(phase)
                if !remembered.wanted.is_full() && (on_ac || phase == TopUpPhase::WaitingForAc) =>
            {
                policy.mode = Mode::TopUp(phase);
                policy.write(ChargeLevel::FULL, Purpose::ResumeTopUp, None)
            }
            _ => policy.restore(None),
        };
        (policy, effects)
    }

    pub fn remembered(&self) -> Remembered {
        Remembered {
            wanted: self.wanted,
            top_up: match self.mode {
                Mode::TopUp(phase) => Some(phase),
                _ => None,
            },
        }
    }

    pub fn state(&self) -> PolicyState {
        match &self.mode {
            Mode::Limited => PolicyState::Limited,
            Mode::TopUp(phase) => PolicyState::TopUp {
                restore: self.wanted,
                phase: *phase,
            },
            Mode::Restoring => PolicyState::Restoring {
                target: self.wanted,
            },
            Mode::RestoreFailed(error) => PolicyState::RestoreFailed {
                target: self.wanted,
                error: error.clone(),
            },
        }
    }

    pub fn current(&self) -> ChargeLevel {
        self.current
    }

    pub fn supported(&self) -> &[ChargeLevel] {
        &self.supported
    }

    pub fn command(&mut self, id: OperationId, command: Command) -> Effects {
        if self.in_flight.is_some() {
            return finished(id, Err(OpError::Busy));
        }
        match command {
            Command::SetLimit(level) if !self.supported.contains(&level) => {
                finished(id, Err(OpError::InvalidValue(level)))
            }
            Command::SetLimit(level) if self.in_effect(level) => {
                self.wanted = level;
                self.mode = Mode::Limited;
                finished(id, Ok(()))
            }
            Command::SetLimit(level) => self.write(level, Purpose::SetLimit, Some(id)),
            Command::StartTopUp => match self.mode {
                Mode::TopUp(_) => finished(id, Ok(())),
                _ if self.wanted.is_full() => finished(id, Err(OpError::NotApplicable)),
                _ if self.in_effect(ChargeLevel::FULL) => {
                    self.enter_top_up();
                    finished(id, Ok(()))
                }
                _ => self.write(ChargeLevel::FULL, Purpose::StartTopUp, Some(id)),
            },
            Command::CancelTopUp if matches!(self.mode, Mode::TopUp(_)) => self.restore(Some(id)),
            Command::RetryRestore if matches!(self.mode, Mode::RestoreFailed(_)) => {
                self.restore(Some(id))
            }
            Command::CancelTopUp | Command::RetryRestore => {
                finished(id, Err(OpError::NotApplicable))
            }
        }
    }

    pub fn power_source_changed(&mut self, on_ac: bool) -> Effects {
        self.on_ac = on_ac;
        if on_ac && self.mode == Mode::TopUp(TopUpPhase::WaitingForAc) {
            self.mode = Mode::TopUp(TopUpPhase::Active);
        }
        self.reconcile()
    }

    /// The hardware limit changed without a write from this policy.
    pub fn limit_observed(&mut self, level: ChargeLevel) -> Effects {
        if level == self.current {
            return Effects::default();
        }
        self.current = level;
        self.confirmed = false;
        self.adopt_if_deliberate(level);
        self.reconcile()
    }

    /// Reports the read-back level, or why the write failed.
    pub fn write_finished(&mut self, outcome: Result<ChargeLevel, OpError>) -> Effects {
        let Some(write) = self.in_flight.take() else {
            debug_assert!(false, "no write was in flight");
            return Effects::default();
        };
        let result = match outcome {
            Ok(actual) => {
                self.current = actual;
                self.confirmed = true;
                if actual == write.target {
                    Ok(())
                } else {
                    Err(OpError::VerifyMismatch { actual })
                }
            }
            Err(error) => Err(error),
        };

        match (&result, write.purpose) {
            (Ok(()), Purpose::StartTopUp) => self.enter_top_up(),
            (Ok(()), Purpose::SetLimit | Purpose::Restore) => {
                self.wanted = write.target;
                self.mode = Mode::Limited;
            }
            (Ok(()), Purpose::ResumeTopUp) => {
                if self.on_ac {
                    self.mode = Mode::TopUp(TopUpPhase::Active);
                }
            }
            (Err(_), Purpose::ResumeTopUp) => self.mode = Mode::Limited,
            (Err(error), Purpose::Restore) => self.mode = Mode::RestoreFailed(error.clone()),
            (Err(OpError::VerifyMismatch { actual }), _) => self.adopt_if_deliberate(*actual),
            (Err(_), _) => {}
        }

        let mut effects = self.reconcile();
        effects.finished = write.operation.map(|id| (id, result));
        effects
    }

    fn in_effect(&self, level: ChargeLevel) -> bool {
        level == self.current && (self.confirmed || !level.is_full())
    }

    /// Firmware resets the limit to 100% by itself, so only lower levels are
    /// taken as somebody's choice.
    fn adopt_if_deliberate(&mut self, level: ChargeLevel) {
        if !level.is_full() {
            self.wanted = level;
            self.mode = Mode::Limited;
        }
    }

    fn enter_top_up(&mut self) {
        self.mode = Mode::TopUp(if self.on_ac {
            TopUpPhase::Active
        } else {
            TopUpPhase::WaitingForAc
        });
    }

    /// Starts a restore if the current state calls for one.
    fn reconcile(&mut self) -> Effects {
        if self.in_flight.is_some() {
            return Effects::default();
        }
        let unplugged = self.mode == Mode::TopUp(TopUpPhase::Active) && !self.on_ac;
        let limit_lost = self.mode == Mode::Limited && self.current != self.wanted;
        if unplugged || limit_lost {
            self.restore(None)
        } else {
            Effects::default()
        }
    }

    fn restore(&mut self, operation: Option<OperationId>) -> Effects {
        self.mode = Mode::Restoring;
        self.write(self.wanted, Purpose::Restore, operation)
    }

    fn write(
        &mut self,
        target: ChargeLevel,
        purpose: Purpose,
        operation: Option<OperationId>,
    ) -> Effects {
        self.in_flight = Some(InFlight {
            target,
            purpose,
            operation,
        });
        Effects {
            write: Some(target),
            finished: None,
        }
    }
}

fn finished(id: OperationId, result: Result<(), OpError>) -> Effects {
    Effects {
        write: None,
        finished: Some((id, result)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    const OP: OperationId = OperationId(1);

    fn level(percent: u8) -> ChargeLevel {
        ChargeLevel::new(percent).unwrap()
    }

    fn levels() -> Vec<ChargeLevel> {
        [40, 50, 60, 70, 80, 100].map(level).to_vec()
    }

    fn policy(limit: u8, on_ac: bool) -> ChargePolicy {
        ChargePolicy::new(level(limit), levels(), on_ac)
    }

    /// Accepts the pending write as hardware would.
    fn confirm(policy: &mut ChargePolicy, effects: &Effects) -> Effects {
        policy.write_finished(Ok(effects.write.expect("a write")))
    }

    fn topped_up(on_ac: bool) -> ChargePolicy {
        let mut policy = policy(80, on_ac);
        let effects = policy.command(OP, Command::StartTopUp);
        assert_eq!(effects.write, Some(ChargeLevel::FULL));
        let effects = confirm(&mut policy, &effects);
        assert_eq!(effects.finished, Some((OP, Ok(()))));
        policy
    }

    #[test]
    fn set_limit_writes_then_confirms() {
        let mut policy = policy(80, true);
        let effects = policy.command(OP, Command::SetLimit(level(60)));
        assert_eq!(effects.write, Some(level(60)));
        assert_eq!(policy.current(), level(80));
        let effects = confirm(&mut policy, &effects);
        assert_eq!(effects.finished, Some((OP, Ok(()))));
        assert_eq!(policy.current(), level(60));
    }

    #[test]
    fn unsupported_level_is_rejected() {
        let mut policy = policy(80, true);
        let effects = policy.command(OP, Command::SetLimit(level(90)));
        assert_eq!(
            effects.finished,
            Some((OP, Err(OpError::InvalidValue(level(90)))))
        );
        assert_eq!(effects.write, None);
    }

    #[test]
    fn bat_003_failed_change_keeps_the_limit() {
        let mut policy = policy(80, true);
        let _ = policy.command(OP, Command::SetLimit(level(60)));
        let effects = policy.write_finished(Err(OpError::WriteFailed));
        assert_eq!(effects.finished, Some((OP, Err(OpError::WriteFailed))));
        assert_eq!(effects.write, None);
        assert_eq!(policy.current(), level(80));
        assert_eq!(policy.state(), PolicyState::Limited);
    }

    #[test]
    fn bat_004_current_value_is_not_written() {
        let effects = policy(80, true).command(OP, Command::SetLimit(level(80)));
        assert_eq!(effects, finished(OP, Ok(())));
    }

    #[test]
    fn bat_005_second_operation_is_busy() {
        let mut policy = policy(80, true);
        let _ = policy.command(OP, Command::SetLimit(level(60)));
        let second = OperationId(2);
        let effects = policy.command(second, Command::StartTopUp);
        assert_eq!(effects, finished(second, Err(OpError::Busy)));
    }

    #[test]
    fn bat_006_top_up_remembers_the_limit() {
        assert_eq!(
            topped_up(true).state(),
            PolicyState::TopUp {
                restore: level(80),
                phase: TopUpPhase::Active
            }
        );
    }

    #[test]
    fn bat_007_unplugging_restores_the_limit() {
        let mut policy = topped_up(true);
        let effects = policy.power_source_changed(false);
        assert_eq!(effects.write, Some(level(80)));
        assert_eq!(policy.state(), PolicyState::Restoring { target: level(80) });
        let _ = confirm(&mut policy, &effects);
        assert_eq!(policy.state(), PolicyState::Limited);
        assert_eq!(policy.current(), level(80));
    }

    #[test]
    fn bat_008_top_up_on_battery_waits_for_ac() {
        let mut policy = topped_up(false);
        assert!(matches!(
            policy.state(),
            PolicyState::TopUp {
                phase: TopUpPhase::WaitingForAc,
                ..
            }
        ));
        assert_eq!(policy.power_source_changed(true), Effects::default());
        assert_eq!(policy.power_source_changed(false).write, Some(level(80)));
    }

    #[test]
    fn bat_009_cancel_restores_the_limit() {
        let mut policy = topped_up(true);
        let effects = policy.command(OP, Command::CancelTopUp);
        assert_eq!(effects.write, Some(level(80)));
        let effects = confirm(&mut policy, &effects);
        assert_eq!(effects.finished, Some((OP, Ok(()))));
        assert_eq!(policy.state(), PolicyState::Limited);
    }

    #[test]
    fn bat_010_failed_restore_can_be_retried() {
        let mut policy = topped_up(true);
        let _ = policy.power_source_changed(false);
        let effects = policy.write_finished(Err(OpError::WriteFailed));
        assert_eq!(effects, Effects::default(), "must not retry in a loop");
        assert_eq!(
            policy.state(),
            PolicyState::RestoreFailed {
                target: level(80),
                error: OpError::WriteFailed
            }
        );
        let effects = policy.command(OP, Command::RetryRestore);
        let _ = confirm(&mut policy, &effects);
        assert_eq!(policy.state(), PolicyState::Limited);
        assert_eq!(policy.current(), level(80));
    }

    #[test]
    fn bat_011_external_change_ends_top_up() {
        let mut policy = topped_up(true);
        assert_eq!(policy.limit_observed(level(70)), Effects::default());
        assert_eq!(policy.state(), PolicyState::Limited);
        assert_eq!(policy.power_source_changed(false), Effects::default());
        assert_eq!(policy.current(), level(70));
    }

    #[test]
    fn bat_012_top_up_needs_a_limit() {
        let effects = policy(100, true).command(OP, Command::StartTopUp);
        assert_eq!(effects, finished(OP, Err(OpError::NotApplicable)));
    }

    #[test]
    fn bat_014_lost_limit_is_reapplied() {
        let mut policy = policy(80, true);
        let effects = policy.limit_observed(ChargeLevel::FULL);
        assert_eq!(effects.write, Some(level(80)));
        let _ = confirm(&mut policy, &effects);
        assert_eq!(policy.state(), PolicyState::Limited);
        assert_eq!(policy.current(), level(80));
    }

    #[test]
    fn mismatch_reports_and_adopts_the_actual_level() {
        let mut policy = policy(80, true);
        let _ = policy.command(OP, Command::SetLimit(level(60)));
        let effects = policy.write_finished(Ok(level(50)));
        let error = OpError::VerifyMismatch { actual: level(50) };
        assert_eq!(effects, finished(OP, Err(error)));
        assert_eq!(policy.current(), level(50));
    }

    #[test]
    fn unplugging_while_a_change_fails_still_restores() {
        let mut policy = topped_up(true);
        let _ = policy.command(OP, Command::SetLimit(level(60)));
        assert_eq!(policy.power_source_changed(false), Effects::default());
        let effects = policy.write_finished(Err(OpError::WriteFailed));
        assert_eq!(effects.write, Some(level(80)));
    }

    fn remembered(wanted: u8, top_up: Option<TopUpPhase>) -> Remembered {
        Remembered {
            wanted: level(wanted),
            top_up,
        }
    }

    fn resume(saved: Remembered, reported: u8, on_ac: bool) -> (ChargePolicy, Effects) {
        ChargePolicy::resume(saved, level(reported), levels(), on_ac)
    }

    #[test]
    fn dmn_001_remembered_limit_is_always_applied() {
        for (wanted, reported) in [(60, 60), (60, 100), (60, 80), (100, 100)] {
            let (mut policy, effects) = resume(remembered(wanted, None), reported, true);
            assert_eq!(effects.write, Some(level(wanted)));
            let _ = confirm(&mut policy, &effects);
            assert_eq!(policy.state(), PolicyState::Limited);
            assert_eq!(policy.current(), level(wanted));
        }
    }

    #[test]
    fn dmn_001_reported_100_is_not_trusted() {
        let mut policy = policy(100, true);
        let effects = policy.command(OP, Command::SetLimit(ChargeLevel::FULL));
        assert_eq!(effects.write, Some(ChargeLevel::FULL));
        let _ = confirm(&mut policy, &effects);
        let effects = policy.command(OP, Command::SetLimit(ChargeLevel::FULL));
        assert_eq!(
            effects,
            finished(OP, Ok(())),
            "BAT-004 applies once confirmed"
        );
    }

    #[test]
    fn dmn_001_failed_start_can_be_retried_or_topped_up() {
        let (mut policy, _) = resume(remembered(60, None), 100, true);
        let _ = policy.write_finished(Err(OpError::WriteFailed));
        assert!(matches!(policy.state(), PolicyState::RestoreFailed { .. }));
        let effects = policy.command(OP, Command::StartTopUp);
        assert_eq!(
            effects.write,
            Some(ChargeLevel::FULL),
            "100 is only reported"
        );
    }

    #[test]
    fn dmn_002_first_start_adopts_without_writing() {
        let policy = policy(70, true);
        assert_eq!(policy.state(), PolicyState::Limited);
        assert_eq!(policy.remembered(), remembered(70, None));
    }

    #[test]
    fn dmn_003_active_top_up_continues_on_ac() {
        let (mut policy, effects) = resume(remembered(60, Some(TopUpPhase::Active)), 100, true);
        assert_eq!(effects.write, Some(ChargeLevel::FULL));
        assert_eq!(confirm(&mut policy, &effects), Effects::default());
        assert_eq!(
            policy.remembered(),
            remembered(60, Some(TopUpPhase::Active))
        );
        assert_eq!(policy.power_source_changed(false).write, Some(level(60)));
    }

    #[test]
    fn dmn_003_active_top_up_ends_on_battery() {
        let (mut policy, effects) = resume(remembered(60, Some(TopUpPhase::Active)), 100, false);
        assert_eq!(effects.write, Some(level(60)));
        let _ = confirm(&mut policy, &effects);
        assert_eq!(policy.remembered(), remembered(60, None));
    }

    #[test]
    fn dmn_003_unplugging_during_start_ends_top_up() {
        let (mut policy, _) = resume(remembered(60, Some(TopUpPhase::Active)), 100, true);
        assert_eq!(policy.power_source_changed(false), Effects::default());
        let effects = policy.write_finished(Ok(ChargeLevel::FULL));
        assert_eq!(effects.write, Some(level(60)));
    }

    #[test]
    fn dmn_003_waiting_top_up_keeps_waiting() {
        let saved = remembered(60, Some(TopUpPhase::WaitingForAc));
        let (mut policy, effects) = resume(saved, 100, false);
        assert_eq!(confirm(&mut policy, &effects), Effects::default());
        assert_eq!(policy.remembered(), saved);
        assert_eq!(policy.power_source_changed(true), Effects::default());
        assert_eq!(
            policy.remembered(),
            remembered(60, Some(TopUpPhase::Active))
        );
    }

    #[test]
    fn dmn_003_top_up_that_cannot_continue_restores_the_limit() {
        for outcome in [Err(OpError::WriteFailed), Ok(level(80))] {
            let (mut policy, _) = resume(remembered(60, Some(TopUpPhase::Active)), 100, true);
            let effects = policy.write_finished(outcome);
            assert_eq!(effects.write, Some(level(60)));
        }
    }

    #[test]
    fn dmn_003_top_up_without_a_limit_is_ignored() {
        let (mut policy, effects) = resume(remembered(100, Some(TopUpPhase::Active)), 100, true);
        let _ = confirm(&mut policy, &effects);
        assert_eq!(policy.state(), PolicyState::Limited);
    }

    #[test]
    fn dmn_004_restore_is_remembered_before_it_is_confirmed() {
        let mut policy = topped_up(true);
        let _ = policy.power_source_changed(false);
        assert_eq!(policy.remembered(), remembered(80, None));
    }

    #[derive(Clone, Debug)]
    enum Step {
        Command(Command),
        Ac(bool),
        Observe(ChargeLevel),
        Succeed,
        Fail,
        /// The host restarts. The firmware may report 100% while it still
        /// enforces a lower limit, and the last save may be lost.
        Restart {
            reports_full: bool,
            save_lost: bool,
        },
    }

    fn step() -> impl Strategy<Value = Step> {
        let any_level = prop::sample::select(levels());
        prop_oneof![
            any_level
                .clone()
                .prop_map(|l| Step::Command(Command::SetLimit(l))),
            Just(Step::Command(Command::StartTopUp)),
            Just(Step::Command(Command::CancelTopUp)),
            Just(Step::Command(Command::RetryRestore)),
            any::<bool>().prop_map(Step::Ac),
            any_level.prop_map(Step::Observe),
            Just(Step::Succeed),
            Just(Step::Fail),
            any::<(bool, bool)>().prop_map(|(reports_full, save_lost)| Step::Restart {
                reports_full,
                save_lost,
            }),
        ]
    }

    proptest! {
        /// Whatever happens, the policy settles with the limit it promises.
        #[test]
        fn settles_in_a_consistent_state(steps in prop::collection::vec(step(), 0..40)) {
            let mut policy = policy(80, true);
            let mut pending: Option<ChargeLevel> = None;
            // What the hardware does, whatever it reports.
            let mut enforced = level(80);
            let mut saves = [policy.remembered(); 2];
            for (index, step) in steps.into_iter().enumerate() {
                let effects = match step {
                    Step::Command(command) => {
                        policy.command(OperationId(index as u64), command)
                    }
                    Step::Ac(on_ac) => policy.power_source_changed(on_ac),
                    // The host reads the limit only between writes.
                    Step::Observe(_) if pending.is_some() => continue,
                    Step::Observe(level) => {
                        enforced = level;
                        policy.limit_observed(level)
                    }
                    Step::Succeed => match pending.take() {
                        Some(target) => {
                            enforced = target;
                            policy.write_finished(Ok(target))
                        }
                        None => continue,
                    },
                    Step::Fail => match pending.take() {
                        Some(_) => policy.write_finished(Err(OpError::WriteFailed)),
                        None => continue,
                    },
                    Step::Restart { reports_full, save_lost } => {
                        pending = None;
                        let reported = if reports_full { ChargeLevel::FULL } else { enforced };
                        let saved = saves[usize::from(!save_lost)];
                        let (resumed, effects) =
                            ChargePolicy::resume(saved, reported, levels(), policy.on_ac);
                        policy = resumed;
                        effects
                    }
                };
                if let Some(target) = effects.write {
                    prop_assert!(pending.is_none(), "two writes in flight");
                    pending = Some(target);
                }
                if policy.remembered() != saves[1] {
                    saves = [saves[1], policy.remembered()];
                }
            }

            let mut writes = 0;
            while let Some(target) = pending.take() {
                writes += 1;
                prop_assert!(writes < 5, "does not settle");
                enforced = target;
                pending = policy.write_finished(Ok(target)).write;
            }

            match policy.state() {
                PolicyState::Limited => {
                    prop_assert_eq!(policy.current, policy.wanted);
                    prop_assert_eq!(enforced, policy.wanted);
                }
                PolicyState::TopUp { restore, phase } => {
                    prop_assert!(policy.current.is_full());
                    prop_assert!(enforced.is_full());
                    prop_assert!(!restore.is_full());
                    prop_assert_eq!(phase == TopUpPhase::Active, policy.on_ac);
                }
                PolicyState::Restoring { .. } => prop_assert!(false, "restore never finished"),
                PolicyState::RestoreFailed { .. } => {}
            }
        }
    }
}
