//! The real laptop: the charge limit through `twingd`, battery readings
//! through UPower. Follows signals and never polls.

use std::collections::HashMap;

use futures::{
    FutureExt, StreamExt,
    channel::mpsc::{self, UnboundedReceiver, UnboundedSender},
    pin_mut, select_biased, stream,
};
use twing_client::{Change, Client, Error, Status, owner_changes};
use twing_core::{
    BackendEvent, Battery, ChargeControl, ChargeLevel, ChargeLimit, ChargeStatus, Command, OpError,
    OperationId, PolicyState, PowerSource, Snapshot, TopUpPhase,
};
use zbus::{
    Connection, MatchRule, Message, MessageStream, OwnedObjectPath, OwnedVariant, Variant,
    connection, message::Type,
};

use crate::backend::{Request, Update};

const UPOWER: &str = "org.freedesktop.UPower";
const UPOWER_PATH: &str = "/org/freedesktop/UPower";
const UPOWER_DEVICE: &str = "org.freedesktop.UPower.Device";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";

/// What is known before the first answers arrive.
pub fn unknown() -> Snapshot {
    Snapshot {
        revision: 0,
        battery: Battery::default(),
        power_source: None,
        charge: Err("waiting for twingd".to_owned()),
        capabilities: Vec::new(),
    }
}

/// Part of the state, or the end of an operation.
#[derive(Debug)]
enum Part {
    Charge(Result<ChargeControl, String>),
    Battery(Battery, Option<PowerSource>),
    Finished(OperationId, Result<(), OpError>),
}

enum BatteryRequest {
    Refresh,
    SetVisible(bool),
}

/// Runs until either channel closes. `bus` is called again to reconnect.
pub async fn run(
    bus: impl Fn() -> connection::Builder<'static>,
    mut requests: UnboundedReceiver<Request>,
    updates: UnboundedSender<Update>,
) {
    let mut view = View {
        last: unknown(),
        operation: None,
        visible: true,
        updates,
    };
    loop {
        let reason = match Client::connect_to(bus()).await {
            Ok(client) => {
                if session(&client, &mut requests, &mut view).await.is_none() {
                    return;
                }
                "the connection to the system bus was lost".to_owned()
            }
            Err(error) => reason(error),
        };
        if view.disconnected(&reason).is_none() {
            return;
        }
        // Reconnect only when the user asks.
        loop {
            match requests.next().await {
                None => return,
                Some(Request::Refresh) => break,
                Some(Request::SetVisible(visible)) => view.visible = visible,
                Some(Request::Command(id, _)) => {
                    let result = Err(OpError::Unavailable(reason.clone()));
                    if view.apply(Part::Finished(id, result)).is_none() {
                        return;
                    }
                }
                Some(Request::Sim(_)) => {}
            }
        }
    }
}

/// Combines the parts into snapshots.
struct View {
    last: Snapshot,
    /// The operation without a result yet.
    operation: Option<OperationId>,
    visible: bool,
    updates: UnboundedSender<Update>,
}

impl View {
    /// Returns `None` when nobody listens any more.
    fn apply(&mut self, part: Part) -> Option<()> {
        let mut new = self.last.clone();
        match part {
            Part::Charge(charge) => new.charge = charge,
            Part::Battery(battery, power_source) => {
                new.battery = battery;
                new.power_source = power_source;
            }
            Part::Finished(id, result) => {
                self.operation = None;
                return self.send(BackendEvent::OperationFinished { id, result });
            }
        }
        if new == self.last {
            return Some(());
        }
        new.revision += 1;
        self.last = new.clone();
        self.send(BackendEvent::Snapshot(new))
    }

    fn disconnected(&mut self, reason: &str) -> Option<()> {
        self.apply(Part::Battery(Battery::default(), None))?;
        self.apply(Part::Charge(Err(reason.to_owned())))?;
        match self.operation {
            Some(id) => self.apply(Part::Finished(id, Err(OpError::NoAnswer))),
            None => Some(()),
        }
    }

    fn send(&self, event: BackendEvent) -> Option<()> {
        self.updates.unbounded_send(Update::Backend(event)).ok()
    }
}

