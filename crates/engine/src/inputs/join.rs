//! Being a device on the bus through a gateway that takes frames (SPEC-0190) or a CAN interface
//! (SPEC-0251): joining on each such connection that has something switched on, proving from what
//! comes back that what was written reached the bus, and the caution when it did not. Also where the NAME and the address are
//! kept. Pure but for that file: writing to the connections is the caller's.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs;
use std::io;
use std::path::Path;
use std::time::Duration;

use engine_api::{
    Details, Identity, Monotonic, Origin, OutputFault, OutputState, Priority, Subject,
};
use ingest::mapping::n2k::OwnDevice;
use ingest::n2k::candump::{CandumpLine, parse_candump};
use ingest::n2k::claim::{Claimer, Identity as BusIdentity};
use ingest::n2k::gateway::{Direction, parse_yacht_devices_raw};
use ingest::n2k::{Frame, Message};
use ingest::output::{Frames, Outgoing, OutputMessage};
use navcore::alerts::{Alerts, Raise};
use transport::ConnectionId;

use super::computer_clock;
use super::course_output::{OUTPUT_STOPPED, Ready};

/// The producer of the caution.
const ORIGIN: Origin = Origin::Engine(Cow::Borrowed("join"));

/// How long the gateway has to send a written frame back (SPEC-0190, Decision 4).
const SENT_BACK_WITHIN: Duration = Duration::from_secs(2);
/// How often the claim is written again while nothing comes back, to find out when it does.
const RETRY: Duration = Duration::from_secs(5);
/// How long all has to be well before the caution ends.
const TROUBLE_HOLDS: Duration = Duration::from_secs(11);
/// How long a gateway may be down before it is said.
const DOWN_PATIENCE: Duration = Duration::from_secs(5);
/// The most frames that are waited for on one connection.
const MAX_WAITED: usize = 256;
/// The age of a frame not yet given back by a CAN interface from which nothing of the boat is added
/// behind it (SPEC-0251, Decision 1): a frame is on a working bus within milliseconds.
const HELD_AFTER: Duration = Duration::from_millis(500);
/// The address tried first by an engine that never held one.
const FIRST_ADDRESS: u8 = 100;

const CLAIM: u32 = 60_928;
const REQUEST: u32 = 59_904;

/// The file in the data directory that keeps who the engine is on the bus.
const FILE: &str = "n2k-identity";

/// A frame written and not yet sent back.
#[derive(Debug)]
struct Written {
    at: Duration,
    frame: Frame,
}

/// The engine on one connection.
#[derive(Debug)]
struct Join {
    claimer: Claimer,
    started: bool,
    sequence: u8,
    waited: VecDeque<Written>,
    broken: Option<OutputFault>,
    retried: Duration,
}

impl Join {
    fn new(identity: BusIdentity) -> Self {
        Self {
            claimer: Claimer::new(identity),
            started: false,
            sequence: 0,
            waited: VecDeque::new(),
            broken: None,
            retried: Duration::ZERO,
        }
    }

    fn wait_for(&mut self, now: Duration, frames: &Frames) {
        for &frame in frames.frames() {
            if self.waited.len() >= MAX_WAITED {
                self.waited.pop_front();
            }
            self.waited.push_back(Written { at: now, frame });
        }
        self.sequence = self.sequence.wrapping_add(1);
    }

    fn send(
        &mut self,
        now: Duration,
        connection: ConnectionId,
        messages: impl IntoIterator<Item = Message>,
        ready: &mut Vec<Ready>,
    ) {
        for message in messages {
            let Some(frames) = Frames::management(&message, self.sequence) else {
                continue;
            };
            self.wait_for(now, &frames);
            ready.push(Ready {
                connection,
                outgoing: frames.into(),
            });
        }
    }

    fn broke(&mut self, now: Duration, fault: OutputFault) {
        self.broken = Some(fault);
        self.retried = now;
        self.waited.clear();
    }

