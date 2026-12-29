//! The UI's single source of truth about hardware.

use futures::{
    StreamExt,
    channel::mpsc::{self, UnboundedReceiver, UnboundedSender},
};
use gpui::{AppContext, Context, Task};
use twing_core::{
    BackendEvent, Command, OpError, OperationId, PolicyState, SimCommand, SimStatus, Simulator,
    Snapshot,
};

use crate::backend::{self, Request, Update};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PendingOperation {
    id: OperationId,
    pub command: Command,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FailedOperation {
    pub command: Command,
    pub error: OpError,
}

pub struct HardwareStore {
    snapshot: Snapshot,
    simulator: Option<SimStatus>,
    pending: Option<PendingOperation>,
    failure: Option<FailedOperation>,
    connected: bool,
    next_id: u64,
    requests: UnboundedSender<Request>,
    _backend: Task<()>,
    _updates: Task<()>,
}

impl HardwareStore {
    pub fn simulated(simulator: Simulator, cx: &mut Context<Self>) -> Self {
        let snapshot = simulator.snapshot().clone();
        let status = simulator.status();
        let executor = cx.background_executor().clone();
        Self::new(snapshot, Some(status), cx, |requests, updates| {
            backend::run(simulator, requests, updates, executor)
        })
    }

    #[cfg(target_os = "linux")]
    pub fn real(cx: &mut Context<Self>) -> Self {
        use crate::laptop;

        Self::new(laptop::unknown(), None, cx, |requests, updates| {
            laptop::run(zbus::connection::Builder::system, requests, updates)
        })
    }

    /// `simulator` is present only for simulated hardware.
    pub fn new<B: Future<Output = ()> + Send + 'static>(
        snapshot: Snapshot,
        simulator: Option<SimStatus>,
        cx: &mut Context<Self>,
        backend: impl FnOnce(UnboundedReceiver<Request>, UnboundedSender<Update>) -> B,
    ) -> Self {
        let (requests, request_rx) = mpsc::unbounded();
        let (update_tx, updates) = mpsc::unbounded();
        let backend = cx.background_spawn(backend(request_rx, update_tx));

        Self {
            snapshot,
            simulator,
            pending: None,
            failure: None,
            connected: true,
            next_id: 0,
            requests,
            _backend: backend,
            _updates: Self::listen(updates, cx),
        }
    }

    fn listen(mut updates: UnboundedReceiver<Update>, cx: &mut Context<Self>) -> Task<()> {
        cx.spawn(async move |this, cx| {
            while let Some(update) = updates.next().await {
                if this
                    .update(cx, |store, cx| store.apply(update, cx))
                    .is_err()
                {
                    return;
                }
            }
            this.update(cx, |store, cx| store.disconnect(cx)).ok();
        })
    }

    pub fn snapshot(&self) -> &Snapshot {
        &self.snapshot
    }

    /// Present only for simulated hardware.
    pub fn simulator(&self) -> Option<SimStatus> {
        self.simulator
    }

    pub fn pending(&self) -> Option<PendingOperation> {
        self.pending
    }

    pub fn failure(&self) -> Option<&FailedOperation> {
        self.failure.as_ref()
    }

    pub fn is_connected(&self) -> bool {
        self.connected
    }

    /// Whether the limit can be changed now. Automatic restores count as busy.
    pub fn can_submit(&self) -> bool {
        self.connected
            && self.pending.is_none()
            && self
                .snapshot
                .policy()
                .is_some_and(|policy| !matches!(policy, PolicyState::Restoring { .. }))
    }

    pub fn submit(&mut self, command: Command, cx: &mut Context<Self>) {
        if !self.can_submit() {
            return;
        }
        let id = OperationId(self.next_id);
        self.next_id += 1;
        self.failure = None;
        self.pending = Some(PendingOperation { id, command });
        self.send(Request::Command(id, command), cx);
        cx.notify();
    }

    pub fn retry(&mut self, cx: &mut Context<Self>) {
        if let Some(failure) = self.failure.clone() {
            self.submit(failure.command, cx);
        }
    }

    /// Asks the backend to look again at what was unavailable.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        self.send(Request::Refresh, cx);
    }

    pub fn control_simulator(&mut self, command: SimCommand, cx: &mut Context<Self>) {
        self.send(Request::Sim(command), cx);
    }

    pub fn set_visible(&mut self, visible: bool, cx: &mut Context<Self>) {
        self.send(Request::SetVisible(visible), cx);
    }

    fn send(&mut self, request: Request, cx: &mut Context<Self>) {
        if self.requests.unbounded_send(request).is_err() {
            self.disconnect(cx);
        }
    }

    fn apply(&mut self, update: Update, cx: &mut Context<Self>) {
        match update {
            Update::Backend(BackendEvent::Snapshot(snapshot)) => {
                if snapshot.revision <= self.snapshot.revision {
                    return;
                }
                self.snapshot = snapshot;
            }
            Update::Backend(BackendEvent::OperationFinished { id, result }) => {
                let Some(pending) = self.pending.take_if(|pending| pending.id == id) else {
                    return;
                };
                self.failure = result.err().map(|error| FailedOperation {
                    command: pending.command,
                    error,
                });
            }
            Update::Sim(status) => self.simulator = Some(status),
        }
        cx.notify();
    }

    fn disconnect(&mut self, cx: &mut Context<Self>) {
        self.connected = false;
        self.pending = None;
        cx.notify();
    }

    #[cfg(test)]
    pub fn stop_backend(&mut self) {
        self._backend = Task::ready(());
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::Cell, rc::Rc, time::Duration};

    use gpui::{Entity, TestAppContext};
    use twing_core::{ChargeLevel, ChargeStatus, Speed};

    use super::*;

    const WRITE_TIME: Duration = Duration::from_millis(400);

    fn level(percent: u8) -> ChargeLevel {
        ChargeLevel::new(percent).unwrap()
    }

    fn store(cx: &mut TestAppContext, percent: u8) -> Entity<HardwareStore> {
        cx.new(|cx| HardwareStore::simulated(Simulator::new(percent, level(80), true), cx))
    }

    fn pass(cx: &mut TestAppContext, time: Duration) {
        cx.run_until_parked();
        cx.executor().advance_clock(time);
        cx.run_until_parked();
    }

    fn count_notifications(
        store: &Entity<HardwareStore>,
        cx: &mut TestAppContext,
    ) -> Rc<Cell<u32>> {
        let count = Rc::new(Cell::new(0));
        let counter = count.clone();
        cx.update(|cx| {
            cx.observe(store, move |_, _| counter.set(counter.get() + 1))
                .detach();
        });
        count
    }

    #[gpui::test]
    fn bat_002_requested_limit_is_pending_until_confirmed(cx: &mut TestAppContext) {
        let store = store(cx, 80);
        let command = Command::SetLimit(level(60));
        store.update(cx, |store, cx| store.submit(command, cx));
        pass(cx, Duration::from_millis(200));
        store.read_with(cx, |store, _| {
            assert_eq!(store.pending().map(|p| p.command), Some(command));
            assert_eq!(store.snapshot().limit(), Some(level(80)));
            assert!(!store.can_submit(), "BAT-005");
        });
        pass(cx, WRITE_TIME);
        store.read_with(cx, |store, _| {
            assert_eq!(store.pending(), None);
            assert_eq!(store.failure(), None);
            assert_eq!(store.snapshot().limit(), Some(level(60)));
        });
    }

    #[gpui::test]
    fn bat_003_failure_is_kept_and_can_be_retried(cx: &mut TestAppContext) {
        let store = store(cx, 80);
        store.update(cx, |store, cx| {
            store.control_simulator(SimCommand::FailNextWrite(true), cx);
            store.submit(Command::SetLimit(level(60)), cx);
        });
        pass(cx, WRITE_TIME);
        store.update(cx, |store, cx| {
            assert_eq!(store.snapshot().limit(), Some(level(80)));
            assert_eq!(
                store.failure().map(|f| f.error.clone()),
                Some(OpError::WriteFailed)
            );
            store.retry(cx);
        });
        pass(cx, WRITE_TIME);
        store.read_with(cx, |store, _| {
            assert_eq!(store.failure(), None);
            assert_eq!(store.snapshot().limit(), Some(level(60)));
        });
    }

    #[gpui::test]
    fn perf_010_no_notifications_when_nothing_changes(cx: &mut TestAppContext) {
        let store = store(cx, 80);
        let count = count_notifications(&store, cx);
        pass(cx, Duration::from_secs(3600));
        assert_eq!(count.get(), 0);
    }

    #[gpui::test]
    fn perf_011_hidden_window_catches_up_when_shown(cx: &mut TestAppContext) {
        let store = store(cx, 64);
        store.update(cx, |store, cx| {
            store.control_simulator(SimCommand::SetSpeed(Speed::Fast), cx);
            store.set_visible(false, cx);
        });
        cx.run_until_parked();
        let count = count_notifications(&store, cx);
        pass(cx, Duration::from_secs(300));
        assert_eq!(count.get(), 0);

        store.update(cx, |store, cx| store.set_visible(true, cx));
        cx.run_until_parked();
        store.read_with(cx, |store, _| {
            let battery = &store.snapshot().battery;
            assert_eq!(battery.percent, Some(80));
            assert_eq!(battery.status, Some(ChargeStatus::NotCharging));
        });
    }

    #[gpui::test]
    fn hidden_window_still_finishes_a_write(cx: &mut TestAppContext) {
        let store = store(cx, 80);
        store.update(cx, |store, cx| {
            store.submit(Command::SetLimit(level(60)), cx);
            store.set_visible(false, cx);
        });
        pass(cx, WRITE_TIME);
        store.read_with(cx, |store, _| {
            assert_eq!(store.snapshot().limit(), Some(level(60)));
        });
    }

    #[gpui::test]
    fn stopped_backend_disables_changes(cx: &mut TestAppContext) {
        let store = store(cx, 80);
        store.update(cx, |store, cx| {
            store.submit(Command::SetLimit(level(60)), cx);
            store.stop_backend();
        });
        cx.run_until_parked();
        store.read_with(cx, |store, _| {
            assert!(!store.is_connected());
            assert!(!store.can_submit());
            assert_eq!(store.pending(), None);
        });
    }
}
