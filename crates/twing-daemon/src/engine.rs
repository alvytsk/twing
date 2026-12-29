//! Connects the charge policy to the hardware and the remembered state.
//!
//! The engine reads and saves by itself. Writes take longer, so it asks the
//! host to perform them and to report back with [`Event::WriteDone`].

use std::sync::Arc;

use futures::channel::oneshot;
use tracing::{error, info};
use twing_core::{
    ChargeLevel, ChargePolicy, Command, Effects, OpError, OperationId, PolicyState, Remembered,
    TopUpPhase,
};

use crate::{
    hardware::{Hardware, supported_levels},
    store::Store,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    Operation(OpError),
    Unavailable(String),
}

pub type Reply = oneshot::Sender<Result<(), Failure>>;

#[derive(Debug)]
pub enum Event {
    /// Power source, battery or sleep state may have changed.
    Refresh,
    Command(Command, Reply),
    WriteDone(Result<ChargeLevel, OpError>),
    UpowerLimit(bool),
}

/// What clients see. `None` and empty values mean unavailable.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct View {
    pub limit: Option<ChargeLevel>,
    pub wanted: Option<ChargeLevel>,
    pub supported: Vec<ChargeLevel>,
    pub state: State,
    pub problem: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Unavailable,
    Limited,
    WaitingForAc,
    FullCharge,
    Restoring,
    RestoreFailed,
}

/// What the host must do after an event, in this order: start the write,
/// publish the view, send the replies.
#[derive(Debug, Default)]
#[must_use]
pub struct Output {
    pub write: Option<ChargeLevel>,
    pub replies: Vec<(Reply, Result<(), Failure>)>,
}

pub struct Engine<H> {
    hardware: Arc<H>,
    store: Store,
    /// Present while the limit can be controlled.
    policy: Option<ChargePolicy>,
    unavailable: String,
    on_ac: bool,
    /// What to continue with if the policy has to start again.
    remembered: Option<Remembered>,
    /// What the state file contains.
    stored: Option<Remembered>,
    save_error: String,
    upower_limit: bool,
    writing: bool,
    refresh_after_write: bool,
    /// The command that caused the current write.
    running: Option<(OperationId, Reply)>,
    /// A command that waits for a restore the daemon started by itself.
    waiting: Option<(Command, Reply)>,
    last_id: u64,
}

impl<H: Hardware> Engine<H> {
    pub fn new(hardware: Arc<H>, store: Store) -> Self {
        let stored = store.load();
        Self {
            hardware,
            store,
            policy: None,
            unavailable: String::new(),
            on_ac: false,
            remembered: stored,
            stored,
            save_error: String::new(),
            upower_limit: false,
            writing: false,
            refresh_after_write: false,
            running: None,
            waiting: None,
            last_id: 0,
        }
    }

    pub fn handle(&mut self, event: Event) -> Output {
        let mut output = Output::default();
        match event {
            Event::Refresh if self.writing => self.refresh_after_write = true,
            Event::Refresh => self.refresh(&mut output),
            Event::Command(command, reply) => self.command(command, reply, &mut output),
            Event::WriteDone(outcome) => self.write_done(outcome, &mut output),
            Event::UpowerLimit(enabled) => self.upower_limit = enabled,
        }
        output
    }

    pub fn view(&self) -> View {
        let mut problems = Vec::new();
        let mut view = View::default();
        if let Some(policy) = &self.policy {
            view.limit = Some(policy.current());
            view.wanted = Some(policy.remembered().wanted);
            view.supported = policy.supported().to_vec();
            view.state = match policy.state() {
                PolicyState::Limited => State::Limited,
                PolicyState::TopUp { phase, .. } => match phase {
                    TopUpPhase::WaitingForAc => State::WaitingForAc,
                    TopUpPhase::Active => State::FullCharge,
                },
                PolicyState::Restoring { .. } => State::Restoring,
                PolicyState::RestoreFailed { error, .. } => {
                    problems.push(format!("cannot restore the limit: {error}"));
                    State::RestoreFailed
                }
            };
        } else {
            problems.push(self.unavailable.clone());
        }
        if !self.save_error.is_empty() {
            problems.push(self.save_error.clone());
        }
        if self.upower_limit {
            problems.push("UPower also controls the charge limit".to_owned());
        }
        view.problem = problems.join("; ");
        view
    }

