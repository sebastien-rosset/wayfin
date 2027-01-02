//! Passing measured values from one input to another network (SPEC-0160): which new values go to
//! which connection, what comes back and is left out, and the caution when it cannot.
//! Pure: writing is the caller's.

use std::borrow::Cow;
use std::collections::BTreeSet;
use std::f64::consts::TAU;
use std::time::Duration;

use engine_api::{
    Basis, Content, Details, Freshness, Identity, Key, Monotonic, OutputFault, OutputState, Path,
    Priority, Quality, Reading, Record, SourceHealth, SourceId, Statement, Subject, Value,
};
use geodesy::Angle;
use ingest::output::{
    Decision, Notice, Outgoing, OutputGuard, OutputKind, OutputPolicy, Protocol, RelayKind,
    RelayValue, StopReason,
};
use navcore::alerts::{Alerts, Raise};
use navcore::store::Snapshot;
use transport::ConnectionId;

use super::course_output::Ready;
use records::Records;

mod engine;
mod records;
use super::course_output::fault;

/// The kind of the caution for a relay that stopped.
pub const RELAY_STOPPED: &str = "relay.stopped";

/// The producer of the caution.
const ORIGIN: engine_api::Origin = engine_api::Origin::Engine(Cow::Borrowed("relay"));

/// How long the relay has to be well before the caution ends.
const TROUBLE_HOLDS: Duration = Duration::from_secs(11);

/// How long after a path was written to a connection what that connection says of it is taken to be
/// the engine's own.
const ECHO: Duration = Duration::from_secs(3);

/// How far a value may be from the one written and still repeat it: a little over what the coarsest
/// sentence or message of its kind rounds it by (a tenth of a degree or of a knot, 0.0001 of a
/// minute), and a tenth of a foot for a depth that a box writes in feet.
const ANGLE_WITHIN: f64 = 0.002;
const SPEED_WITHIN: f64 = 0.06;
const DEPTH_WITHIN: f64 = 0.05;
const KELVIN_WITHIN: f64 = 0.11;
const DEGREES_WITHIN: f64 = 0.000_005;

const POSITION: &str = "navigation.position";
const COURSE: &str = "navigation.courseOverGroundTrue";
const SPEED_OVER_GROUND: &str = "navigation.speedOverGround";
const HEADING_TRUE: &str = "navigation.headingTrue";
const HEADING_MAGNETIC: &str = "navigation.headingMagnetic";
const DEPTH: &str = "environment.depth.belowTransducer";
const TO_SURFACE: &str = "environment.depth.surfaceToTransducer";
const TO_KEEL: &str = "environment.depth.transducerToKeel";
const SPEED_THROUGH_WATER: &str = "navigation.speedThroughWater";
const WIND_ANGLE: &str = "environment.wind.angleApparent";
const WIND_SPEED: &str = "environment.wind.speedApparent";
const WATER_TEMPERATURE: &str = "environment.water.temperature";
const RUDDER: &str = "steering.rudderAngle";

/// The path whose new value sends a kind.
fn kind_of(path: &str) -> Option<RelayKind> {
    Some(match path {
        POSITION => RelayKind::Position,
        COURSE => RelayKind::CogSog,
        HEADING_TRUE | HEADING_MAGNETIC => RelayKind::Heading,
        DEPTH => RelayKind::Depth,
        SPEED_THROUGH_WATER => RelayKind::Speed,
        WIND_ANGLE => RelayKind::Wind,
        WATER_TEMPERATURE => RelayKind::WaterTemperature,
        RUDDER => RelayKind::Rudder,
        _ if engine::field(path).is_some() => RelayKind::Engine,
        _ => return None,
    })
}

/// The paths that what is written for a kind can come back as.
fn echoes(kind: RelayKind) -> &'static [&'static str] {
    match kind {
        // The mode of the sentence comes back as a fix quality.
        RelayKind::Position => &[POSITION, "navigation.gnss.methodQuality"],
        RelayKind::CogSog => &[COURSE, SPEED_OVER_GROUND],
        RelayKind::Heading => &[HEADING_TRUE, HEADING_MAGNETIC],
        RelayKind::Depth => &[
            DEPTH,
            TO_SURFACE,
            TO_KEEL,
            "environment.depth.belowSurface",
            "environment.depth.belowKeel",
        ],
        RelayKind::Speed => &[SPEED_THROUGH_WATER],
        RelayKind::Wind => &[WIND_ANGLE, WIND_SPEED],
        RelayKind::WaterTemperature => &[WATER_TEMPERATURE],
        RelayKind::Rudder => &[RUDDER],
        // Records, not paths. An engine's values go out as messages that are the engine's own by
        // their address, and come from a bus that is not written to.
        RelayKind::Ais | RelayKind::Dsc | RelayKind::Engine => &[],
    }
}

