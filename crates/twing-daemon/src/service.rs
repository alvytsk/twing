//! The main loop: one event at a time, writes on their own thread.

use std::{sync::Arc, thread};

use futures::{
    StreamExt,
    channel::mpsc::{UnboundedReceiver, UnboundedSender},
};
use zbus::Connection;

use crate::{
    bus::{Charge, NAME, PATH, Shown},
    engine::{Engine, Event},
    hardware::Hardware,
};

/// Applies the remembered limit, then serves clients until the bus closes.
pub async fn run<H: Hardware>(
    connection: &Connection,
    mut engine: Engine<H>,
    hardware: Arc<H>,
    events: UnboundedSender<Event>,
    mut incoming: UnboundedReceiver<Event>,
    ask_upower: UnboundedSender<()>,
) -> zbus::Result<()> {
    let shown = Shown::default();
    let charge = Charge {
        events: events.clone(),
        shown: shown.clone(),
    };
    connection.object_server().at(PATH, charge).await?;

    let mut next = Some(Event::Refresh);
    let mut named = false;
    while let Some(event) = next {
        if matches!(event, Event::Refresh) {
            let _ = ask_upower.unbounded_send(());
        }
        let output = engine.handle(event);
        if let Some(level) = output.write {
            let hardware = hardware.clone();
            let events = events.clone();
            thread::spawn(move || {
                let _ = events.unbounded_send(Event::WriteDone(hardware.write(level)));
            });
        }
        // Clients see the new state before the caller gets its reply.
        shown.update(connection, engine.view()).await?;
        for (reply, result) in output.replies {
            let _ = reply.send(result);
        }
        if !named {
            connection.request_name(NAME).await?;
            named = true;
        }
        next = incoming.next().await;
    }
    Ok(())
}
