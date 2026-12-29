//! The messages between the UI and a backend, and the simulator as a backend.

use std::{future, time::Duration};

use futures::{
    FutureExt, StreamExt,
    channel::mpsc::{UnboundedReceiver, UnboundedSender},
    future::Either,
    select_biased,
};
use gpui::BackgroundExecutor;
use twing_core::{BackendEvent, Command, OperationId, SimCommand, SimStatus, Simulator};

#[derive(Clone, Copy, Debug)]
pub enum Request {
    Command(OperationId, Command),
    /// Look again at what was unavailable. Sent only when the user asks.
    Refresh,
    Sim(SimCommand),
    /// Hidden windows need no battery updates; time is caught up when shown.
    SetVisible(bool),
}

#[derive(Clone, Debug)]
pub enum Update {
    Backend(BackendEvent),
    Sim(SimStatus),
}

/// Runs until either channel closes.
pub async fn run(
    mut simulator: Simulator,
    mut requests: UnboundedReceiver<Request>,
    updates: UnboundedSender<Update>,
    executor: BackgroundExecutor,
) {
    let mut visible = true;
    let mut last = executor.now();
    let mut status = simulator.status();

    loop {
        let mut wakeup = match next_wakeup(&simulator, visible) {
            Some(delay) => Either::Left(executor.timer(delay)),
            None => Either::Right(future::pending()),
        }
        .fuse();
        let request = select_biased! {
            request = requests.next() => match request {
                Some(request) => Some(request),
                None => return,
            },
            () = wakeup => None,
        };

        let now = executor.now();
        let mut events = simulator.advance(now.duration_since(last));
        last = now;
        match request {
            Some(Request::Command(id, command)) => events.extend(simulator.command(id, command)),
            Some(Request::Sim(command)) => events.extend(simulator.control(command)),
            Some(Request::SetVisible(value)) => visible = value,
            Some(Request::Refresh) | None => {}
        }

        let mut outgoing: Vec<_> = events.into_iter().map(Update::Backend).collect();
        if status != simulator.status() {
            status = simulator.status();
            outgoing.push(Update::Sim(status));
        }
        for update in outgoing {
            if updates.unbounded_send(update).is_err() {
                return;
            }
        }
    }
}

fn next_wakeup(simulator: &Simulator, visible: bool) -> Option<Duration> {
    simulator
        .next_wakeup()
        .filter(|_| visible || simulator.is_writing())
}