/// A connection that values are passed to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub connection: ConnectionId,
    pub kinds: Vec<RelayKind>,
    pub protocol: Protocol,
    /// The connections on which what is written here may be heard, itself among them.
    pub hearers: Vec<usize>,
}

#[derive(Debug)]
struct Channel {
    target: Target,
    /// `None` only if the default policy were refused, and then nothing is ever sent.
    guard: Option<OutputGuard>,
    stopped: Vec<(OutputKind, StopReason)>,
    /// What has been written since the outputs were switched.
    sent: Vec<OutputKind>,
    /// When a write to it last failed.
    failed: Option<Monotonic>,
}

/// A new value that may be passed on at the next tick.
#[derive(Debug)]
struct Heard {
    from: usize,
    key: Key,
    source: SourceId,
    at: Monotonic,
}

/// The relaying of an engine.
#[derive(Debug, Default)]
pub struct Relay {
    channels: Vec<Channel>,
    heard: Vec<Heard>,
    /// AIS reports and calls (SPEC-0164).
    records: Records,
    /// The warnings of the fault codes on an engine's bus (SPEC-0252).
    warned: Vec<engine::Warned>,
    /// What was written to which connection in the last [`ECHO`].
    sent: Vec<(ConnectionId, Monotonic, RelayValue)>,
    /// A connection that is wanted is not there.
    orphaned: bool,
    /// Whether a log is being read, when nothing is passed on.
    replaying: bool,
    /// When something was last wrong.
    trouble: Option<Monotonic>,
    cautioned: bool,
    ready: Vec<Ready>,
}

pub(super) fn identity() -> Identity {
    Identity {
        kind: RELAY_STOPPED.into(),
        subject: Subject::OwnVessel,
        origin: ORIGIN,
    }
}

impl Relay {
    /// Chooses where values go. A target that stays as it was keeps what it has sent and what is
    /// wrong with it. `orphaned` says that a wanted connection is not open.
    pub fn choose(&mut self, targets: Vec<Target>, orphaned: bool) {
        let mut before = std::mem::take(&mut self.channels);
        self.channels = targets
            .into_iter()
            .map(
                |target| match before.iter().position(|channel| channel.target == target) {
                    Some(at) => before.swap_remove(at),
                    None => Channel {
                        target,
                        guard: OutputGuard::new(OutputPolicy::default()).ok(),
                        stopped: Vec::new(),
                        sent: Vec::new(),
                        failed: None,
                    },
                },
            )
            .collect();
        self.orphaned = orphaned;
        if self.channels.is_empty() {
            self.heard.clear();
            self.records.clear();
            self.sent.clear();
            self.ready.clear();
            self.trouble = None;
        }
    }

    /// Forgets a connection that is gone: its id may be given to another.
    pub fn removed(&mut self, connection: ConnectionId) {
        let index = usize::from(connection);
        let wanted = self.channels.len();
        self.channels.retain(|c| c.target.connection != connection);
        self.orphaned |= self.channels.len() != wanted;
        for channel in &mut self.channels {
            channel.target.hearers.retain(|&other| other != index);
        }
        self.sent.retain(|&(to, _, _)| to != connection);
        self.records.removed(connection);
        self.heard.retain(|heard| heard.from != index);
        self.ready.retain(|ready| ready.connection != connection);
    }

    /// Takes the statements of a line of connection `from`: leaves out those that are the engine's
    /// own coming back, and notes those that may be passed on. An engine's values are taken only
    /// from a connection that is on its own bus (SPEC-0252).
    pub fn hear(
        &mut self,
        from: usize,
        at: Monotonic,
        engine_bus: bool,
        statements: &mut Vec<Statement>,
    ) {
        if self.channels.is_empty() {
            return;
        }
        self.drop_echo(from, at, statements);
        for statement in statements.iter() {
            let Content::Value { path, .. } = &statement.content else {
                continue;
            };
            let wanted = kind_of(path.as_str()).is_some_and(|kind| {
                kind != RelayKind::Engine
                    || (engine_bus && engine::is_j1939(statement.source.as_str()))
            });
            if wanted {
                self.heard.push(Heard {
                    from,
                    key: Key::new(statement.subject.clone(), path.clone()),
                    source: statement.source.clone(),
                    at,
                });
            }
        }
    }