/// Returns `None` when the UI is gone and `Some` when the connection is.
async fn session(
    client: &Client,
    requests: &mut UnboundedReceiver<Request>,
    view: &mut View,
) -> Option<()> {
    let (to_charge, charge_requests) = mpsc::unbounded();
    let (to_battery, battery_requests) = mpsc::unbounded();
    let (part_tx, mut parts) = mpsc::unbounded();
    // Separate, so that a slow daemon does not delay battery readings.
    let charge = follow_charge(client, charge_requests, part_tx.clone()).fuse();
    let battery =
        follow_battery(client.connection(), battery_requests, view.visible, part_tx).fuse();
    pin_mut!(charge, battery);

    loop {
        select_biased! {
            part = parts.next() => view.apply(part?)?,
            request = requests.next() => match request? {
                Request::Command(id, command) => {
                    view.operation = Some(id);
                    let _ = to_charge.unbounded_send(Some((id, command)));
                }
                Request::Refresh => {
                    let _ = to_charge.unbounded_send(None);
                    let _ = to_battery.unbounded_send(BatteryRequest::Refresh);
                }
                Request::SetVisible(visible) => {
                    view.visible = visible;
                    let _ = to_battery.unbounded_send(BatteryRequest::SetVisible(visible));
                }
                Request::Sim(_) => {}
            },
            _ = charge => break,
            _ = battery => break,
        }
    }
    while let Ok(part) = parts.try_recv() {
        view.apply(part)?;
    }
    Some(())
}

/// Performs commands and reads the state after every change. `None` as a
/// request means only reading. Ends with the connection.
async fn follow_charge(
    client: &Client,
    mut requests: UnboundedReceiver<Option<(OperationId, Command)>>,
    parts: UnboundedSender<Part>,
) -> Option<()> {
    let send = |part| parts.unbounded_send(part).ok();
    let state = |status| Part::Charge(charge_control(status));
    let mut changes = client.changes().await.ok()?.fuse();
    send(state(client.status().await))?;
    loop {
        select_biased! {
            request = requests.next() => match request? {
                Some((id, command)) => {
                    let result = client.change(change(command)).await.map_err(operation_error);
                    if result == Err(OpError::NoAnswer) {
                        // Reading may take just as long.
                        send(Part::Finished(id, result))?;
                        send(state(client.status_if_running().await))?;
                    } else {
                        send(state(client.status_if_running().await))?;
                        send(Part::Finished(id, result))?;
                    }
                }
                None => send(state(client.status().await))?,
            },
            change = changes.next() => {
                change?;
                // One reading covers everything that has arrived.
                while let Some(change) = changes.next().now_or_never() {
                    change?;
                }
                // Must not start a daemon that has just been stopped.
                send(state(client.status_if_running().await))?;
            }
        }
    }
}

fn change(command: Command) -> Change {
    match command {
        Command::SetLimit(level) => Change::SetLimit(level.percent()),
        Command::StartTopUp => Change::StartFullCharge,
        Command::CancelTopUp => Change::CancelFullCharge,
        Command::RetryRestore => Change::RetryRestore,
    }
}

fn operation_error(error: Error) -> OpError {
    match error {
        Error::NotAuthorized => OpError::NotAuthorized,
        Error::NoAnswer => OpError::NoAnswer,
        Error::InvalidValue(text) | Error::Other(text) => OpError::Other(text),
        error @ (Error::NoBus(_) | Error::NotRunning) => OpError::Unavailable(reason(error)),
    }
}

fn reason(error: Error) -> String {
    match error {
        Error::NoBus(text) => format!("the system bus cannot be reached: {text}"),
        Error::NotRunning => "twingd is not running".to_owned(),
        Error::NoAnswer => "twingd did not answer".to_owned(),
        Error::NotAuthorized => OpError::NotAuthorized.to_string(),
        Error::InvalidValue(text) | Error::Other(text) => text,
    }
}

