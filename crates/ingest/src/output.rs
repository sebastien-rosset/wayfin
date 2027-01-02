//! The output guard: the rules of ADR-0013 for what may leave the engine on the boat's networks
//! (SPEC-0022).

use std::time::Duration;

use crate::n2k::course::{self, CourseValues};
use crate::n2k::pgn;
use crate::nmea0183::encode::{EncodeError, MAX_OUTPUT_LEN};
use crate::nmea0183::parse::Talker;
use crate::nmea0183::validate;

mod alerts;
mod frames;
pub use frames::Frames;
mod records;
mod relay;
pub use alerts::{AlertFormat, AlertLevel, AlertReport, carried_text};
pub use records::{RelayRecord, Written};
pub use relay::{
    EngineValues, Protocol, RelayKind, RelayValue, TransmissionValues, engine_warnings,
};

/// Where the slots of an engine's slower message start among those limited apart.
const SLOW: usize = 2;
/// How often at most that message is written for one engine (SPEC-0252).
const SLOW_INTERVAL: Duration = Duration::from_millis(500);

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
    /// NMEA 2000 cross track error, 129283.
    CrossTrackPgn,
    /// NMEA 2000 navigation data, 129284.
    NavigationPgn,
    /// NMEA 2000 route and waypoint names, 129285.
    RoutePgn,
    /// A measured value of another input, as a sentence or a message (SPEC-0160).
    Relay(RelayKind),
}

impl OutputKind {
    /// Every output of the active course; the relayed kinds are apart.
    pub const ALL: [OutputKind; 10] = [
        OutputKind::Apb,
        OutputKind::Rmb,
        OutputKind::Xte,
        OutputKind::Bwc,
        OutputKind::Bwr,
        OutputKind::Bod,
        OutputKind::Wpl,
        OutputKind::CrossTrackPgn,
        OutputKind::NavigationPgn,
        OutputKind::RoutePgn,
    ];

    /// The three letters of its sentence.
    fn formatter(self) -> &'static str {
        match self {
            OutputKind::Apb => "APB",
            OutputKind::Rmb => "RMB",
            OutputKind::Xte => "XTE",
            OutputKind::Bwc => "BWC",
            OutputKind::Bwr => "BWR",
            OutputKind::Bod => "BOD",
            OutputKind::Wpl => "WPL",
            // No sentence: none passes for them. The guard writes what it relays itself.
            OutputKind::CrossTrackPgn
            | OutputKind::NavigationPgn
            | OutputKind::RoutePgn
            | OutputKind::Relay(_) => "",
        }
    }

    /// The number of its NMEA 2000 message; `None` for a sentence.
    fn pgn(self) -> Option<u32> {
        match self {
            OutputKind::CrossTrackPgn => Some(course::CROSS_TRACK_ERROR),
            OutputKind::NavigationPgn => Some(course::NAVIGATION_DATA),
            OutputKind::RoutePgn => Some(course::ROUTE_INFORMATION),
            _ => None,
        }
    }

    /// An output an autopilot steers by: it shares the watchdog (ADR-0013 rule 2).
    pub fn autopilot(self) -> bool {
        match self {
            OutputKind::Wpl | OutputKind::RoutePgn => false,
            OutputKind::Relay(kind) => kind.autopilot(),
            _ => true,
        }
    }

    /// Whether silence on it raises a caution (ADR-0013 rule 4).
    fn watched(self) -> bool {
        // Ships and calls come when they come, and an engine is silent when it is off: silence on
        // them says nothing.
        self.autopilot()
            || matches!(self, OutputKind::Relay(kind) if !matches!(kind, RelayKind::Ais | RelayKind::Dsc | RelayKind::Engine))
    }

    /// Its place in [`OutputKind::ALL`], which the guard keeps a channel by.
    fn index(self) -> usize {
        match self {
            OutputKind::Apb => 0,
            OutputKind::Rmb => 1,
            OutputKind::Xte => 2,
            OutputKind::Bwc => 3,
            OutputKind::Bwr => 4,
            OutputKind::Bod => 5,
            OutputKind::Wpl => 6,
            OutputKind::CrossTrackPgn => 7,
            OutputKind::NavigationPgn => 8,
            OutputKind::RoutePgn => 9,
            OutputKind::Relay(kind) => 10 + kind as usize,
        }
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
    /// The shortest time between two sends of one relayed kind (SPEC-0160, Decision 4).
    pub relay_interval: Duration,
}