    /// Takes a record of a line of connection `from`. Returns whether it is to be kept: one that
    /// is the engine's own coming back is not.
    pub fn hear_record(
        &mut self,
        from: usize,
        at: Monotonic,
        source: &SourceId,
        record: &Record,
    ) -> bool {
        self.records.hear(&self.channels, from, at, source, record)
    }

    /// Leaves out what repeats a value written in the last [`ECHO`] where `from` may hear it. All
    /// of NMEA 2000 may be one bus, so any of it hears what a gateway is given (SPEC-0169).
    fn drop_echo(&mut self, from: usize, at: Monotonic, statements: &mut Vec<Statement>) {
        self.sent.retain(|&(_, when, _)| at.since(when) <= ECHO);
        let from_2000 = statements
            .iter()
            .any(|statement| statement.source.as_str().starts_with("nmea2000:"));
        let mut echoed: Vec<&str> = Vec::new();
        for &(to, _, value) in &self.sent {
            let heard = self.channels.iter().any(|channel| {
                channel.target.connection == to
                    && (channel.target.hearers.contains(&from)
                        || (from_2000 && channel.target.protocol == Protocol::Nmea2000))
            });
            if heard && value.kind() == RelayKind::Engine {
                engine::drop_echo(value, statements);
            } else if heard && repeats(value, statements) {
                echoed.extend(echoes(value.kind()));
            }
        }
        statements.retain(|statement| {
            let path = statement.content.path();
            !path.is_some_and(|path| echoed.contains(&path.as_str()))
        });
    }

    /// Passes on what is new, and says what has stopped.
    pub fn step(
        &mut self,
        data: &Snapshot,
        own: impl Fn(u32) -> bool,
        replaying: bool,
        alerts: &mut Alerts,
        now: Monotonic,
    ) {
        // What the snapshot does not have yet waits for the tick that publishes it.
        let (heard, later): (Vec<Heard>, Vec<Heard>) = std::mem::take(&mut self.heard)
            .into_iter()
            .partition(|new| new.at <= data.published_at());
        if !replaying {
            self.heard = later;
        }
        let at = Duration::from_nanos(now.as_nanos());
        self.replaying = replaying;
        for channel in &mut self.channels {
            // What is switched off has sent nothing.
            channel.sent.retain(|sent| matches!(sent, OutputKind::Relay(kind) if channel.target.kinds.contains(kind)));
            let Some(guard) = &mut channel.guard else {
                continue;
            };
            for kind in RelayKind::ALL {
                let on = !replaying && channel.target.kinds.contains(&kind);
                guard.set_enabled(at, OutputKind::Relay(kind), on);
            }
            if replaying {
                channel.stopped.clear();
            }
        }
        if !replaying {
            for new in &heard {
                self.pass(new, data, now);
            }
        }
        self.records
            .pass(&mut self.channels, &mut self.ready, own, replaying, now);
        for channel in &mut self.channels {
            let Some(guard) = &mut channel.guard else {
                continue;
            };
            for notice in guard.tick(at) {
                note(&mut channel.stopped, notice);
            }
        }
        self.caution(replaying, alerts, now);
    }

    fn pass(&mut self, new: &Heard, data: &Snapshot, now: Monotonic) {
        let Some(kind) = kind_of(new.key.path.as_str()) else {
            return;
        };
        if kind == RelayKind::Engine {
            self.pass_engine(new, data, now);
            return;
        }
        // Only the report just heard, and only while it is the selected value.
        let Some(reading) = measured(data, &new.key, now)
            .filter(|reading| reading.source == new.source && reading.received == new.at)
        else {
            return;
        };
        let Some(value) = value_of(data, &new.key, &reading, now) else {
            return;
        };
        let from_2000 = new.source.as_str().starts_with("nmea2000:");
        self.write(kind, value, reading.age, now, |target| {
            !target.hearers.contains(&new.from)
                && !(from_2000 && target.protocol == Protocol::Nmea2000)
        });
    }

