//! The D-Bus interface. It authorizes callers and passes commands on.

use std::{
    borrow::Cow,
    collections::HashMap,
    sync::{Arc, Mutex, PoisonError},
};

use futures::channel::{mpsc::UnboundedSender, oneshot};
use twing_core::{ChargeLevel, Command, OpError};
use zbus::{
    Connection, DBusError, Variant, fdo, interface, message::Header, names::InterfaceName,
    object_server::SignalEmitter,
};

use crate::{
    engine::{Event, Failure, State, View},
    polkit,
};

pub const NAME: &str = "io.github.alvytsk.Twing";
pub const PATH: &str = "/io/github/alvytsk/Twing";
const INTERFACE: &str = "io.github.alvytsk.Twing.Charge1";

#[derive(Debug, DBusError)]
#[zbus(prefix = "io.github.alvytsk.Twing.Error")]
pub enum Error {
    #[zbus(error)]
    ZBus(zbus::Error),
    NotAuthorized(String),
    Unavailable(String),
    InvalidValue(String),
    NotApplicable(String),
    Busy(String),
    WriteFailed(String),
    VerifyMismatch(String),
}

impl From<Failure> for Error {
    fn from(failure: Failure) -> Self {
        match failure {
            Failure::Unavailable(reason) => Self::Unavailable(reason),
            Failure::Operation(error) => {
                let text = error.to_string();
                match error {
                    OpError::InvalidValue(_) => Self::InvalidValue(text),
                    OpError::NotApplicable => Self::NotApplicable(text),
                    OpError::Busy => Self::Busy(text),
                    OpError::NotAuthorized => Self::NotAuthorized(text),
                    OpError::Unavailable(_) => Self::Unavailable(text),
                    OpError::WriteFailed | OpError::NoAnswer | OpError::Other(_) => {
                        Self::WriteFailed(text)
                    }
                    OpError::VerifyMismatch { .. } => Self::VerifyMismatch(text),
                }
            }
        }
    }
}

/// The state shown to clients, shared with the main loop.
#[derive(Clone, Default)]
pub struct Shown(Arc<Mutex<View>>);

impl Shown {
    fn get(&self) -> View {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Shows a new state and sends everything that changed in one signal.
    pub async fn update(&self, connection: &Connection, new: View) -> zbus::Result<()> {
        let old = std::mem::replace(
            &mut *self.0.lock().unwrap_or_else(PoisonError::into_inner),
            new.clone(),
        );
        let mut changed = HashMap::new();
        if old.limit != new.limit {
            changed.insert("Limit", Variant::from(percent(new.limit)));
        }
        if old.wanted != new.wanted {
            changed.insert("WantedLimit", Variant::from(percent(new.wanted)));
        }
        if old.supported != new.supported {
            changed.insert("SupportedLevels", Variant::from(percents(&new.supported)));
        }
        if old.state != new.state {
            changed.insert("State", Variant::from(state_name(new.state)));
        }
        if old.problem != new.problem {
            changed.insert("Problem", Variant::from(new.problem));
        }
        if changed.is_empty() {
            return Ok(());
        }
        fdo::Properties::properties_changed(
            &SignalEmitter::new(connection, PATH)?,
            InterfaceName::try_from(INTERFACE)?,
            changed,
            Cow::Borrowed(&[]),
        )
        .await
    }
}

fn percent(level: Option<ChargeLevel>) -> u8 {
    level.map_or(0, ChargeLevel::percent)
}

fn percents(levels: &[ChargeLevel]) -> Vec<u8> {
    levels.iter().map(|level| level.percent()).collect()
}

fn state_name(state: State) -> &'static str {
    match state {
        State::Unavailable => "unavailable",
        State::Limited => "limited",
        State::WaitingForAc => "waiting-for-ac",
        State::FullCharge => "full-charge",
        State::Restoring => "restoring",
        State::RestoreFailed => "restore-failed",
    }
}

pub struct Charge {
    pub events: UnboundedSender<Event>,
    pub shown: Shown,
}

impl Charge {
    async fn run(&self, command: Command) -> Result<(), Error> {
        let stopped = || Error::Unavailable("the daemon is stopping".to_owned());
        let (reply, result) = oneshot::channel();
        self.events
            .unbounded_send(Event::Command(command, reply))
            .map_err(|_| stopped())?;
        Ok(result.await.map_err(|_| stopped())??)
    }
}

async fn authorize(connection: &Connection, header: &Header<'_>) -> Result<(), Error> {
    if polkit::is_authorized(connection, header).await {
        Ok(())
    } else {
        Err(Error::NotAuthorized(
            "not allowed to change the charge limit".to_owned(),
        ))
    }
}

/// Every method authorizes the caller before it does anything else (DMN-006).
#[interface(name = "io.github.alvytsk.Twing.Charge1")]
impl Charge {
    async fn set_limit(
        &self,
        level: u8,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<(), Error> {
        authorize(connection, &header).await?;
        let level = ChargeLevel::new(level)
            .ok_or_else(|| Error::InvalidValue(format!("{level} is not a percentage")))?;
        self.run(Command::SetLimit(level)).await
    }

    async fn start_full_charge(
        &self,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<(), Error> {
        authorize(connection, &header).await?;
        self.run(Command::StartTopUp).await
    }

    async fn cancel_full_charge(
        &self,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<(), Error> {
        authorize(connection, &header).await?;
        self.run(Command::CancelTopUp).await
    }

    async fn retry_restore(
        &self,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<(), Error> {
        authorize(connection, &header).await?;
        self.run(Command::RetryRestore).await
    }

    /// The confirmed limit in percent, or 0 if unavailable.
    #[zbus(property)]
    fn limit(&self) -> u8 {
        percent(self.shown.get().limit)
    }

    /// The limit outside full charge mode, or 0 if unavailable.
    #[zbus(property)]
    fn wanted_limit(&self) -> u8 {
        percent(self.shown.get().wanted)
    }

    #[zbus(property)]
    fn supported_levels(&self) -> Vec<u8> {
        percents(&self.shown.get().supported)
    }

    #[zbus(property)]
    fn state(&self) -> String {
        state_name(self.shown.get().state).to_owned()
    }

    /// Why something failed or conflicts, or empty.
    #[zbus(property)]
    fn problem(&self) -> String {
        self.shown.get().problem
    }
}