impl Default for OutputPolicy {
    fn default() -> Self {
        Self {
            talker: Talker::ECDIS,
            max_age: Duration::from_secs(2),
            watchdog: Duration::from_secs(5),
            autopilot_interval: Duration::from_secs(1),
            waypoint_interval: Duration::from_secs(10),
            relay_interval: Duration::from_millis(100),
        }
    }
}

/// Why a guard was not made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PolicyError {
    /// The talker is not one a plotter speaks as.
    NotOwnTalker(Talker),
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
    /// The encoder of a message refused.
    Unwritable,
    /// The encoder gave a sentence that is not the one asked for: another talker, another sentence, a
    /// bad checksum or too long.
    Rejected,
}

/// A sentence that the guard has allowed, without its line end.
///
/// Only the guard makes one, and it cannot be copied: what writes to a wire takes it by value, so
/// nothing but the guard can be written, and nothing twice (SPEC-0144).
#[derive(Debug, PartialEq, Eq)]
pub struct Sentence(String);

impl Sentence {
    /// Its text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// An NMEA 2000 message that the guard has allowed. As a [`Sentence`], only the guard makes one and it
/// cannot be copied (SPEC-0150).
#[derive(Debug, PartialEq, Eq)]
pub struct OutputMessage {
    pgn: u32,
    priority: u8,
    data: Vec<u8>,
}

impl OutputMessage {
    /// The parameter group number.
    pub fn pgn(&self) -> u32 {
        self.pgn
    }

    /// 0, the highest, to 7.
    pub fn priority(&self) -> u8 {
        self.priority
    }

    /// The payload.
    pub fn data(&self) -> &[u8] {
        &self.data
    }
}

/// What the guard allowed, as a connection writes it.
#[derive(Debug)]
pub enum Outgoing {
    /// A sentence of NMEA 0183.
    Sentence(Sentence),
    /// A message of NMEA 2000, for a gateway that takes whole messages.
    Message(OutputMessage),
    /// Frames of NMEA 2000, for a gateway that takes frames.
    Frames(Frames),
}

impl From<Frames> for Outgoing {
    fn from(frames: Frames) -> Self {
        Outgoing::Frames(frames)
    }
}

impl From<Sentence> for Outgoing {
    fn from(sentence: Sentence) -> Self {
        Outgoing::Sentence(sentence)
    }
}

impl From<OutputMessage> for Outgoing {
    fn from(message: OutputMessage) -> Self {
        Outgoing::Message(message)
    }
}

/// What to do with a value.
#[derive(Debug, PartialEq, Eq)]
pub enum Decision {
    /// Write this sentence.
    Send(Sentence),
    /// Send this message.
    Message(OutputMessage),
    /// Write nothing.
    Hold(Held),
}

/// A decision and what to tell the user about it.
#[derive(Debug, PartialEq, Eq)]
pub struct Outcome {
    /// What to do.
    pub decision: Decision,
    /// What to tell the user, if anything.
    pub notice: Option<Notice>,
}

/// The talkers a plotter may speak as: an electronic chart system, integrated instrumentation and
/// integrated navigation. Any other would pass for a device the plotter is not (ADR-0013 rule 3;
/// gpsd's table of talker IDs).
const OWN_TALKERS: [&str; 3] = ["EC", "II", "IN"];

/// What the guard knows of one output.
#[derive(Debug, Clone, Copy, Default)]
struct Channel {
    enabled: bool,
    /// When it was enabled: the watchdog counts from here until something is sent.
    since: Duration,
    last_sent: Option<Duration>,
    /// The same for each report of a kind that has several: the magnetic heading is the second, and
    /// an engine has one per message and engine.
    last_of: [Option<Duration>; 6],
    stopped: bool,
}

impl Channel {
    /// Marks the output stopped; the notice is only for the first time.
    fn stop(&mut self, kind: OutputKind, reason: StopReason) -> Option<Notice> {
        if self.stopped {
            return None;
        }
        self.stopped = true;
        Some(Notice::Stopped { kind, reason })
    }

