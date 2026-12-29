//! Calls to `twingd`. The interface is defined in `openspec/specs/charge-daemon`.
#![cfg(target_os = "linux")]

#[cfg(feature = "test-support")]
pub mod test_support;

use std::{collections::HashMap, time::Duration};

use futures::{Stream, StreamExt, future, stream};
use zbus::{
    Connection, DBusError, DynamicType, MatchRule, Message, MessageStream, OwnedVariant,
    connection, export::serde::Serialize, message::Type,
};

pub const NAME: &str = "io.github.alvytsk.Twing";
const PATH: &str = "/io/github/alvytsk/Twing";
const INTERFACE: &str = "io.github.alvytsk.Twing.Charge1";
const BUS: &str = "org.freedesktop.DBus";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";

/// A write normally takes about 200 ms.
const TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    SetLimit(u8),
    StartFullCharge,
    CancelFullCharge,
    RetryRestore,
}

/// The daemon's properties. A limit of 0 means unavailable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    pub limit: u8,
    pub wanted: u8,
    pub supported: Vec<u8>,
    pub state: String,
    pub problem: String,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    /// The system bus cannot be reached.
    NoBus(String),
    /// `twingd` is not running and could not be started.
    NotRunning,
    /// The request may or may not have been carried out.
    NoAnswer,
    NotAuthorized,
    InvalidValue(String),
    Other(String),
}

#[derive(Clone, Debug)]
pub struct Client(Connection);

impl Client {
    /// Connects to the system bus.
    pub async fn connect() -> Result<Self, Error> {
        Self::connect_to(connection::Builder::system()).await
    }

    pub async fn connect_to(bus: connection::Builder<'_>) -> Result<Self, Error> {
        bus.method_timeout(TIMEOUT)
            .build()
            .await
            .map(Self)
            .map_err(|error| Error::NoBus(error.to_string()))
    }

    pub fn connection(&self) -> &Connection {
        &self.0
    }

    /// Reads the state. Starts the daemon if it is installed but not running.
    pub async fn status(&self) -> Result<Status, Error> {
        self.read(NAME).await
    }

    /// Reads the state, but leaves a stopped daemon alone.
    pub async fn status_if_running(&self) -> Result<Status, Error> {
        let reply = self
            .call(BUS, "/org/freedesktop/DBus", BUS, "GetNameOwner", &(NAME,))
            .await?;
        let body = reply.body();
        let owner: &str = body
            .deserialize()
            .map_err(|error| Error::Other(error.to_string()))?;
        // Only a call to the well-known name can start the daemon.
        self.read(owner).await
    }

    /// Yields whenever the state may have changed, also when the daemon starts
    /// or stops. Ends with the bus connection.
    pub async fn changes(&self) -> Result<impl Stream<Item = ()> + Send + Unpin + use<>, Error> {
        let signals = async {
            let properties = MatchRule::builder()
                .msg_type(Type::Signal)
                .sender(NAME)
                .path(PATH)
                .interface(PROPERTIES)
                .member("PropertiesChanged")
                .build()?;
            zbus::Result::Ok(stream::select(
                MessageStream::for_match_rule(properties, &self.0, None).await?,
                owner_changes(&self.0, NAME).await?,
            ))
        };
        let signals = signals.await.map_err(classify)?;
        // The last item before the end is an error.
        Ok(signals.filter_map(|signal| future::ready(signal.ok().map(drop))))
    }

    /// Reads all properties in one call, so that they belong together.
    async fn read(&self, destination: &str) -> Result<Status, Error> {
        let reply = self
            .call(destination, PATH, PROPERTIES, "GetAll", &(INTERFACE,))
            .await?;
        read_status(&reply)
            .map_err(|error| Error::Other(format!("unexpected answer from twingd: {error}")))
    }

    /// Returns after the daemon has finished the change. Never repeats it.
    pub async fn change(&self, change: Change) -> Result<(), Error> {
        match change {
            Change::SetLimit(limit) => self.request("SetLimit", &(limit,)).await,
            Change::StartFullCharge => self.request("StartFullCharge", &()).await,
            Change::CancelFullCharge => self.request("CancelFullCharge", &()).await,
            Change::RetryRestore => self.request("RetryRestore", &()).await,
        }
    }

    async fn request<B: Serialize + DynamicType>(
        &self,
        method: &str,
        body: &B,
    ) -> Result<(), Error> {
        self.call(NAME, PATH, INTERFACE, method, body)
            .await
            .map(drop)
    }

    /// The time limit of the connection applies here. In zbus 6.9 it does not
    /// apply to calls with flags, such as "do not start the service".
    async fn call<B: Serialize + DynamicType>(
        &self,
        destination: &str,
        path: &str,
        interface: &str,
        method: &str,
        body: &B,
    ) -> Result<Message, Error> {
        self.0
            .call_method(Some(destination), path, Some(interface), method, body)
            .await
            .map_err(classify)
    }
}

/// Signals sent by the bus when `name` gets or loses its owner.
pub async fn owner_changes(connection: &Connection, name: &str) -> zbus::Result<MessageStream> {
    let rule = MatchRule::builder()
        .msg_type(Type::Signal)
        .sender(BUS)
        .interface(BUS)
        .member("NameOwnerChanged")
        .arg(0, name)
        .build()?;
    MessageStream::for_match_rule(rule, connection, None).await
}

fn read_status(reply: &Message) -> zbus::Result<Status> {
    let mut properties: HashMap<String, OwnedVariant> = reply.body().deserialize()?;
    let mut take = |name: &str| {
        properties
            .remove(name)
            .ok_or_else(|| zbus::Error::Failure(format!("{name} is missing")))
    };
    Ok(Status {
        limit: take("Limit")?.try_into()?,
        wanted: take("WantedLimit")?.try_into()?,
        supported: take("SupportedLevels")?.try_into()?,
        state: take("State")?.try_into()?,
        problem: take("Problem")?.try_into()?,
    })
}

fn classify(error: zbus::Error) -> Error {
    let (name, text) = match &error {
        zbus::Error::MethodError(name, text, _) => (name.to_string(), text.clone()),
        zbus::Error::FDO(error) => (
            error.name().to_string(),
            error.description().map(str::to_owned),
        ),
        // The time is up or the connection broke after the request was sent.
        zbus::Error::InputOutput(_) => return Error::NoAnswer,
        _ => return Error::Other(error.to_string()),
    };
    let text = text
        .filter(|text| !text.is_empty())
        .unwrap_or_else(|| name.clone());
    if let Some(own) = name.strip_prefix("io.github.alvytsk.Twing.Error.") {
        return match own {
            "NotAuthorized" => Error::NotAuthorized,
            "InvalidValue" => Error::InvalidValue(text),
            _ => Error::Other(text),
        };
    }
    match name.strip_prefix("org.freedesktop.DBus.Error.") {
        Some("ServiceUnknown" | "NameHasNoOwner") => Error::NotRunning,
        Some(start) if start.starts_with("Spawn.") => Error::NotRunning,
        Some("NoReply" | "Timeout" | "TimedOut") => Error::NoAnswer,
        _ => Error::Other(text),
    }
}