    /// Writes one value to each connection that asks for its kind and that `may` take it.
    fn write(
        &mut self,
        kind: RelayKind,
        value: RelayValue,
        age: Duration,
        now: Monotonic,
        may: impl Fn(&Target) -> bool,
    ) {
        let at = Duration::from_nanos(now.as_nanos());
        for channel in &mut self.channels {
            let target = &channel.target;
            if !target.kinds.contains(&kind) || !may(target) {
                continue;
            }
            let Some(guard) = &mut channel.guard else {
                continue;
            };
            let outcome = guard.submit_relay(at, target.protocol, age, value);
            if let Some(notice) = outcome.notice {
                note(&mut channel.stopped, notice);
            }
            let outgoing = match outcome.decision {
                Decision::Send(sentence) => Outgoing::from(sentence),
                Decision::Message(message) => Outgoing::from(message),
                Decision::Hold(_) => continue,
            };
            self.sent.push((target.connection, now, value));
            if !channel.sent.contains(&OutputKind::Relay(kind)) {
                channel.sent.push(OutputKind::Relay(kind));
            }
            self.ready.push(Ready {
                connection: target.connection,
                outgoing,
            });
        }
    }

    fn caution(&mut self, replaying: bool, alerts: &mut Alerts, now: Monotonic) {
        if self.channels.iter().any(|c| !c.stopped.is_empty()) {
            self.trouble = Some(now);
        }
        let holds = |when: &Monotonic| now.since(*when) < TROUBLE_HOLDS;
        for channel in &mut self.channels {
            channel.failed = channel.failed.filter(holds);
        }
        self.trouble = self.trouble.filter(holds);
        let stopped =
            self.orphaned || (replaying && !self.channels.is_empty()) || self.trouble.is_some();
        if alerts.restored(&identity()) {
            // Judged once there has been time for the trouble to show again (SPEC-0214).
            if !stopped && now.since(alerts.restored_at()) < TROUBLE_HOLDS {
                return;
            }
            self.cautioned = !stopped;
        }
        if stopped == self.cautioned {
            return;
        }
        self.cautioned = stopped;
        if stopped {
            let raise = Raise {
                identity: identity(),
                priority: Priority::Caution,
                details: Details::default(),
            };
            alerts.raise(raise, now);
        } else {
            alerts.end(&identity(), now);
        }
    }

    /// Says that something could not be handed over or written.
    pub fn unsent(&mut self, connection: ConnectionId, now: Monotonic) {
        for channel in &mut self.channels {
            if channel.target.connection == connection {
                self.trouble = Some(now);
                channel.failed = Some(now);
            }
        }
    }

    /// What one of the kinds passed to `connection` is doing.
    pub fn state(&self, connection: ConnectionId, kind: RelayKind) -> OutputState {
        let channel = self
            .channels
            .iter()
            .find(|channel| channel.target.connection == connection);
        let Some(channel) = channel.filter(|_| !self.replaying) else {
            return OutputState::Waiting;
        };
        if channel.failed.is_some() {
            return OutputState::Stopped(OutputFault::WriteFailed);
        }
        let kind = OutputKind::Relay(kind);
        if let Some(&(_, reason)) = channel.stopped.iter().find(|(stopped, _)| *stopped == kind) {
            OutputState::Stopped(fault(reason))
        } else if channel.sent.contains(&kind) {
            OutputState::Sending
        } else {
            OutputState::Waiting
        }
    }

    /// The connections written to.
    pub fn connections(&self) -> BTreeSet<ConnectionId> {
        self.channels.iter().map(|c| c.target.connection).collect()
    }

    /// What is to be written since the last call.
    pub fn take(&mut self) -> Vec<Ready> {
        std::mem::take(&mut self.ready)
    }
}

fn note(stopped: &mut Vec<(OutputKind, StopReason)>, notice: Notice) {
    match notice {
        Notice::Stopped { kind, reason } => stopped.push((kind, reason)),
        Notice::Resumed { kind } => stopped.retain(|&(other, _)| other != kind),
    }
}