    /// Marks something sent now.
    fn sent(&mut self, now: Duration, kind: OutputKind, decision: Decision) -> Outcome {
        self.last_sent = Some(now);
        let notice = std::mem::take(&mut self.stopped).then_some(Notice::Resumed { kind });
        Outcome { decision, notice }
    }
}

/// The rules of ADR-0013 for outputs, as one state machine. Time is an argument.
///
/// Nothing is remembered that could be sent later: a value is sent when it is submitted or it is gone.
#[derive(Debug, Clone)]
pub struct OutputGuard {
    policy: OutputPolicy,
    channels: [Channel; 21],
}

impl OutputGuard {
    /// A guard with every output off. The talker of the policy must be `EC`, `II` or `IN`.
    pub fn new(policy: OutputPolicy) -> Result<Self, PolicyError> {
        if !OWN_TALKERS.contains(&policy.talker.as_str()) {
            return Err(PolicyError::NotOwnTalker(policy.talker));
        }
        Ok(Self {
            policy,
            channels: [Channel::default(); 21],
        })
    }

    /// Switches an output on or off. Switching on starts its watchdog and forgets its last send;
    /// switching off forgets everything, and raises nothing.
    pub fn set_enabled(&mut self, now: Duration, kind: OutputKind, enabled: bool) {
        let channel = &mut self.channels[kind.index()];
        match (enabled, channel.enabled) {
            (true, false) => {
                *channel = Channel {
                    enabled: true,
                    since: now,
                    ..Channel::default()
                };
            }
            (false, _) => *channel = Channel::default(),
            (true, true) => {}
        }
    }

    /// Whether an output is on.
    pub fn is_enabled(&self, kind: OutputKind) -> bool {
        self.channels[kind.index()].enabled
    }

    /// The shortest time between two sends of an output.
    fn interval(&self, kind: OutputKind) -> Duration {
        if matches!(kind, OutputKind::Relay(_)) {
            self.policy.relay_interval
        } else if kind.autopilot() {
            self.policy.autopilot_interval
        } else {
            self.policy.waypoint_interval
        }
    }

    /// Decides what to do with a value whose oldest input is `age` old at time `now`. `encode` makes
    /// the sentence for the talker of the policy and is called only when it will be sent.
    pub fn submit(
        &mut self,
        now: Duration,
        kind: OutputKind,
        origin: Origin,
        age: Duration,
        encode: impl FnOnce(Talker) -> Result<String, EncodeError>,
    ) -> Outcome {
        let talker = self.policy.talker;
        let allowed = |channel: &mut Channel| match encode(talker) {
            _ if kind.pgn().is_some() => Err((Held::Rejected, StopReason::Invalid)),
            Err(error) => Err((Held::Encode(error), StopReason::Invalid)),
            Ok(text) if !is_the_sentence(&text, talker, kind) => {
                Err((Held::Rejected, StopReason::Invalid))
            }
            Ok(text) => Ok(channel.sent(now, kind, Decision::Send(Sentence(text)))),
        };
        self.judge(now, kind, origin, age, 0, allowed)
    }

