//! The output guard: the rules of ADR-0013 for what may leave the engine on the boat's networks
//! (SPEC-0022).

use std::time::Duration;

use crate::nmea0183::encode::EncodeError;
use crate::nmea0183::parse::Talker;

/// The sentences that can be sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OutputKind {
    /// APB.
    Apb,
    /// RMB.
    Rmb,
    /// XTE.
    Xte,
    /// BWC.
    Bwc,
    /// BWR.
    Bwr,
    /// BOD.
    Bod,
    /// WPL.
    Wpl,
}

impl OutputKind {
    /// Every output.
    pub const ALL: [OutputKind; 7] = [
        OutputKind::Apb,
        OutputKind::Rmb,
        OutputKind::Xte,
        OutputKind::Bwc,
        OutputKind::Bwr,
        OutputKind::Bod,
        OutputKind::Wpl,
    ];

    /// An output an autopilot steers by: it shares the watchdog (ADR-0013 rule 2).
    pub fn autopilot(self) -> bool {
        !matches!(self, OutputKind::Wpl)
    }
}

/// Where a value came from (ADR-0013 rule 1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// Computed by engine code from live sensor data, routes and the performance model.
    Engine,
    /// A plugin.
    Plugin,
    /// An AI or language model.
    Ai,
    /// A replay or a simulation.
    Replay,
}

/// The numbers of the guard (SPEC-0022, Decision 5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutputPolicy {
    /// The talker of every sentence: the engine's own.
    pub talker: Talker,
    /// The oldest an input may be.
    pub max_age: Duration,
    /// How long an enabled autopilot output may send nothing before a caution.
    pub watchdog: Duration,
    /// The shortest time between two sends of an autopilot sentence.
    pub autopilot_interval: Duration,
    /// The shortest time between two sends of a waypoint.
    pub waypoint_interval: Duration,
}

impl Default for OutputPolicy {
    fn default() -> Self {
        Self {
            talker: Talker::ECDIS,
            max_age: Duration::ZERO,
            watchdog: Duration::ZERO,
            autopilot_interval: Duration::ZERO,
            waypoint_interval: Duration::ZERO,
        }
    }
}

/// Why a guard was not made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PolicyError {
    /// The talker is a sensor's or an autopilot's.
    SensorTalker(Talker),
}

/// Why an output stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopReason {
    /// An input was too old.
    Stale,
    /// A value was not the engine's.
    Origin,
    /// The encoder refused the value.
    Invalid,
    /// Nothing was sent for the watchdog time.
    Silent,
}

/// What the engine must tell the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Notice {
    /// An output stopped: raise a caution.
    Stopped {
        /// The output.
        kind: OutputKind,
        /// Why.
        reason: StopReason,
    },
    /// An output that had stopped is sending again.
    Resumed {
        /// The output.
        kind: OutputKind,
    },
}

/// Why nothing was sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Held {
    /// The output is not enabled.
    Disabled,
    /// The value is not the engine's.
    NotEngine,
    /// An input is too old.
    Stale,
    /// Too soon after the last send.
    TooSoon,
    /// The encoder refused.
    Encode(EncodeError),
}

/// What to do with a value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    /// Write this sentence (without its line end).
    Send(String),
    /// Write nothing.
    Hold(Held),
}

/// A decision and what to tell the user about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
    /// What to do.
    pub decision: Decision,
    /// What to tell the user, if anything.
    pub notice: Option<Notice>,
}

/// The rules of ADR-0013 for outputs, as one state machine. Time is an argument.
#[derive(Debug, Clone)]
pub struct OutputGuard {
    policy: OutputPolicy,
}

impl OutputGuard {
    /// A guard with every output off.
    pub fn new(policy: OutputPolicy) -> Result<Self, PolicyError> {
        Ok(Self { policy })
    }

    /// Switches an output on or off.
    pub fn set_enabled(&mut self, now: Duration, kind: OutputKind, enabled: bool) {
        let _ = (now, kind, enabled, &self.policy);
    }

    /// Whether an output is on.
    pub fn is_enabled(&self, kind: OutputKind) -> bool {
        let _ = kind;
        false
    }

    /// Decides what to do with a value `age` old at time `now`; `encode` makes the sentence for the
    /// talker of the policy and is called only when it will be sent.
    pub fn submit(
        &mut self,
        now: Duration,
        kind: OutputKind,
        origin: Origin,
        age: Duration,
        encode: impl FnOnce(Talker) -> Result<String, EncodeError>,
    ) -> Outcome {
        let _ = (now, kind, origin, age, encode);
        Outcome {
            decision: Decision::Hold(Held::Disabled),
            notice: None,
        }
    }

    /// Time passes: the watchdog.
    pub fn tick(&mut self, now: Duration) -> Vec<Notice> {
        let _ = now;
        Vec::new()
    }
}

#[cfg(test)]
mod tests;