    /// Compares the hardware with the policy. Must not run during a write.
    fn refresh(&mut self, output: &mut Output) {
        let reading = match self.hardware.read() {
            Ok(reading) => reading,
            Err(reason) => {
                if reason != self.unavailable {
                    info!("charge limit unavailable: {reason}");
                }
                self.unavailable = reason;
                self.policy = None;
                return;
            }
        };
        self.unavailable.clear();

        let Some(policy) = &mut self.policy else {
            self.on_ac = reading.on_ac;
            let supported = supported_levels();
            match self.remembered {
                Some(remembered) => {
                    info!("applying the remembered limit {}", remembered.wanted);
                    let (policy, effects) =
                        ChargePolicy::resume(remembered, reading.limit, supported, reading.on_ac);
                    self.policy = Some(policy);
                    self.apply(effects, output);
                }
                None => {
                    info!("adopting the current limit {}", reading.limit);
                    self.policy = Some(ChargePolicy::new(reading.limit, supported, reading.on_ac));
                }
            }
            return;
        };

        let before = policy.remembered();
        let mut effects = policy.limit_observed(reading.limit);
        if reading.on_ac != self.on_ac {
            self.on_ac = reading.on_ac;
            let more = policy.power_source_changed(reading.on_ac);
            effects.write = effects.write.or(more.write);
        }
        if let Some(level) = effects.write {
            info!("restoring the limit {level}");
        }
        let changed = policy.remembered() != before;
        self.apply(effects, output);
        if changed {
            self.remember();
        }
    }

    fn command(&mut self, command: Command, reply: Reply, output: &mut Output) {
        if self.writing {
            if self.running.is_none() && self.waiting.is_none() {
                self.waiting = Some((command, reply));
            } else {
                let busy = Err(Failure::Operation(OpError::Busy));
                output.replies.push((reply, busy));
            }
            return;
        }
        self.refresh(output);
        if self.writing {
            self.waiting = Some((command, reply));
            return;
        }
        let Some(policy) = &mut self.policy else {
            let failure = Failure::Unavailable(self.unavailable.clone());
            output.replies.push((reply, Err(failure)));
            return;
        };
        self.last_id += 1;
        let id = OperationId(self.last_id);
        let effects = policy.command(id, command);
        self.running = Some((id, reply));
        self.apply(effects, output);
    }

    fn write_done(&mut self, outcome: Result<ChargeLevel, OpError>, output: &mut Output) {
        self.writing = false;
        let failed = outcome.is_err();
        if let Some(policy) = &mut self.policy {
            let before = policy.remembered();
            let effects = policy.write_finished(outcome);
            let changed = policy.remembered() != before;
            self.apply(effects, output);
            // A limit that was only adopted is not worth remembering.
            if changed || !failed {
                self.remember();
            }
        }
        // A failed write can leave the limit at 100%.
        self.refresh_after_write |= failed;
        if !self.writing && std::mem::take(&mut self.refresh_after_write) {
            self.refresh(output);
        }
        if !self.writing
            && let Some((command, reply)) = self.waiting.take()
        {
            self.command(command, reply, output);
        }
    }

    fn apply(&mut self, effects: Effects, output: &mut Output) {
        if let Some(level) = effects.write {
            self.writing = true;
            output.write = Some(level);
        }
        if let Some((id, result)) = effects.finished
            && let Some((_, reply)) = self.running.take_if(|(running, _)| *running == id)
        {
            if result.is_ok() {
                self.remember();
            }
            output
                .replies
                .push((reply, result.map_err(Failure::Operation)));
        }
    }