    /// A frame the gateway says it put on the bus.
    fn sent_back(&mut self, now: Duration, frame: Frame) {
        // Everything but the source address, which the gateway may have changed.
        let same = |written: &Written| {
            written.frame.id().raw() >> 8 == frame.id().raw() >> 8
                && written.frame.data() == frame.data()
        };
        let Some(at) = self.waited.iter().position(same) else {
            return;
        };
        let Some(written) = self.waited.remove(at) else {
            return;
        };
        if written.frame.id().source() != frame.id().source() {
            self.broke(now, OutputFault::WriteFailed);
        } else if frame.id().pgn() == CLAIM {
            self.broken = None;
        }
    }
}

/// The joining of an engine.
#[derive(Debug)]
pub struct Joins {
    identity: BusIdentity,
    joins: BTreeMap<ConnectionId, Join>,
    /// Since when each connection that is to be joined has not been open. Apart from [`Join`], which
    /// every new try to open starts over.
    down: BTreeMap<ConnectionId, Monotonic>,
    ready: Vec<Ready>,
    trouble: Option<Monotonic>,
    cautioned: bool,
    /// What was handed out and has not been read back, whatever became of the [`Join`]: a CAN
    /// interface may give a frame back after the engine left the bus or moved to another address.
    unreturned: VecDeque<(ConnectionId, Frame)>,
}

impl Default for Joins {
    fn default() -> Self {
        Self {
            identity: BusIdentity {
                unique: 0,
                address: FIRST_ADDRESS,
            },
            joins: BTreeMap::new(),
            down: BTreeMap::new(),
            ready: Vec::new(),
            trouble: None,
            cautioned: false,
            unreturned: VecDeque::new(),
        }
    }
}

pub(super) fn caution() -> Identity {
    Identity {
        kind: OUTPUT_STOPPED.into(),
        subject: Subject::OwnVessel,
        origin: ORIGIN,
    }
}

fn since_start(now: Monotonic) -> Duration {
    Duration::from_nanos(now.as_nanos())
}

impl Joins {
    /// Says who the engine is, for the connections joined from now on.
    pub fn set_identity(&mut self, identity: BusIdentity) {
        self.identity = identity;
    }

    /// Who the engine is with the address it now holds; `None` while it holds none.
    pub fn held(&self) -> Option<BusIdentity> {
        let address = self
            .joins
            .values()
            .find_map(|join| join.claimer.address())?;
        Some(BusIdentity {
            address,
            ..self.identity
        })
    }

    /// The connections that the engine is to be a device on.
    pub fn choose(&mut self, connections: &BTreeSet<ConnectionId>) {
        self.joins.retain(|id, _| connections.contains(id));
        self.down.retain(|id, _| connections.contains(id));
        for &id in connections {
            let identity = self.identity;
            self.joins.entry(id).or_insert_with(|| Join::new(identity));
        }
        self.ready
            .retain(|ready| connections.contains(&ready.connection));
    }

    /// The connection is closed: the engine joins again when it is open (criterion 11).
    pub fn lost(&mut self, connection: ConnectionId) {
        if let Some(join) = self.joins.get_mut(&connection) {
            // What it held is tried first.
            if let Some(address) = join.claimer.address() {
                self.identity.address = address;
            }
            *join = Join::new(self.identity);
        }
        self.ready.retain(|ready| ready.connection != connection);
    }

