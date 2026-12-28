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
}

/// Complete confirmed state. Later snapshots have a higher revision.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub revision: u64,
    pub battery: Battery,
    pub power_source: PowerSource,
    pub charge_limit: ChargeLimit,
    pub policy: PolicyState,
    pub capabilities: Vec<Capability>,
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
