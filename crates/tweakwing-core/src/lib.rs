//! Domain logic for Tweakwing. No UI, no I/O and no clock: time enters as input.

mod battery;
mod capability;
mod message;
mod policy;
mod sim;

pub use battery::{Battery, ChargeLevel, ChargeLimit, ChargeStatus, PowerSource};
pub use capability::{Availability, Capability, Evidence, Feature};
pub use message::{BackendEvent, Command, OpError, OperationId, Snapshot};
pub use policy::{ChargePolicy, Effects, PolicyState, TopUpPhase};
pub use sim::{SimCommand, SimStatus, Simulator, Speed};
