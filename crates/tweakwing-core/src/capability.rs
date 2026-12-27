use std::borrow::Cow;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Feature {
    ChargeLimit,
    CycleCount,
    FanSpeed,
}

/// Whether a feature can be used now. Further states arrive with real hardware.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Availability {
    ReadWrite,
    ReadOnly,
    Unsupported { reason: Cow<'static, str> },
}

/// How well a feature's behaviour is known, independent of availability.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Evidence {
    Verified,
    Unverified,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Capability {
    pub feature: Feature,
    pub availability: Availability,
    pub evidence: Evidence,
    pub source: Cow<'static, str>,
}