    /// Time passes. Nothing is said while a log is replayed, or to a connection that is not open.
    pub fn step(
        &mut self,
        replaying: bool,
        connected: impl Fn(ConnectionId) -> bool,
        alerts: &mut Alerts,
        now: Monotonic,
    ) {
        let at = since_start(now);
        for (&id, join) in &mut self.joins {
            if replaying {
                *join = Join::new(self.identity);
                self.down.clear();
                self.ready.clear();
                continue;
            }
            if !connected(id) {
                self.down.entry(id).or_insert(now);
                continue;
            }
            self.down.remove(&id);
            let messages = if join.started {
                join.claimer.tick(at)
            } else {
                join.started = true;
                join.claimer.start(at)
            };
            join.send(at, id, messages, &mut self.ready);
            let late = join
                .waited
                .front()
                .is_some_and(|w| at.saturating_sub(w.at) > SENT_BACK_WITHIN);
            if late {
                join.broke(at, OutputFault::Silent);
            }
            if join.broken.is_some() && at.saturating_sub(join.retried) >= RETRY {
                join.retried = at;
                let again = join.claimer.claim_again();
                join.send(at, id, again, &mut self.ready);
            }
        }
        self.judge(alerts, now);
    }

    fn judge(&mut self, alerts: &mut Alerts, now: Monotonic) {
        let down = self
            .down
            .values()
            .any(|&since| now.since(since) >= DOWN_PATIENCE);
        let wrong = down
            || self
                .joins
                .values()
                .any(|join| join.broken.is_some() || join.claimer.failed());
        if wrong {
            self.trouble = Some(now);
        }
        let wrong = self.trouble.is_some_and(|at| now.since(at) < TROUBLE_HOLDS);
        if alerts.restored(&caution()) {
            // Judged once there has been time for the trouble to show again (SPEC-0214).
            if !wrong && now.since(alerts.restored_at()) < TROUBLE_HOLDS {
                return;
            }
            self.cautioned = !wrong;
        }
        if wrong == self.cautioned {
            return;
        }
        self.cautioned = wrong;
        if wrong {
            let raise = Raise {
                identity: caution(),
                priority: Priority::Caution,
                details: Details::default(),
            };
            alerts.raise(raise, now);
        } else {
            alerts.end(&caution(), now);
        }
    }

    /// One line of a gateway connection: what was sent back, and what other devices ask and claim.
    pub fn line(&mut self, connection: ConnectionId, bytes: &[u8], now: Monotonic) {
        let Some(join) = self.joins.get_mut(&connection) else {
            return;
        };
        let text = std::str::from_utf8(bytes).ok();
        let Some(line) = text.and_then(|text| parse_yacht_devices_raw(text).ok()) else {
            return;
        };
        let at = since_start(now);
        if line.direction == Direction::Transmitted {
            join.sent_back(at, line.frame);
            return;
        }
        self.heard(connection, line.frame, at);
    }

    /// One `candump` line of a CAN interface (SPEC-0251). The interface gives back what was sent,
    /// like any other frame: one with the identifier and data of a frame that was handed out is that
    /// frame. `true` says so, and the line is then no input.
    pub fn frame(&mut self, connection: ConnectionId, bytes: &[u8], now: Monotonic) -> bool {
        let text = std::str::from_utf8(bytes).ok();
        let Some(Ok(CandumpLine::Frame(found))) = text.map(parse_candump) else {
            return false;
        };
        let ours = (connection, found.frame);
        let ours = self.unreturned.iter().position(|&noted| noted == ours);
        if let Some(at) = ours {
            self.unreturned.remove(at);
        }
        let at = since_start(now);
        let waited = |join: &&mut Join| join.waited.iter().any(|w| w.frame == found.frame);
        if let Some(join) = self.joins.get_mut(&connection).filter(waited) {
            join.sent_back(at, found.frame);
            return true;
        }
        if ours.is_none() {
            self.heard(connection, found.frame, at);
        }
        ours.is_some()
    }

    /// What another device asks and claims.
    fn heard(&mut self, connection: ConnectionId, frame: Frame, at: Duration) {
        let Some(join) = self.joins.get_mut(&connection) else {
            return;
        };
        let id = frame.id();
        // A claim and a request each fit one frame.
        if !matches!(id.pgn(), CLAIM | REQUEST) {
            return;
        }
        let heard = Message {
            pgn: id.pgn(),
            priority: id.priority(),
            source: id.source(),
            destination: id.destination(),
            time: None,
            data: frame.data().to_vec(),
        };
        let answers = join.claimer.hear(at, &heard);
        join.send(at, connection, answers, &mut self.ready);
    }