fn charge_control(status: Result<Status, Error>) -> Result<ChargeControl, String> {
    let status = status.map_err(reason)?;
    if status.state == "unavailable" {
        return Err(status.problem);
    }
    let level = |percent: u8| {
        ChargeLevel::new(percent)
            .filter(|level| level.percent() != 0)
            .ok_or_else(|| format!("twingd reports a limit of {percent}%"))
    };
    let current = level(status.limit)?;
    let wanted = level(status.wanted)?;
    let mut warning = Some(status.problem).filter(|problem| !problem.is_empty());
    let policy = match status.state.as_str() {
        "limited" => PolicyState::Limited,
        "waiting-for-ac" => PolicyState::TopUp {
            restore: wanted,
            phase: TopUpPhase::WaitingForAc,
        },
        "full-charge" => PolicyState::TopUp {
            restore: wanted,
            phase: TopUpPhase::Active,
        },
        "restoring" => PolicyState::Restoring { target: wanted },
        "restore-failed" => PolicyState::RestoreFailed {
            target: wanted,
            error: OpError::Other(
                warning
                    .take()
                    .unwrap_or_else(|| "unknown reason".to_owned()),
            ),
        },
        other => return Err(format!("twingd reports the unknown state “{other}”")),
    };
    Ok(ChargeControl {
        limit: ChargeLimit {
            current,
            supported: status
                .supported
                .into_iter()
                .filter_map(ChargeLevel::new)
                .collect(),
        },
        policy,
        warning,
    })
}

enum Signal {
    Upower(Message),
    /// Whether UPower is running now.
    Running(bool),
}

/// Reads the battery at the start, after signals and when shown again. Ends
/// with the connection.
async fn follow_battery(
    connection: &Connection,
    mut requests: UnboundedReceiver<BatteryRequest>,
    mut visible: bool,
    parts: UnboundedSender<Part>,
) -> Option<()> {
    let send = |(battery, source)| parts.unbounded_send(Part::Battery(battery, source)).ok();
    let mut signals = upower_signals(connection).await.ok()?.fuse();
    let mut upower = Upower {
        connection,
        battery: None,
    };
    if visible {
        send(upower.read().await)?;
    }
    loop {
        let read = select_biased! {
            request = requests.next() => match request? {
                BatteryRequest::Refresh => true,
                BatteryRequest::SetVisible(value) => {
                    visible = value;
                    true
                }
            },
            signal = signals.next() => match signal? {
                Signal::Running(false) => {
                    upower.battery = None;
                    send((Battery::default(), None))?;
                    false
                }
                Signal::Running(true) => true,
                Signal::Upower(message) => upower.concerns(&message),
            },
        };
        if read && visible {
            send(upower.read().await)?;
        }
    }
}

async fn upower_signals(
    connection: &Connection,
) -> zbus::Result<impl stream::Stream<Item = Signal> + Unpin + use<>> {
    let rule = MatchRule::builder()
        .msg_type(Type::Signal)
        .sender(UPOWER)
        .path_namespace(UPOWER_PATH)
        .build()?;
    let upower = MessageStream::for_match_rule(rule, connection, None).await?;
    let owner = owner_changes(connection, UPOWER).await?;
    let owner = owner.filter_map(|message| {
        let running = message.ok().and_then(|message| {
            let body = message.body();
            let (_, _, new): (&str, &str, &str) = body.deserialize().ok()?;
            Some(Signal::Running(!new.is_empty()))
        });
        std::future::ready(running)
    });
    let upower = upower.filter_map(|message| std::future::ready(message.ok().map(Signal::Upower)));
    Ok(stream::select(upower, owner))
}

struct Upower<'a> {
    connection: &'a Connection,
    /// The laptop's own battery, once found.
    battery: Option<OwnedObjectPath>,
}