    /// As [`submit`](Self::submit), for an output of NMEA 2000. `encode` gives the values, which the
    /// guard writes itself.
    pub fn submit_message<'a>(
        &mut self,
        now: Duration,
        kind: OutputKind,
        origin: Origin,
        age: Duration,
        encode: impl FnOnce() -> CourseValues<'a>,
    ) -> Outcome {
        let allowed = |channel: &mut Channel| {
            let Some(number) = kind.pgn() else {
                return Err((Held::Rejected, StopReason::Invalid));
            };
            // The bytes are written here, from values: none of the caller's reach the wire.
            let values = encode();
            let (of, written) = match values {
                CourseValues::CrossTrack { sid, to_port } => (
                    course::CROSS_TRACK_ERROR,
                    course::cross_track_error(sid, to_port),
                ),
                CourseValues::Route {
                    name,
                    origin,
                    destination,
                } => (
                    course::ROUTE_INFORMATION,
                    course::route_information(name, &origin, &destination),
                ),
                CourseValues::Navigation { sid, leg } => {
                    (course::NAVIGATION_DATA, course::navigation_data(sid, &leg))
                }
            };
            let priority = pgn::lookup(of).first().and_then(|row| row.priority);
            match (written, priority) {
                _ if of != number => Err((Held::Rejected, StopReason::Invalid)),
                (Ok(data), Some(priority)) => {
                    let message = OutputMessage {
                        pgn: of,
                        priority,
                        data,
                    };
                    Ok(channel.sent(now, kind, Decision::Message(message)))
                }
                _ => Err((Held::Unwritable, StopReason::Invalid)),
            }
        };
        self.judge(now, kind, origin, age, 0, allowed)
    }

    /// What holds for every output, whatever it sends: `allowed` is called only when something will
    /// be sent.
    fn judge(
        &mut self,
        now: Duration,
        kind: OutputKind,
        origin: Origin,
        age: Duration,
        slot: usize,
        allowed: impl FnOnce(&mut Channel) -> Result<Outcome, (Held, StopReason)>,
    ) -> Outcome {
        let interval = if kind == OutputKind::Relay(RelayKind::Engine) && slot >= SLOW {
            SLOW_INTERVAL
        } else {
            self.interval(kind)
        };
        let max_age = self.policy.max_age;
        let channel = &mut self.channels[kind.index()];
        let hold = |held, notice| Outcome {
            decision: Decision::Hold(held),
            notice,
        };
        if !channel.enabled {
            return hold(Held::Disabled, None);
        }
        if origin != Origin::Engine {
            return hold(Held::NotEngine, channel.stop(kind, StopReason::Origin));
        }
        if age > max_age {
            return hold(Held::Stale, channel.stop(kind, StopReason::Stale));
        }
        let last = channel.last_of.get(slot).copied().flatten();
        if last.is_some_and(|last| now.saturating_sub(last) < interval) {
            return hold(Held::TooSoon, None);
        }
        match allowed(channel) {
            Ok(outcome) => {
                if let Some(last) = channel.last_of.get_mut(slot) {
                    *last = Some(now);
                }
                outcome
            }
            Err((held, reason)) => hold(held, channel.stop(kind, reason)),
        }
    }

    /// Time passes: an enabled autopilot output that has sent nothing for the watchdog time stops, once.
    pub fn tick(&mut self, now: Duration) -> Vec<Notice> {
        let watchdog = self.policy.watchdog;
        let mut notices = Vec::new();
        let relayed = RelayKind::ALL.map(OutputKind::Relay);
        for kind in OutputKind::ALL.into_iter().chain(relayed) {
            let channel = &mut self.channels[kind.index()];
            if !channel.enabled || !kind.watched() {
                continue;
            }
            let since = channel.last_sent.unwrap_or(channel.since);
            if now.saturating_sub(since) >= watchdog {
                notices.extend(channel.stop(kind, StopReason::Silent));
            }
        }
        notices
    }
}

/// Whether `text` is the sentence of `kind` from `talker`: `$`, the talker and the formatter, a comma, a
/// right checksum, no line end and at most [`MAX_OUTPUT_LEN`] characters (SPEC-0022, criterion 23).
fn is_the_sentence(text: &str, talker: Talker, kind: OutputKind) -> bool {
    let start = format!("${}{},", talker.as_str(), kind.formatter());
    text.len() <= MAX_OUTPUT_LEN
        && text.starts_with(&start)
        && validate(text).is_ok_and(|body| body.len() + 4 == text.len())
}

#[cfg(test)]
mod tests;