    /// The frames that put a message of the engine on the bus of `connection`; `None` while the
    /// engine holds no address there or nothing comes back.
    pub fn carry(
        &mut self,
        now: Monotonic,
        connection: ConnectionId,
        message: OutputMessage,
        can: bool,
    ) -> Option<Frames> {
        let join = self.joins.get_mut(&connection)?;
        let address = join.claimer.address().filter(|_| join.broken.is_none())?;
        let stuck = can
            && join
                .waited
                .front()
                .is_some_and(|written| since_start(now).saturating_sub(written.at) >= HELD_AFTER);
        if stuck {
            return None;
        }
        let frames = message.framed(address, join.sequence)?;
        join.wait_for(since_start(now), &frames);
        self.note(connection, &frames);
        Some(frames)
    }

    /// What keeps the engine from writing to `connection`; `None` when nothing does or it is not one
    /// that the engine joins.
    pub fn state(&self, connection: ConnectionId) -> Option<OutputState> {
        let join = self.joins.get(&connection)?;
        if let Some(fault) = join.broken {
            Some(OutputState::Stopped(fault))
        } else if join.claimer.failed() {
            Some(OutputState::Stopped(OutputFault::Unwritable))
        } else {
            join.claimer
                .address()
                .is_none()
                .then_some(OutputState::Waiting)
        }
    }

    /// What is to be written for the address since the last call.
    pub fn take(&mut self) -> Vec<Ready> {
        let ready = std::mem::take(&mut self.ready);
        for said in &ready {
            if let Outgoing::Frames(frames) = &said.outgoing {
                self.note(said.connection, frames);
            }
        }
        ready
    }

    /// Keeps what is handed out until it is read back.
    fn note(&mut self, connection: ConnectionId, frames: &Frames) {
        for &frame in frames.frames() {
            if self.unreturned.len() >= MAX_WAITED {
                self.unreturned.pop_front();
            }
            self.unreturned.push_back((connection, frame));
        }
    }

    /// Who the engine is on the buses, so that what it says is not taken as input (criterion 10).
    pub fn own(&self) -> OwnDevice {
        OwnDevice {
            name: (!self.joins.is_empty()).then(|| self.identity.name()),
            addresses: self
                .joins
                .values()
                .filter_map(|join| join.claimer.address())
                .collect(),
        }
    }
}

/// A unique number for an engine that has none: it only has to differ from another on the same bus.
fn made() -> BusIdentity {
    // Only to tell two computers apart, whatever date this one's clock shows.
    let mixed = computer_clock().unsigned_abs() ^ u64::from(std::process::id()) << 7;
    BusIdentity {
        unique: (mixed & 0x1F_FFFF) as u32,
        address: FIRST_ADDRESS,
    }
}

/// Who the engine that keeps its data in `data` is on the bus: what was kept, or a new one.
pub fn read_identity(data: &Path) -> BusIdentity {
    let text = fs::read_to_string(data.join(FILE)).unwrap_or_default();
    let mut words = text.split_whitespace();
    let unique = words.next().and_then(|word| word.parse().ok());
    let address = words.next().and_then(|word| word.parse().ok());
    match (unique, address) {
        (Some(unique), Some(address)) => BusIdentity { unique, address },
        _ => made(),
    }
}

/// Keeps who the engine is, in one step.
pub fn write_identity(data: &Path, identity: BusIdentity) -> io::Result<()> {
    let part = data.join(format!(".{FILE}.part"));
    fs::write(&part, format!("{} {}\n", identity.unique, identity.address))?;
    fs::rename(&part, data.join(FILE))
}

#[cfg(test)]
mod tests;
