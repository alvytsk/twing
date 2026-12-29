use crate::{Battery, Capability, ChargeLevel, ChargeLimit, PolicyState, PowerSource};

/// Identifies one user operation from request to result.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct OperationId(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    SetLimit(ChargeLevel),
    StartTopUp,
    CancelTopUp,
    RetryRestore,
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum OpError {
    #[error("the hardware does not support {0}")]
    InvalidValue(ChargeLevel),
    #[error("not possible in the current state")]
    NotApplicable,
    #[error("another change is still in progress")]
    Busy,
    #[error("the hardware rejected the change")]
    WriteFailed,
    #[error("the hardware reports {actual} instead of the requested value")]
    VerifyMismatch { actual: ChargeLevel },
    #[error("only root and the user of the active local session may do this")]
    NotAuthorized,
    /// The request may or may not have been carried out.
    #[error("twingd did not answer, so the result is unknown")]
    NoAnswer,
    #[error("{0}")]
    Unavailable(String),
    /// Reported by the daemon as text only.
    #[error("{0}")]
    Other(String),
}

/// The charge limit and what the policy does with it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChargeControl {
    pub limit: ChargeLimit,
    pub policy: PolicyState,
    /// A problem that does not prevent control, such as a second owner.
    pub warning: Option<String>,
}

/// Complete confirmed state. Later snapshots have a higher revision.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub revision: u64,
    pub battery: Battery,
    pub power_source: Option<PowerSource>,
    /// The reason if the limit cannot be controlled.
    pub charge: Result<ChargeControl, String>,
    pub capabilities: Vec<Capability>,
}

impl Snapshot {
    pub fn limit(&self) -> Option<ChargeLevel> {
        Some(self.charge.as_ref().ok()?.limit.current)
    }

    pub fn policy(&self) -> Option<&PolicyState> {
        Some(&self.charge.as_ref().ok()?.policy)
    }
}

/// A snapshot that reflects an operation always precedes its result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BackendEvent {
    Snapshot(Snapshot),
    OperationFinished {
        id: OperationId,
        result: Result<(), OpError>,
    },
}