    fn remember(&mut self) {
        let Some(policy) = &self.policy else { return };
        let remembered = policy.remembered();
        self.remembered = Some(remembered);
        if self.stored == Some(remembered) {
            return;
        }
        match self.store.save(remembered) {
            Ok(()) => {
                self.stored = Some(remembered);
                self.save_error.clear();
            }
            Err(error) => {
                error!("cannot save the state: {error}");
                self.save_error = format!("the limit will be forgotten on restart: {error}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{fs, sync::Mutex};

    use super::*;
    use crate::hardware::Reading;
    use tempfile::TempDir;

    #[derive(Debug)]
    struct Laptop {
        limit: u8,
        on_ac: bool,
        driver: bool,
        failing_writes: u32,
        writes: Vec<u8>,
    }

    struct Fake(Mutex<Laptop>);

    impl Hardware for Fake {
        fn read(&self) -> Result<Reading, String> {
            let laptop = self.0.lock().unwrap();
            if !laptop.driver {
                return Err("no driver".to_owned());
            }
            Ok(Reading {
                limit: level(laptop.limit),
                on_ac: laptop.on_ac,
            })
        }

        fn write(&self, level: ChargeLevel) -> Result<ChargeLevel, OpError> {
            let mut laptop = self.0.lock().unwrap();
            laptop.writes.push(level.percent());
            if laptop.failing_writes > 0 {
                laptop.failing_writes -= 1;
                // As the driver does after a failed change.
                laptop.limit = 100;
                return Err(OpError::WriteFailed);
            }
            laptop.limit = level.percent();
            Ok(level)
        }
    }

    fn level(percent: u8) -> ChargeLevel {
        ChargeLevel::new(percent).unwrap()
    }

    struct Setup {
        directory: TempDir,
        hardware: Arc<Fake>,
        engine: Engine<Fake>,
    }

    impl Setup {
        fn new(limit: u8, on_ac: bool, state: Option<&str>) -> Self {
            let directory = TempDir::new().unwrap();
            if let Some(state) = state {
                fs::write(directory.path().join("state.toml"), state).unwrap();
            }
            let hardware = Arc::new(Fake(Mutex::new(Laptop {
                limit,
                on_ac,
                driver: true,
                failing_writes: 0,
                writes: Vec::new(),
            })));
            let engine = Engine::new(hardware.clone(), Store::new(directory.path()));
            let mut setup = Self {
                directory,
                hardware,
                engine,
            };
            setup.settle(Event::Refresh);
            setup
        }

        /// Handles an event and all writes that follow from it.
        fn settle(&mut self, event: Event) {
            let mut output = self.engine.handle(event);
            loop {
                send(output.replies);
                let Some(level) = output.write else { return };
                let outcome = self.hardware.write(level);
                output = self.engine.handle(Event::WriteDone(outcome));
            }
        }

        fn change(&mut self, change: impl FnOnce(&mut Laptop)) {
            change(&mut self.hardware.0.lock().unwrap());
            self.settle(Event::Refresh);
        }

        fn command(&mut self, command: Command) -> Result<(), Failure> {
            let (reply, mut result) = oneshot::channel();
            self.settle(Event::Command(command, reply));
            result.try_recv().unwrap().expect("a reply")
        }

        /// A new daemon with the same hardware and state directory.
        fn restart(&mut self) {
            let store = Store::new(self.directory.path());
            self.engine = Engine::new(self.hardware.clone(), store);
            self.settle(Event::Refresh);
        }

        fn writes(&self) -> Vec<u8> {
            std::mem::take(&mut self.hardware.0.lock().unwrap().writes)
        }

        fn state(&self) -> (State, Option<u8>, Option<u8>) {
            let view = self.engine.view();
            let percent = |level: Option<ChargeLevel>| level.map(ChargeLevel::percent);
            (view.state, percent(view.limit), percent(view.wanted))
        }

        fn saved(&self) -> Option<String> {
            fs::read_to_string(self.directory.path().join("state.toml")).ok()
        }
    }

    fn send(replies: Vec<(Reply, Result<(), Failure>)>) {
        for (reply, result) in replies {
            let _ = reply.send(result);
        }
    }

    const SIXTY: &str = "version = 1\nlimit = 60\n";

    #[test]
    fn dmn_001_limit_is_applied_after_a_restart() {
        let mut setup = Setup::new(80, true, None);
        assert_eq!(setup.command(Command::SetLimit(level(60))), Ok(()));
        setup.hardware.0.lock().unwrap().limit = 100;
        setup.restart();
        assert_eq!(setup.writes(), [60, 60]);
        assert_eq!(setup.state(), (State::Limited, Some(60), Some(60)));
    }

    #[test]
    fn dmn_001_choosing_the_adopted_limit_is_remembered() {
        let mut setup = Setup::new(70, true, None);
        assert_eq!(setup.command(Command::SetLimit(level(70))), Ok(()));
        assert_eq!(setup.writes(), []);
        assert!(setup.saved().unwrap().contains("limit = 70"));
    }

    #[test]
    fn dmn_002_first_start_writes_nothing() {
        let mut setup = Setup::new(100, true, None);
        assert_eq!(setup.state(), (State::Limited, Some(100), Some(100)));
        setup.hardware.0.lock().unwrap().failing_writes = 1;
        assert!(setup.command(Command::SetLimit(level(100))).is_err());
        assert_eq!(setup.saved(), None, "an adopted limit is not a choice");
    }

    #[test]
    fn dmn_002_damaged_state_adopts_the_limit() {
        let setup = Setup::new(70, true, Some("nonsense"));
        assert_eq!(setup.writes(), []);
        assert_eq!(setup.state(), (State::Limited, Some(70), Some(70)));
    }

    #[test]
    fn dmn_004_travel() {
        let mut setup = Setup::new(60, true, Some(SIXTY));
        assert_eq!(setup.command(Command::StartTopUp), Ok(()));
        assert_eq!(setup.state(), (State::FullCharge, Some(100), Some(60)));
        setup.change(|laptop| laptop.on_ac = false);
        assert_eq!(setup.state(), (State::Limited, Some(60), Some(60)));
        assert_eq!(setup.writes(), [60, 100, 60]);
    }

    #[test]
    fn dmn_003_full_charge_mode_survives_a_restart() {
        let mut setup = Setup::new(60, true, Some(SIXTY));
        setup.command(Command::StartTopUp).unwrap();
        setup.restart();
        assert_eq!(setup.state(), (State::FullCharge, Some(100), Some(60)));
        setup.hardware.0.lock().unwrap().on_ac = false;
        setup.restart();
        assert_eq!(setup.state(), (State::Limited, Some(60), Some(60)));
    }

    #[test]
    fn dmn_003_waiting_for_ac_survives_a_restart() {
        let mut setup = Setup::new(60, false, Some(SIXTY));
        setup.command(Command::StartTopUp).unwrap();
        setup.restart();
        assert_eq!(setup.state(), (State::WaitingForAc, Some(100), Some(60)));
        setup.change(|laptop| laptop.on_ac = true);
        assert_eq!(setup.state().0, State::FullCharge);
    }

    #[test]
    fn dmn_004_failed_restore_waits_for_the_user() {
        let mut setup = Setup::new(60, true, Some(SIXTY));
        setup.command(Command::StartTopUp).unwrap();
        setup.writes();
        setup.change(|laptop| {
            laptop.on_ac = false;
            laptop.failing_writes = 1;
        });
        setup.settle(Event::Refresh);
        assert_eq!(setup.writes(), [60], "no retry by itself");
        assert_eq!(setup.state(), (State::RestoreFailed, Some(100), Some(60)));
        assert!(setup.engine.view().problem.contains("cannot restore"));
        assert_eq!(setup.command(Command::RetryRestore), Ok(()));
        assert_eq!(setup.state(), (State::Limited, Some(60), Some(60)));
        assert_eq!(setup.engine.view().problem, "");
    }

    #[test]
    fn dmn_005_lost_limit_is_restored_and_other_limits_are_adopted() {
        let mut setup = Setup::new(60, true, Some(SIXTY));
        setup.change(|laptop| laptop.limit = 100);
        assert_eq!(setup.state(), (State::Limited, Some(60), Some(60)));
        setup.change(|laptop| laptop.limit = 70);
        assert_eq!(setup.state(), (State::Limited, Some(70), Some(70)));
        assert!(setup.saved().unwrap().contains("limit = 70"));
    }

    #[test]
    fn dmn_005_failed_change_does_not_leave_100() {
        let mut setup = Setup::new(60, true, Some(SIXTY));
        setup.hardware.0.lock().unwrap().failing_writes = 1;
        let failure = Failure::Operation(OpError::WriteFailed);
        assert_eq!(setup.command(Command::SetLimit(level(70))), Err(failure));
        assert_eq!(setup.state(), (State::Limited, Some(60), Some(60)));
        assert_eq!(setup.writes(), [60, 70, 60]);
    }

    #[test]
    fn dmn_005_command_waits_for_a_restore() {
        let mut setup = Setup::new(60, true, Some(SIXTY));
        setup.hardware.0.lock().unwrap().limit = 100;
        assert_eq!(setup.command(Command::SetLimit(level(70))), Ok(()));
        assert_eq!(setup.writes(), [60, 60, 70]);
    }

    #[test]
    fn dmn_007_unsupported_level_is_not_written() {
        let mut setup = Setup::new(60, true, Some(SIXTY));
        setup.writes();
        let failure = Failure::Operation(OpError::InvalidValue(level(90)));
        assert_eq!(setup.command(Command::SetLimit(level(90))), Err(failure));
        assert_eq!(setup.writes(), []);
    }

    #[test]
    fn dmn_008_second_command_is_busy() {
        let mut setup = Setup::new(60, true, Some(SIXTY));
        let (first, mut first_result) = oneshot::channel();
        let output = setup
            .engine
            .handle(Event::Command(Command::SetLimit(level(70)), first));
        assert_eq!(output.write, Some(level(70)));
        assert_eq!(
            setup.state().1,
            Some(60),
            "not shown before it is confirmed"
        );
        assert_eq!(
            setup.command(Command::StartTopUp),
            Err(Failure::Operation(OpError::Busy))
        );
        assert_eq!(first_result.try_recv(), Ok(None));
        setup.settle(Event::WriteDone(Ok(level(70))));
        assert_eq!(first_result.try_recv(), Ok(Some(Ok(()))));
    }

    #[test]
    fn events_during_a_write_are_handled_after_it() {
        let mut setup = Setup::new(60, true, Some(SIXTY));
        let (reply, _result) = oneshot::channel();
        let output = setup
            .engine
            .handle(Event::Command(Command::StartTopUp, reply));
        assert_eq!(output.write, Some(level(100)));
        setup.hardware.0.lock().unwrap().on_ac = false;
        assert_eq!(setup.engine.handle(Event::Refresh).write, None);
        let outcome = setup.hardware.write(level(100));
        setup.settle(Event::WriteDone(outcome));
        assert_eq!(setup.state(), (State::Limited, Some(60), Some(60)));
    }

    #[test]
    fn dmn_009_driver_can_come_and_go() {
        let mut setup = Setup::new(60, true, Some(SIXTY));
        setup.change(|laptop| laptop.driver = false);
        assert_eq!(setup.state(), (State::Unavailable, None, None));
        assert_eq!(setup.engine.view().problem, "no driver");
        assert!(matches!(
            setup.command(Command::SetLimit(level(70))),
            Err(Failure::Unavailable(_))
        ));
        setup.writes();
        {
            let mut laptop = setup.hardware.0.lock().unwrap();
            laptop.driver = true;
            laptop.limit = 100;
        }
        assert_eq!(setup.command(Command::SetLimit(level(70))), Ok(()));
        assert_eq!(setup.writes(), [60, 70], "the remembered limit comes first");
    }

    #[test]
    fn dmn_010_upower_conflict_is_visible() {
        let mut setup = Setup::new(60, true, Some(SIXTY));
        setup.settle(Event::UpowerLimit(true));
        assert!(setup.engine.view().problem.contains("UPower"));
        setup.settle(Event::UpowerLimit(false));
        assert_eq!(setup.engine.view().problem, "");
    }

    #[test]
    fn failed_save_is_visible() {
        let mut setup = Setup::new(60, true, Some(SIXTY));
        fs::remove_dir_all(setup.directory.path()).unwrap();
        assert_eq!(setup.command(Command::SetLimit(level(70))), Ok(()));
        assert!(setup.engine.view().problem.contains("forgotten"));
    }
}