/// The selected value of a key, when it is one that may be passed on: fresh, good and measured.
fn measured(data: &Snapshot, key: &Key, now: Monotonic) -> Option<Reading> {
    // A source that has said it has no valid data is not passed on, however new its last value.
    data.sources(key, now)
        .iter()
        .find(|source| source.selected && source.health == SourceHealth::Good)?;
    data.get(key, now).filter(|reading| {
        reading.freshness == Freshness::Fresh
            && reading.quality == Quality::Good
            && reading.basis == Basis::Measured
    })
}

/// Whether the statements of one line say `value` again, within the resolution that it can be
/// written with.
fn repeats(value: RelayValue, statements: &[Statement]) -> bool {
    let said = |wanted: &str| {
        statements
            .iter()
            .find_map(|statement| match &statement.content {
                Content::Value { path, value, .. } if path.as_str() == wanted => Some(value),
                _ => None,
            })
    };
    let near = |path: &str, expected: f64, within: f64| matches!(said(path), Some(Value::Number(number)) if (number - expected).abs() <= within);
    let turned = |path: &str, expected: Angle| {
        matches!(said(path), Some(Value::Number(number)) if {
            let apart = (number - expected.radians()).rem_euclid(TAU);
            apart.min(TAU - apart) <= ANGLE_WITHIN
        })
    };
    match value {
        RelayValue::Position(position) => matches!(said(POSITION), Some(Value::Position(other))
            if (other.latitude_degrees() - position.latitude_degrees()).abs() <= DEGREES_WITHIN
                && (other.longitude_degrees() - position.longitude_degrees()).abs()
                    <= DEGREES_WITHIN),
        RelayValue::CogSog { course, speed } => {
            turned(COURSE, course) && near(SPEED_OVER_GROUND, speed, SPEED_WITHIN)
        }
        RelayValue::Heading { angle, magnetic } => {
            let path = if magnetic {
                HEADING_MAGNETIC
            } else {
                HEADING_TRUE
            };
            turned(path, angle)
        }
        RelayValue::Depth { below, .. } => near(DEPTH, below, DEPTH_WITHIN),
        RelayValue::Speed(speed) => near(SPEED_THROUGH_WATER, speed, SPEED_WITHIN),
        RelayValue::Wind { angle, speed } => {
            turned(WIND_ANGLE, angle) && near(WIND_SPEED, speed, SPEED_WITHIN)
        }
        RelayValue::WaterTemperature(kelvin) => near(WATER_TEMPERATURE, kelvin, KELVIN_WITHIN),
        RelayValue::Rudder(angle) => turned(RUDDER, angle),
        // What is written of an engine is not looked for on the way back.
        RelayValue::EngineRapid { .. }
        | RelayValue::EngineDynamic(_)
        | RelayValue::Transmission(_) => false,
    }
}

/// What to write for a new reading of `key`, with the second value of a pair from the same source.
fn value_of(data: &Snapshot, key: &Key, reading: &Reading, now: Monotonic) -> Option<RelayValue> {
    let beside = |path: &str| {
        let other = Key::new(key.context.clone(), Path::new(path).ok()?);
        measured(data, &other, now).filter(|other| other.source == reading.source)
    };
    let number = |reading: &Reading| match reading.value {
        Value::Number(number) => Some(number),
        _ => None,
    };
    let first = number(reading);
    Some(match key.path.as_str() {
        POSITION => match reading.value {
            Value::Position(position) => RelayValue::Position(position),
            _ => return None,
        },
        COURSE => RelayValue::CogSog {
            course: Angle::from_radians(first?),
            speed: number(&beside(SPEED_OVER_GROUND)?)?,
        },
        path @ (HEADING_TRUE | HEADING_MAGNETIC) => RelayValue::Heading {
            angle: Angle::from_radians(first?),
            magnetic: path == HEADING_MAGNETIC,
        },
        DEPTH => RelayValue::Depth {
            below: first?,
            offset: beside(TO_SURFACE)
                .as_ref()
                .and_then(number)
                .or_else(|| beside(TO_KEEL).as_ref().and_then(number).map(|m| -m)),
        },
        SPEED_THROUGH_WATER => RelayValue::Speed(first?),
        WIND_ANGLE => RelayValue::Wind {
            angle: Angle::from_radians(first?),
            speed: number(&beside(WIND_SPEED)?)?,
        },
        WATER_TEMPERATURE => RelayValue::WaterTemperature(first?),
        RUDDER => RelayValue::Rudder(Angle::from_radians(first?)),
        _ => return None,
    })
}

#[cfg(test)]
mod tests;