impl Upower<'_> {
    /// Whether a signal is about the laptop's battery or power source. Mice
    /// and headsets send signals too.
    fn concerns(&mut self, signal: &Message) -> bool {
        let header = signal.header();
        let Some(path) = header.path() else {
            return false;
        };
        if path.as_str() == UPOWER_PATH {
            if header
                .member()
                .is_some_and(|member| member.as_str() != "PropertiesChanged")
            {
                // A device was added or removed.
                self.battery = None;
            }
            return true;
        }
        self.battery
            .as_ref()
            .is_some_and(|battery| battery.as_str() == path.as_str())
    }

    async fn read(&mut self) -> (Battery, Option<PowerSource>) {
        let source = match self.on_battery().await {
            Ok(true) => Some(PowerSource::Battery),
            Ok(false) => Some(PowerSource::Ac),
            Err(error) => {
                tracing::debug!("cannot read the power source: {error}");
                None
            }
        };
        let battery = self.battery().await.unwrap_or_else(|error| {
            tracing::debug!("cannot read the battery: {error}");
            self.battery = None;
            None
        });
        (battery.unwrap_or_default(), source)
    }

    async fn on_battery(&self) -> zbus::Result<bool> {
        let reply = self
            .call(UPOWER_PATH, PROPERTIES, "Get", &(UPOWER, "OnBattery"))
            .await?;
        let body = reply.body();
        let value: Variant<'_> = body.deserialize()?;
        value.try_into()
    }

    async fn battery(&mut self) -> zbus::Result<Option<Battery>> {
        if let Some(path) = &self.battery {
            return Ok(battery(&self.properties(path).await?));
        }
        let reply = self
            .call(UPOWER_PATH, UPOWER, "EnumerateDevices", &())
            .await?;
        let paths: Vec<OwnedObjectPath> = reply.body().deserialize()?;
        for path in paths {
            if let Some(battery) = battery(&self.properties(&path).await?) {
                self.battery = Some(path);
                return Ok(Some(battery));
            }
        }
        Ok(None)
    }

    async fn properties(&self, path: &OwnedObjectPath) -> zbus::Result<Properties> {
        self.call(path.as_str(), PROPERTIES, "GetAll", &(UPOWER_DEVICE,))
            .await?
            .body()
            .deserialize()
    }

    async fn call<B: zbus::export::serde::Serialize + zbus::DynamicType>(
        &self,
        path: &str,
        interface: &str,
        method: &str,
        body: &B,
    ) -> zbus::Result<Message> {
        self.connection
            .call_method(Some(UPOWER), path, Some(interface), method, body)
            .await
    }
}

type Properties = HashMap<String, OwnedVariant>;

/// Returns `None` unless the device is a battery that powers the laptop.
fn battery(properties: &Properties) -> Option<Battery> {
    const BATTERY: u32 = 2;
    let get = |name: &str| properties.get(name);
    let number = |name: &str| f64::try_from(get(name)?.try_clone().ok()?).ok();
    let flag = |name: &str| bool::try_from(get(name)?.try_clone().ok()?).ok();
    let code = |name: &str| u32::try_from(get(name)?.try_clone().ok()?).ok();
    if code("Type") != Some(BATTERY) || flag("PowerSupply") != Some(true) {
        return None;
    }
    // UPower reports 0 for energies it does not know.
    let energy = |name| milli(number(name)?).filter(|mwh| *mwh != 0);
    let full = energy("EnergyFull");
    Some(Battery {
        percent: number("Percentage").and_then(whole_percent),
        status: match code("State") {
            Some(1) => Some(ChargeStatus::Charging),
            Some(2) => Some(ChargeStatus::Discharging),
            Some(4) => Some(ChargeStatus::Full),
            // Waiting to charge or discharge, for example at the limit.
            Some(5 | 6) => Some(ChargeStatus::NotCharging),
            _ => None,
        },
        power_mw: number("EnergyRate").and_then(milli),
        // An empty battery has no energy, but only a known one can be empty.
        energy_now_mwh: full.and(number("Energy").and_then(milli)),
        energy_full_mwh: full,
        energy_design_mwh: energy("EnergyFullDesign"),
        cycles: get("ChargeCycles")
            .and_then(|cycles| i32::try_from(cycles.try_clone().ok()?).ok())
            .and_then(|cycles| u32::try_from(cycles).ok()),
    })
}

fn milli(value: f64) -> Option<u32> {
    let milli = (value.abs() * 1000.).round();
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "checked"
    )]
    (milli <= f64::from(u32::MAX)).then_some(milli as u32)
}

fn whole_percent(value: f64) -> Option<u8> {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "checked"
    )]
    (0. ..=100.).contains(&value).then_some(value.round() as u8)
}

#[cfg(test)]
mod tests;
