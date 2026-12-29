//! Calls to `twingd`. The interface is defined in `openspec/specs/charge-daemon`.

use std::{collections::HashMap, time::Duration};

use zbus::{
    Connection, DBusError, DynamicType, Message, OwnedVariant, connection, export::serde::Serialize,
};

use crate::{args::Change, text::Status};

const NAME: &str = "io.github.alvytsk.Twing";
const PATH: &str = "/io/github/alvytsk/Twing";
const INTERFACE: &str = "io.github.alvytsk.Twing.Charge1";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";

/// A write normally takes about 200 ms.
const TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug)]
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

pub struct Client(Connection);

impl Client {
    pub async fn connect() -> Result<Self, Error> {
        connection::Builder::system()
            .method_timeout(TIMEOUT)
            .build()
            .await
            .map(Self)
            .map_err(|error| Error::NoBus(error.to_string()))
    }

    /// Reads all properties in one call, so that they belong together.
    pub async fn status(&self) -> Result<Status, Error> {
        let reply = self.call(PROPERTIES, "GetAll", &(INTERFACE,)).await?;
        read_status(&reply)
            .map_err(|error| Error::Other(format!("unexpected answer from twingd: {error}")))
    }

    /// Returns after the daemon has finished the change.
    pub async fn change(&self, change: Change) -> Result<(), Error> {
        match change {
            Change::SetLimit(limit) => self.call(INTERFACE, "SetLimit", &(limit,)).await,
            Change::StartFullCharge => self.call(INTERFACE, "StartFullCharge", &()).await,
            Change::CancelFullCharge => self.call(INTERFACE, "CancelFullCharge", &()).await,
            Change::RetryRestore => self.call(INTERFACE, "RetryRestore", &()).await,
        }
        .map(drop)
    }

    async fn call<B: Serialize + DynamicType>(
        &self,
        interface: &str,
        method: &str,
        body: &B,
    ) -> Result<Message, Error> {
        self.0
            .call_method(Some(NAME), PATH, Some(interface), method, body)
            .await
            .map_err(classify)
    }
}

fn read_status(reply: &Message) -> zbus::Result<Status> {
    let body = reply.body();
    let mut properties: HashMap<String, OwnedVariant> = body.deserialize()?;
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
