//! The live data store (SPEC-0006).
//!
//! One writer ([`Store`]) applies reports from sources, chooses the best source for each key and
//! publishes immutable [`Snapshot`]s through a [`SnapshotCell`]. Readers load the latest snapshot
//! and ask it for values; whether a value is fresh is worked out at the moment of the read, from the
//! reader's own `now`, so a snapshot never claims a value is live that has since aged.
//!
//! Nothing here reads the wall clock, opens a file or a socket, or knows a sentence: time is passed
//! in as [`Monotonic`] instants (see [`Clock`]), so a recorded session replays to the same result.

// Indexing can panic; this module goes through `get`, `get_mut` and iterators (criterion 17).
#![deny(clippy::indexing_slicing)]

mod cell;
mod clock;
mod plausibility;

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;
use std::time::Duration;

use engine_api::{
    Angle, Basis, BeaconState, Content, Context, DistressBeacon, Freshness, Key, Monotonic, Path,
    Quality, Reading, ReceivedCourse, SafetyMessage, Sample as Recorded, SourceHealth, SourceId,
    SourceReading, Statement, StatementOrigin, Target, TrackPoint, TurnRate, Valid, Value,
};

use crate::contract;
use crate::contract::Contract;
use crate::history::History;
use crate::history::OWN_STEP;
use crate::history::Point;
use crate::received_course::CourseWriter;
use crate::received_course::Courses;
use crate::targets::Held;
use crate::targets::Messages;
use crate::targets::Targets;
use crate::targets::find;
use crate::targets::named;
use engine_api::CourseReport as CourseStatement;
use engine_api::TargetReport;

pub use cell::SnapshotCell;
pub use clock::{Clock, ManualClock, SystemClock};

// --- Keys, values and sources -------------------------------------------------------------------

/// Which sources one place of a priority list stands for (SPEC-0006, criterion 19).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourcePattern {
    /// This source only.
    Exact(SourceId),
    /// Every source whose name is `prefix`, then some text without a `:`, then `suffix`: the part in
    /// the middle is not known before the source speaks (the talker of a sentence, say).
    Between {
        /// How the name starts.
        prefix: Arc<str>,
        /// How the name ends.
        suffix: Arc<str>,
    },
}

impl SourcePattern {
    /// Whether the pattern stands for this source.
    pub fn matches(&self, source: &SourceId) -> bool {
        match self {
            Self::Exact(id) => id == source,
            Self::Between { prefix, suffix } => source
                .as_str()
                .strip_prefix(&**prefix)
                .and_then(|rest| rest.strip_suffix(&**suffix))
                .is_some_and(|middle| {
                    // Before a sentence's name, after any sender's tag, is a talker: two characters,
                    // or the P of a proprietary one. Else `DPT` would also stand for `PSKPDPT`.
                    !middle.is_empty()
                        && !middle.contains(':')
                        && (suffix.starts_with(':')
                            || middle
                                .rsplit('/')
                                .next()
                                .is_some_and(|talker| talker.chars().nth(2).is_none()))
                }),
        }
    }
}

/// What a source tells the store.
#[derive(Debug, Clone, PartialEq)]
pub enum Report {
    /// A value.
    Value {
        /// The value.
        value: Value,
        /// Its quality.
        quality: Quality,
    },
    /// The source is alive and says it has no valid data (a void sentence, SPEC-0008). The source
    /// fails over at once; its earlier value is kept as its last reading, marked as such.
    NoValidData,
}

impl Report {
    /// A good value.
    pub fn good(value: Value) -> Self {
        Self::Value {
            value,
            quality: Quality::Good,
        }
    }
}

// --- Configuration ------------------------------------------------------------------------------

/// Why a configuration was rejected: a duration of zero.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ZeroDuration;

/// Why [`Config::with_following`] was rejected: a key follows itself, follows a key that follows
/// another, or is itself followed (SPEC-0063, criterion 9).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidFollowing;

/// Settings of one key: its staleness timeout, its failback time and its source priority.
#[derive(Debug, Clone, PartialEq)]
pub struct PathConfig {
    timeout: Duration,
    failback: Option<Duration>,
    priority: Vec<SourcePattern>,
}

impl PathConfig {
    /// A key that goes stale after `timeout` (not zero) and takes sources as a key with no settings
    /// does: by connection ([`Config::with_devices`]), then in order of first arrival.
    pub fn new(timeout: Duration) -> Result<Self, ZeroDuration> {
        if timeout.is_zero() {
            return Err(ZeroDuration);
        }
        Ok(Self {
            timeout,
            failback: None,
            priority: Vec::new(),
        })
    }

    /// The sources allowed to be selected, best first. A source not in the list is kept as a reading
    /// and never selected.
    pub fn with_priority(self, priority: Vec<SourceId>) -> Self {
        self.with_pattern_priority(priority.into_iter().map(SourcePattern::Exact).collect())
    }

    /// Like [`PathConfig::with_priority`], by pattern: a source has the place of the first pattern that
    /// matches it. Sources with the same place are taken in order of first arrival.
    pub fn with_pattern_priority(mut self, priority: Vec<SourcePattern>) -> Self {
        self.priority = priority;
        self
    }

    /// How long a better source must be usable without a break before it is selected again.
    pub fn with_failback(mut self, failback: Duration) -> Self {
        self.failback = Some(failback);
        self
    }
}

/// Settings of a store (SPEC-0006, Decision 7).
#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    publish_interval: Duration,
    default_timeout: Duration,
    default_failback: Duration,
    max_future: Duration,
    paths: HashMap<Key, PathConfig>,
    /// How the names of the sources of each device start.
    devices: Vec<Arc<str>>,
    /// How the names of the sources of a connection with many devices start.
    addressed: Vec<Arc<str>>,
    /// The key that each following key follows. No leader follows.
    following: BTreeMap<Key, Key>,
    /// Whether a report must keep the contract of its path.
    contracts: bool,
    /// Whether values that cannot be true are marked suspect (SPEC-0370).
    plausibility: bool,
}

impl Config {
    /// Publish at most every 50 ms, go stale after 5 s, switch back after 5 s.
    pub fn new() -> Self {
        Self {
            publish_interval: Duration::from_millis(50),
            default_timeout: Duration::from_secs(5),
            default_failback: Duration::from_secs(5),
            max_future: Duration::from_secs(10),
            paths: HashMap::new(),
            devices: Vec::new(),
            addressed: Vec::new(),
            following: BTreeMap::new(),
            contracts: false,
            plausibility: false,
        }
    }

    /// Marks suspect what cannot be true, given what its source said before (SPEC-0370).
    pub fn with_plausibility(mut self) -> Self {
        self.plausibility = true;
        self
    }

    /// Takes a report only when its path has a contract and its value keeps it (SPEC-0138, rule R6).
    pub fn with_contracts(mut self) -> Self {
        self.contracts = true;
        self
    }

    /// The least time between two snapshots (not zero).
    pub fn with_publish_interval(mut self, interval: Duration) -> Result<Self, ZeroDuration> {
        if interval.is_zero() {
            return Err(ZeroDuration);
        }
        self.publish_interval = interval;
        Ok(self)
    }

    /// The staleness timeout of every key without its own (not zero).
    pub fn with_default_timeout(mut self, timeout: Duration) -> Result<Self, ZeroDuration> {
        if timeout.is_zero() {
            return Err(ZeroDuration);
        }
        self.default_timeout = timeout;
        Ok(self)
    }

    /// The failback time of every key without its own.
    pub fn with_default_failback(mut self, failback: Duration) -> Self {
        self.default_failback = failback;
        self
    }

    /// How far ahead of the store's latest tick a report's time may be (default 10 s). A report
    /// further ahead is ignored and counted, and a value received further ahead of the reader's
    /// `now` is never fresh: a corrupted or replayed timestamp must not keep a dead source alive.
    pub fn with_max_future(mut self, max_future: Duration) -> Self {
        self.max_future = max_future;
        self
    }

    /// Settings for one key.
    pub fn with_path(mut self, key: Key, config: PathConfig) -> Self {
        self.paths.insert(key, config);
        self
    }

    /// The devices, each as the start of the names of its sources (`nmea0183:gps1:`). A source belongs
    /// to the longest prefix that its name starts with; with none, it is a device of its own. A key with
    /// no priority list takes the sources in the order of this list (SPEC-0171).
    pub fn with_devices(mut self, prefixes: Vec<Arc<str>>) -> Self {
        self.devices = prefixes;
        self
    }

    /// Connections that carry many devices: after one of these starts (`nmea2000:n2k:`), a source's
    /// name goes on with the device's address or NAME, up to the next `.` or `:`, and the sources with
    /// the same one are one device (SPEC-0064, SPEC-0081). The list is in the same order of connections
    /// as [`Config::with_devices`]: a connection's place in either says how preferred it is.
    pub fn with_addressed_devices(mut self, prefixes: Vec<Arc<str>>) -> Self {
        self.addressed = prefixes;
        self
    }

    /// Makes `key` follow `leader`: while the leader has a selected source, `key` takes its value only
    /// from the sources of the same device, and has none if that device gives none (SPEC-0063). A
    /// second call for a key replaces its leader. A leader cannot follow.
    pub fn with_following(mut self, key: Key, leader: Key) -> Result<Self, InvalidFollowing> {
        let followed = self.following.values().any(|other| *other == key);
        if key == leader || followed || self.following.contains_key(&leader) {
            return Err(InvalidFollowing);
        }
        self.following.insert(key, leader);
        Ok(self)
    }

    /// The place of a source's device in the list, the first being preferred; `usize::MAX` with none.
    fn device_rank(&self, source: &SourceId) -> usize {
        // Both lists are in the order of the connections, so a place in either is the connection's.
        [&self.devices, &self.addressed]
            .into_iter()
            .flat_map(|list| list.iter().enumerate())
            .filter(|(_, prefix)| source.as_str().starts_with(&***prefix))
            .max_by_key(|(_, prefix)| prefix.len())
            .map_or(usize::MAX, |(rank, _)| rank)
    }

    /// The device of a source.
    fn device(&self, source: &SourceId) -> Device {
        let name = source.as_str();
        // Each start that names the source: its length, and the part of the name that is the device.
        // A further sender of a connection, written `sender/` after the start, is a device of its own
        // (SPEC-0115).
        let listed = self.devices.iter().filter_map(|prefix| {
            let rest = name.strip_prefix(&**prefix)?;
            let sender = rest.find('/').map_or(0, |end| end + 1);
            Some((prefix.len(), name.get(..prefix.len() + sender)?))
        });
        let addressed = self.addressed.iter().filter_map(|prefix| {
            let rest = name.strip_prefix(&**prefix)?;
            let address = rest.find(['.', ':']).unwrap_or(rest.len());
            Some((prefix.len(), name.get(..prefix.len() + address)?))
        });
        listed
            .chain(addressed)
            .max_by_key(|&(start, _)| start)
            .map_or_else(
                || Device::Alone(source.clone()),
                |(_, device)| Device::Listed(Arc::from(device)),
            )
    }
}

impl Default for Config {
    fn default() -> Self {
        Self::new()
    }
}

/// Whether the value, if there is one, keeps the contract of its path.
fn keeps(contract: Contract, report: &Report) -> bool {
    match report {
        Report::Value { value, .. } => contract.admits(value),
        Report::NoValidData => true,
    }
}

// --- What readers see ---------------------------------------------------------------------------

/// What is kept with a value besides the value and when it arrived.
#[derive(Debug, Clone, Copy)]
struct Stamp {
    basis: Basis,
    valid: Option<Valid>,
    origin: StatementOrigin,
    observation: u64,
}

#[derive(Debug, Clone)]
struct Sample {
    value: Value,
    quality: Quality,
    basis: Basis,
    valid: Option<Valid>,
    origin: StatementOrigin,
    observation: u64,
    received: Monotonic,
}

impl Sample {
    /// Fresh at `now`: not older than `timeout`, and not received more than `max_future` after
    /// `now` (a time from the future is a bad clock, not a recent value).
    fn is_fresh(&self, now: Monotonic, timeout: Duration, max_future: Duration) -> bool {
        self.received <= now.plus(max_future) && now.since(self.received) <= timeout
    }
}

#[derive(Debug, Clone)]
struct SourceState {
    id: SourceId,
    sample: Option<Sample>,
    health: SourceHealth,
    last_arrival: Monotonic,
}

/// Everything known about one key; shared between snapshots until it changes.
#[derive(Debug, Clone)]
struct PathState {
    timeout: Duration,
    max_future: Duration,
    sources: Vec<SourceState>,
    selected: Option<usize>,
}

impl PathState {
    fn reading(&self, index: usize, now: Monotonic) -> Option<Reading> {
        let source = self.sources.get(index)?;
        let sample = source.sample.as_ref()?;
        let age = now.since(sample.received);
        Some(Reading {
            value: sample.value.clone(),
            source: source.id.clone(),
            received: sample.received,
            age,
            freshness: if sample.is_fresh(now, self.timeout, self.max_future) {
                Freshness::Fresh
            } else {
                Freshness::Stale
            },
            quality: sample.quality,
            basis: sample.basis,
            valid: sample.valid,
            origin: sample.origin,
            observation: sample.observation,
        })
    }
}

/// An immutable view of every key at one instant.
#[derive(Debug, Clone)]
pub struct Snapshot {
    sequence: u64,
    published: Monotonic,
    keys: HashMap<Key, Arc<PathState>>,
    /// In order of MMSI.
    targets: Arc<[Arc<Held>]>,
    messages: Arc<[SafetyMessage]>,
    pub(crate) courses: Arc<Courses>,
}

impl Snapshot {
    /// A snapshot with no keys, sequence 0.
    pub fn empty() -> Self {
        Self {
            sequence: 0,
            published: Monotonic::ZERO,
            keys: HashMap::new(),
            targets: Arc::from([]),
            messages: Arc::from([]),
            courses: Arc::default(),
        }
    }

    /// Larger for every snapshot the store publishes.
    pub fn sequence(&self) -> u64 {
        self.sequence
    }

    /// When the store published it.
    pub fn published_at(&self) -> Monotonic {
        self.published
    }

    /// How many keys it holds.
    pub fn len(&self) -> usize {
        self.keys.len()
    }

    /// Whether it holds no keys.
    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }

    /// The AIS safety messages, the one heard longest ago first (SPEC-0079).
    pub fn safety_messages(&self) -> impl ExactSizeIterator<Item = &SafetyMessage> {
        self.messages.iter()
    }

    /// Every AIS target, in order of MMSI (SPEC-0066). The one with the own MMSI is marked, not left out.
    pub fn targets(&self) -> impl ExactSizeIterator<Item = &Target> {
        self.targets.iter().map(|held| &held.target)
    }

    /// The AIS target with this MMSI.
    pub fn target(&self, mmsi: u32) -> Option<&Target> {
        find(&self.targets, mmsi)
    }

    /// The course that another device says it is steering, from the preferred sender that has one
    /// (SPEC-0069). It is for showing only, and never the engine's own course.
    pub fn received_course(&self, now: Monotonic) -> Option<ReceivedCourse> {
        self.courses.selected(now)
    }

    /// The course of every sender that says one, the preferred sender first.
    pub fn received_courses(&self, now: Monotonic) -> Vec<ReceivedCourse> {
        self.courses.all(now)
    }

    /// The value of a key as the reader at `now` sees it: the selected source's last value, fresh
    /// or stale by its age. `None` when no source is selected: never the last value as live.
    pub fn get(&self, key: &Key, now: Monotonic) -> Option<Reading> {
        let path = self.keys.get(key)?;
        path.reading(path.selected?, now)
    }

    /// The source selected for a key, if any.
    pub fn selected(&self, key: &Key) -> Option<&SourceId> {
        let path = self.keys.get(key)?;
        Some(&path.sources.get(path.selected?)?.id)
    }

    /// Every source's last word on a key, in the order they first reported.
    pub fn sources(&self, key: &Key, now: Monotonic) -> Vec<SourceReading> {
        let Some(path) = self.keys.get(key) else {
            return Vec::new();
        };
        path.sources
            .iter()
            .enumerate()
            .map(|(index, source)| SourceReading {
                source: source.id.clone(),
                reading: path.reading(index, now),
                health: source.health,
                selected: path.selected == Some(index),
            })
            .collect()
    }
}

impl engine_api::Snapshot for Snapshot {
    fn sequence(&self) -> u64 {
        Snapshot::sequence(self)
    }

    fn published_at(&self) -> Monotonic {
        Snapshot::published_at(self)
    }

    fn keys(&self) -> Vec<Key> {
        let mut keys: Vec<Key> = self.keys.keys().cloned().collect();
        keys.sort_unstable();
        keys
    }

    fn get(&self, key: &Key, now: Monotonic) -> Option<Reading> {
        Snapshot::get(self, key, now)
    }

    fn sources(&self, key: &Key, now: Monotonic) -> Vec<SourceReading> {
        Snapshot::sources(self, key, now)
    }

    fn targets(&self) -> Box<dyn Iterator<Item = &Target> + '_> {
        Box::new(Snapshot::targets(self))
    }

    fn target(&self, mmsi: u32) -> Option<&Target> {
        Snapshot::target(self, mmsi)
    }

    fn safety_messages(&self) -> Box<dyn Iterator<Item = &SafetyMessage> + '_> {
        Box::new(Snapshot::safety_messages(self))
    }

    fn received_courses(&self, now: Monotonic) -> Vec<ReceivedCourse> {
        Snapshot::received_courses(self, now)
    }

    fn received_course(&self, now: Monotonic) -> Option<ReceivedCourse> {
        Snapshot::received_course(self, now)
    }
}

// --- Events -------------------------------------------------------------------------------------

/// Why the selected source of a key changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeReason {
    /// The selected source sent nothing for longer than the key's timeout.
    Timeout,
    /// The selected source said it has no valid data.
    NoValidData,
    /// A better source had been usable without a break for the failback time.
    Failback,
    /// A first selection, or a selection after there was none, unless `Followed` applies.
    Selected,
    /// The key follows another ([`Config::with_following`]), and this tick moved that one to another
    /// device, to none or from none. It is the reason whatever else happened to the key in that tick.
    Followed,
    /// The order of preference was changed (SPEC-0077).
    Reconfigured,
    /// Not a change of selection: a source that was lost has given good data for the failback time
    /// again (SPEC-0099). `from` is that source and `to` the one selected, which stays. It is told
    /// for every value the source has recovered, when one more joins them.
    Recovered,
}

/// The selected source of a key changed (ADR-0013: failover raises a caution; the alert manager
/// that does so is #127).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceChanged {
    /// The key; `navigation.courseRhumbline` when it is the sender of the received course that changed
    /// (SPEC-0069), which has no value of its own in the store.
    pub key: Key,
    /// The source before, if any.
    pub from: Option<SourceId>,
    /// The source after, if any.
    pub to: Option<SourceId>,
    /// Why.
    pub reason: ChangeReason,
    /// The tick that found it.
    pub at: Monotonic,
}

// --- The writer ---------------------------------------------------------------------------------

/// What a source belongs to (SPEC-0063).
#[derive(Debug, Clone, PartialEq, Eq)]
enum Device {
    /// The device part of the names of its sources, as the configuration names them.
    Listed(Arc<str>),
    /// A source that no prefix names.
    Alone(SourceId),
}

/// A key that others follow, as the last tick left it.
#[derive(Debug)]
struct Leader {
    key: Key,
    /// The device of its selected source.
    device: Option<Device>,
    /// Whether that tick changed the device.
    moved: bool,
}

/// The selected value of a key while it is fresh and its source still stands by it.
fn current_reading(path: &PathState, now: Monotonic) -> Option<Reading> {
    let index = path.selected?;
    if path.sources.get(index)?.health != SourceHealth::Good {
        return None;
    }
    path.reading(index, now)
        .filter(|reading| reading.freshness == Freshness::Fresh)
}

/// Whether a key follows or is followed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    /// Neither.
    Alone,
    /// Other keys follow it.
    Leader,
    /// It follows the leader with this index in [`Store::leaders`].
    Follower(usize),
}

/// What only the writer knows of a source.
#[derive(Debug)]
struct Track {
    /// Since when it has been usable without a break.
    usable_since: Option<Monotonic>,
    device: Device,
    /// The place of its connection among the connections (`Config::device_rank`).
    connection: usize,
    /// It stopped serving this key, and has not been selected for it since.
    lost: bool,
    /// Its recovery has been told and has not broken since.
    told: bool,
    /// What its values are judged against (SPEC-0370).
    history: plausibility::History,
}

impl Track {
    /// Lost, and usable again without a break for the failback time.
    fn recovered(&self, now: Monotonic, failback: Duration) -> bool {
        self.lost
            && self
                .usable_since
                .is_some_and(|since| now.since(since) >= failback)
    }
}

/// The writer's own bookkeeping for a key: the shared state, and what only the writer needs.
#[derive(Debug)]
struct Entry {
    shared: Arc<PathState>,
    /// One for each source, by index.
    tracks: Vec<Track>,
    /// Sources that were lost when they were dropped to make room, and have not been heard since:
    /// one that returns is still lost. At most `MAX_SOURCES_PER_KEY`, the oldest dropped first.
    dropped_lost: Vec<SourceId>,
    priority: Vec<SourcePattern>,
    failback: Duration,
    role: Role,
    /// The order of preference of its sources changed since it was last looked at.
    reordered: bool,
    /// The contract of its path, when the store holds reports to them.
    contract: Option<Contract>,
}

impl Entry {
    /// The position of a source in the order of preference: its place in the priority list, or that
    /// of its connection when the key has no list (SPEC-0171). Sources of one position are taken in
    /// order of arrival. `None`: never selected.
    fn rank(&self, index: usize) -> Option<usize> {
        if self.priority.is_empty() {
            return Some(self.tracks.get(index)?.connection);
        }
        let id = &self.shared.sources.get(index)?.id;
        self.priority.iter().position(|listed| listed.matches(id))
    }

    /// The sources that can be in an order of preference, the preferred one first: those with a
    /// place whose last report was a value.
    fn order(&self) -> Vec<usize> {
        let mut order: Vec<(usize, usize)> = (0..self.shared.sources.len())
            .filter(|&index| {
                let source = self.shared.sources.get(index);
                source.is_some_and(|source| source.health == SourceHealth::Good)
            })
            .filter_map(|index| Some((self.rank(index)?, index)))
            .collect();
        order.sort_unstable();
        order.into_iter().map(|(_, index)| index).collect()
    }

    /// Whether a source can be selected at `now`; `device` is the only one allowed, if any.
    fn usable(&self, index: usize, now: Monotonic, device: Option<&Device>) -> bool {
        source_usable(&self.shared, index, now)
            && device.is_none_or(|device| self.device(index) == Some(device))
    }

    fn device(&self, index: usize) -> Option<&Device> {
        Some(&self.tracks.get(index)?.device)
    }

    /// Removes one source that is not selected to make room for `newcomer`: the one silent the
    /// longest for more than the timeout at `now` (the latest tick), else one with no valid data,
    /// else the worst of those placed after the newcomer, by the priority list or, without one, by
    /// its `connection`. The others keep their order. `false`: every source stays.
    fn make_room(&mut self, now: Monotonic, newcomer: &SourceId, connection: usize) -> bool {
        let timeout = self.shared.timeout;
        let selected = self.shared.selected;
        let others = || {
            let sources = self.shared.sources.iter().enumerate();
            sources.filter(move |&(index, _)| Some(index) != selected)
        };
        let longest_quiet = |found: &dyn Fn(&SourceState) -> bool| {
            others()
                .filter(|(_, source)| found(source))
                .min_by_key(|(_, source)| source.last_arrival)
                .map(|(index, _)| index)
        };
        let silent = longest_quiet(&|source| now.since(source.last_arrival) > timeout);
        let void = || longest_quiet(&|source| source.health == SourceHealth::NoValidData);
        let lesser = || {
            let place = |id: &SourceId| self.priority.iter().position(|listed| listed.matches(id));
            // No place in the list comes after every place.
            let listed = !self.priority.is_empty();
            let new = if listed { place(newcomer)? } else { connection };
            others()
                .map(|(index, source)| {
                    let held = if listed {
                        place(&source.id)
                    } else {
                        self.tracks.get(index).map(|track| track.connection)
                    };
                    (held.unwrap_or(usize::MAX), source, index)
                })
                .filter(|&(rank, _, _)| rank > new)
                .max_by_key(|&(rank, source, _)| (rank, Reverse(source.last_arrival)))
                .map(|(_, _, index)| index)
        };
        let Some(index) = silent.or_else(void).or_else(lesser) else {
            return false;
        };
        if index >= self.tracks.len() {
            return false;
        }
        let track = self.tracks.remove(index);
        let path = Arc::make_mut(&mut self.shared);
        let dropped = path.sources.remove(index);
        if track.lost {
            if self.dropped_lost.len() >= MAX_SOURCES_PER_KEY {
                self.dropped_lost.remove(0);
            }
            self.dropped_lost.push(dropped.id);
        }
        path.selected = selected.map(|held| held - usize::from(held > index));
        true
    }

    /// The device of the selected source.
    fn selected_device(&self) -> Option<&Device> {
        self.device(self.shared.selected?)
    }
}

/// How many keys a store holds (SPEC-0082).
pub const MAX_KEYS: usize = 1024;

/// The most pairs of path and source that are listed as refused.
const MAX_REFUSED: usize = 256;

/// How many sources a key holds (SPEC-0082).
pub const MAX_SOURCES_PER_KEY: usize = 32;

/// How many source-change events wait to be taken (SPEC-0082).
pub const MAX_EVENTS: usize = 1024;

/// The single writer of the store.
#[derive(Debug)]
pub struct Store {
    config: Config,
    // Ordered, so ticks visit keys (and raise events) in the same order on every run: a replayed
    // session gives the same events (SPEC-0006, criterion 5). The leaders are visited first.
    entries: BTreeMap<Key, Entry>,
    /// The keys that others follow, in order.
    leaders: Vec<Leader>,
    cell: SnapshotCell,
    sequence: u64,
    last_publish: Option<Monotonic>,
    last_tick: Monotonic,
    ticked: bool,
    dirty: bool,
    events: Vec<SourceChanged>,
    ignored: u64,
    refused: u64,
    outside_contract: u64,
    /// Which paths and sources those refused reports were of (SPEC-0141); at most [`MAX_REFUSED`].
    refused_values: BTreeMap<(Path, SourceId), u64>,
    /// Reports whose origin may not be live (SPEC-0142).
    outside_origin: u64,
    /// The number of the latest group of statements.
    observations: u64,
    evicted: u64,
    dropped_events: u64,
    targets: Targets,
    messages: Messages,
    courses: CourseWriter,
    history: History,
    /// When own values were last taken into the history.
    remembered: Option<Monotonic>,
}

/// The path that the change of the sender of the received course is reported for: `None` never happens,
/// because the path is valid (tested).
fn received_course_key() -> Option<Key> {
    Key::own("navigation.courseRhumbline").ok()
}

impl Store {
    /// An empty store.
    pub fn new(config: Config) -> Self {
        let leaders: BTreeSet<&Key> = config.following.values().collect();
        let leaders = leaders
            .into_iter()
            .map(|key| Leader {
                key: key.clone(),
                device: None,
                moved: false,
            })
            .collect();
        Self {
            targets: Targets::new(config.max_future),
            history: History::default(),
            remembered: None,
            messages: Messages::default(),
            courses: CourseWriter::new(config.max_future),
            config,
            entries: BTreeMap::new(),
            leaders,
            cell: SnapshotCell::new(Arc::new(Snapshot::empty())),
            sequence: 0,
            last_publish: None,
            last_tick: Monotonic::ZERO,
            ticked: false,
            dirty: false,
            events: Vec::new(),
            ignored: 0,
            refused: 0,
            outside_contract: 0,
            refused_values: BTreeMap::new(),
            outside_origin: 0,
            observations: 0,
            evicted: 0,
            dropped_events: 0,
        }
    }

    /// The cell readers load snapshots from. Clones share it.
    pub fn cell(&self) -> SnapshotCell {
        self.cell.clone()
    }

    /// Reports and ticks that were ignored because their time went backwards.
    pub fn ignored(&self) -> u64 {
        self.ignored
    }

    /// Reports refused because the store, or their key, was full (SPEC-0082).
    pub fn refused(&self) -> u64 {
        self.refused
    }

    /// Reports refused because their path has no contract or their value does not keep it
    /// (SPEC-0138).
    pub fn outside_contract(&self) -> u64 {
        self.outside_contract
    }

    /// The paths and sources whose reports a contract refused, with how many, in order of path then
    /// source (SPEC-0141).
    pub fn refused_values(&self) -> impl Iterator<Item = (&Path, &SourceId, u64)> {
        self.refused_values
            .iter()
            .map(|((path, source), count)| (path, source, *count))
    }

    /// Sources that made room for new ones.
    pub fn evicted(&self) -> u64 {
        self.evicted
    }

    /// Source-change events dropped because nobody took them.
    pub fn dropped_events(&self) -> u64 {
        self.dropped_events
    }

    /// The value of the source that the last tick selected for a key, as the writer has it now:
    /// with what that source has said since. `None` if it has since said it has no valid data, or
    /// its value is not fresh at `now`.
    pub(crate) fn current(&self, key: &Key, now: Monotonic) -> Option<Reading> {
        let path = &self.entries.get(key)?.shared;
        let index = path.selected?;
        if path.sources.get(index)?.health != SourceHealth::Good {
            return None;
        }
        path.reading(index, now)
            .filter(|reading| reading.freshness == Freshness::Fresh)
    }

    /// Takes the source-change events raised since the last call.
    pub fn drain_events(&mut self) -> Vec<SourceChanged> {
        std::mem::take(&mut self.events)
    }

    /// AIS targets that were dropped to make room for a new one (SPEC-0066).
    pub fn replaced_targets(&self) -> u64 {
        self.targets.replaced()
    }

    /// Whether a time is too far ahead of the latest tick to be true.
    fn is_too_far_ahead(&self, at: Monotonic) -> bool {
        self.ticked && at > self.last_tick.plus(self.config.max_future)
    }

    fn count_ignored(&mut self, taken: bool) {
        self.ignored = self.ignored.saturating_add(u64::from(!taken));
    }

    /// Applies what one message says about the station that sent it (SPEC-0066). A report with a time
    /// too far ahead is ignored, and so is any part of one that is older than what it would replace;
    /// both are counted.
    ///
    /// Returns the text of a safety message that the crew is to be told of (SPEC-0184): a new one, for
    /// everyone or for the own vessel, and not the state that a distress beacon says of itself.
    pub fn apply_target(
        &mut self,
        at: Monotonic,
        mmsi: u32,
        source: &SourceId,
        mut report: TargetReport,
    ) -> Option<Arc<str>> {
        let mut tell = None;
        let taken = !self.is_too_far_ahead(at) && {
            if let Some(said) = report.safety.take() {
                let for_us = said.to.is_none_or(|to| self.is_own_mmsi(to));
                let beacon_state = DistressBeacon::of(mmsi).is_some()
                    && report
                        .beacon
                        .is_some_and(|state| state != BeaconState::Unknown);
                let text = Arc::clone(&said.text);
                if self.messages.apply(at, mmsi, source, said) && for_us && !beacon_state {
                    tell = Some(text);
                }
                self.dirty = true;
            }
            let rank = self.config.device_rank(source);
            let moved = report.motion.is_some();
            let taken = self.targets.apply(at, mmsi, source, rank, report);
            if moved {
                self.remember_target(at, mmsi);
            }
            taken
        };
        self.count_ignored(taken);
        tell
    }

    /// The last hour of positions and values (SPEC-0161).
    pub fn history(&self) -> &History {
        &self.history
    }

    /// Adds the motion of a target to its track, if it was taken just now.
    fn remember_target(&mut self, at: Monotonic, mmsi: u32) {
        let Some(target) = self.targets.get(mmsi) else {
            return;
        };
        let Some(motion) = target.motion.as_ref().filter(|m| m.received == at) else {
            return;
        };
        if target.own {
            return;
        }
        let report = motion.value.position.map(|position| Point {
            point: TrackPoint {
                at,
                position,
                speed: motion.value.speed,
                course: motion.value.course,
                turn: match motion.value.turn_rate {
                    Some(TurnRate::Rate(rate)) => Some(rate),
                    _ => None,
                },
                source: motion.source.clone(),
                quality: motion.quality,
                basis: Basis::Measured,
                fix: motion.value.fix,
            },
            until: at.plus(motion.value.fresh_for),
        });
        self.history.target(at, mmsi, report);
    }

    /// Takes the selected fresh own values into the history, at most once a [`OWN_STEP`].
    fn remember(&mut self, now: Monotonic) {
        if self
            .remembered
            .is_some_and(|last| now.since(last) < OWN_STEP)
        {
            return;
        }
        self.remembered = Some(now);
        let entries = &self.entries;
        let fresh = |key: &Key| current_reading(&entries.get(key)?.shared, now);
        let number = |name: &str| match fresh(&Key::own(name).ok()?)?.value {
            Value::Number(number) => Some(number),
            _ => None,
        };
        let position = Key::own("navigation.position").ok().and_then(|key| {
            let reading = fresh(&key)?;
            let Value::Position(position) = reading.value else {
                return None;
            };
            let timeout = entries.get(&key)?.shared.timeout;
            Some(Point {
                point: TrackPoint {
                    at: reading.received,
                    position,
                    speed: number("navigation.speedOverGround"),
                    course: number("navigation.courseOverGroundTrue").map(Angle::from_radians),
                    turn: number("navigation.rateOfTurn"),
                    source: reading.source,
                    quality: reading.quality,
                    basis: reading.basis,
                    fix: None,
                },
                until: reading.received.plus(timeout),
            })
        });
        self.history.own(now, position);
        for (key, entry) in entries {
            if key.context != Context::SelfVessel {
                continue;
            }
            let Some(reading) = current_reading(&entry.shared, now) else {
                continue;
            };
            let sample = Recorded {
                at: reading.received,
                value: reading.value,
                source: reading.source,
                quality: reading.quality,
                basis: reading.basis,
            };
            self.history.value(&key.path, sample);
        }
        self.history.expire(now);
    }

    /// Whether this MMSI is the own vessel's, as set or as the transponder sends it.
    pub fn is_own_mmsi(&self, mmsi: u32) -> bool {
        self.targets.is_own(mmsi)
    }

    /// The own MMSI as the skipper set it (SPEC-0076); `None` to learn it from the transponder.
    pub fn set_own_mmsi(&mut self, mmsi: Option<u32>) {
        self.targets.set_own(mmsi);
    }

    /// Takes the MMSI that the own transponder sends: the target with it is marked as the own vessel
    /// (SPEC-0066). An MMSI of 0 or of a distress beacon is never taken.
    pub fn apply_own_mmsi(&mut self, at: Monotonic, source: &SourceId, mmsi: u32) {
        let taken = !self.is_too_far_ahead(at) && {
            let rank = self.config.device_rank(source);
            self.targets.apply_own(at, mmsi, source, rank)
        };
        self.count_ignored(taken);
    }

    /// Applies one message about the course that `sender`, a connection and a device, says it is steering
    /// (SPEC-0069). One that is older than the last of its type, or too far ahead, is ignored and counted.
    pub fn apply_course(&mut self, at: Monotonic, sender: &SourceId, statement: CourseStatement) {
        let taken = !self.is_too_far_ahead(at) && {
            let rank = self.config.device_rank(sender);
            self.courses.apply(at, sender, rank, statement)
        };
        self.count_ignored(taken);
    }

    /// Drops what the devices of one connection said about their course: the connection at this place of
    /// [`Config::with_devices`]. Snapshots lose it at the next [`Store::tick`].
    pub fn forget_courses(&mut self, connection: usize) {
        self.courses.forget(connection);
    }

    /// Takes new settings while running (SPEC-0077). Every value stays; a new order of preference is
    /// followed at the next tick, without waiting for the failback time.
    pub fn reconfigure(&mut self, config: Config) {
        let leaders: BTreeSet<&Key> = config.following.values().collect();
        self.leaders = leaders
            .into_iter()
            .map(|key| Leader {
                key: key.clone(),
                device: None,
                moved: false,
            })
            .collect();
        self.config = config;
        for (key, entry) in &mut self.entries {
            let before = entry.order();
            let path_config = self.config.paths.get(key);
            let timeout = path_config.map_or(self.config.default_timeout, |c| c.timeout);
            if entry.shared.timeout != timeout {
                Arc::make_mut(&mut entry.shared).timeout = timeout;
            }
            entry.priority = path_config.map_or_else(Vec::new, |c| c.priority.clone());
            entry.failback = path_config
                .and_then(|c| c.failback)
                .unwrap_or(self.config.default_failback);
            entry.role = role(&self.config, &self.leaders, key);
            for (track, source) in entry.tracks.iter_mut().zip(&entry.shared.sources) {
                track.device = self.config.device(&source.id);
                track.connection = self.config.device_rank(&source.id);
            }
            // Only a change between sources that have a place in both orders: one that comes or goes
            // moves nobody past anybody.
            let after = entry.order();
            entry.reordered |= before
                .iter()
                .filter(|index| after.contains(index))
                .ne(after.iter().filter(|index| before.contains(index)));
        }
        // Where the leaders are now, so that the next tick does not take them for moved.
        for leader in &mut self.leaders {
            let entry = self.entries.get(&leader.key);
            leader.device = entry.and_then(Entry::selected_device).cloned();
        }
        let config = &self.config;
        self.targets.rerank(|source| config.device_rank(source));
        self.courses.rerank(|source| config.device_rank(source));
        self.dirty = true;
    }

    /// Withdraws the sources whose names start like these, as a connection that is gone does
    /// (SPEC-0077): at the next tick they have no valid data, their last readings stay, and they start
    /// over when they speak again. What they said the own MMSI and their course are is forgotten.
    pub fn withdraw(&mut self, prefixes: &[String]) {
        for entry in self.entries.values_mut() {
            entry.dropped_lost.retain(|id| !named(id, prefixes));
            if !entry.shared.sources.iter().any(|s| named(&s.id, prefixes)) {
                continue;
            }
            let path = Arc::make_mut(&mut entry.shared);
            for (source, track) in path.sources.iter_mut().zip(&mut entry.tracks) {
                if named(&source.id, prefixes) {
                    source.health = SourceHealth::NoValidData;
                    source.last_arrival = Monotonic::ZERO;
                    track.usable_since = None;
                    track.lost = false;
                }
            }
        }
        self.refused_values.retain(|(_, source), _| {
            !prefixes
                .iter()
                .any(|prefix| source.as_str().starts_with(prefix.as_str()))
        });
        self.targets.withdraw(prefixes);
        self.courses.withdraw(prefixes);
        self.dirty = true;
    }

    /// Applies the statements of one observation, which arrived at `at`: those of one message, or
    /// those worked out together. A statement whose origin may not be live is counted and not kept
    /// (SPEC-0142).
    pub fn apply_group(
        &mut self,
        at: Monotonic,
        origin: StatementOrigin,
        statements: impl IntoIterator<Item = Statement>,
    ) {
        self.observations = self.observations.saturating_add(1);
        for statement in statements {
            self.apply_one(at, origin, statement);
        }
    }

    /// Applies one statement read from an input, an observation of its own.
    pub fn apply_statement(&mut self, at: Monotonic, statement: Statement) {
        self.apply_group(at, StatementOrigin::Input, [statement]);
    }

    /// The reports that were not kept because of their origin.
    pub fn outside_origin(&self) -> u64 {
        self.outside_origin
    }

    fn apply_one(&mut self, at: Monotonic, origin: StatementOrigin, statement: Statement) {
        if !origin.may_be_live() {
            self.outside_origin = self.outside_origin.saturating_add(1);
            return;
        }
        let Statement {
            subject,
            content,
            source,
            basis,
            valid,
        } = statement;
        let (path, report) = match content {
            Content::Value {
                path,
                value,
                quality,
            } => (path, Report::Value { value, quality }),
            Content::NoValidData { path } => (path, Report::NoValidData),
            // Records are applied by whoever keeps their kind.
            Content::Record(_) => return,
        };
        let stamp = Stamp {
            basis,
            valid,
            origin,
            observation: self.observations,
        };
        self.put(at, &Key::new(subject, path), &source, report, stamp);
    }

    /// Applies one report of a measured value without a time of its sender's. A report older than the source's previous one, or
    /// further ahead of the latest tick than `Config::with_max_future`, is ignored and counted.
    /// Nothing is selected or published until the next [`Store::tick`].
    pub fn apply(&mut self, at: Monotonic, key: &Key, source: &SourceId, report: Report) {
        self.observations = self.observations.saturating_add(1);
        let stamp = Stamp {
            basis: Basis::Measured,
            valid: None,
            origin: StatementOrigin::Input,
            observation: self.observations,
        };
        self.put(at, key, source, report, stamp);
    }

    /// Counts a report that its path's contract refused.
    fn refuse(&mut self, key: &Key, source: &SourceId) {
        self.outside_contract = self.outside_contract.saturating_add(1);
        let pair = (key.path.clone(), source.clone());
        if self.refused_values.len() < MAX_REFUSED || self.refused_values.contains_key(&pair) {
            let count = self.refused_values.entry(pair).or_default();
            *count = count.saturating_add(1);
        }
    }

    fn put(&mut self, at: Monotonic, key: &Key, source: &SourceId, report: Report, stamp: Stamp) {
        if self.is_too_far_ahead(at) {
            self.ignored = self.ignored.saturating_add(1);
            return;
        }
        let contracts = self.config.contracts;
        // Looked up once: a key that is here has its path's contract with it.
        let entry = match self.entries.get_mut(key) {
            Some(entry) => {
                if contracts
                    && !entry
                        .contract
                        .is_some_and(|contract| keeps(contract, &report))
                {
                    self.refuse(key, source);
                    return;
                }
                entry
            }
            None => {
                let contract = contracts.then(|| contract::of(key.path.as_str())).flatten();
                if contracts && !contract.is_some_and(|contract| keeps(contract, &report)) {
                    self.refuse(key, source);
                    return;
                }
                if self.entries.len() >= MAX_KEYS {
                    self.refused = self.refused.saturating_add(1);
                    return;
                }
                self.entries.entry(key.clone()).or_insert_with(|| {
                    let path_config = self.config.paths.get(key);
                    Entry {
                        shared: Arc::new(PathState {
                            timeout: path_config.map_or(self.config.default_timeout, |c| c.timeout),
                            max_future: self.config.max_future,
                            sources: Vec::new(),
                            selected: None,
                        }),
                        tracks: Vec::new(),
                        dropped_lost: Vec::new(),
                        priority: path_config.map_or_else(Vec::new, |c| c.priority.clone()),
                        failback: path_config
                            .and_then(|c| c.failback)
                            .unwrap_or(self.config.default_failback),
                        role: role(&self.config, &self.leaders, key),
                        reordered: false,
                        contract,
                    }
                })
            }
        };
        let position = entry
            .shared
            .sources
            .iter()
            .position(|known| known.id == *source);
        if let Some(index) = position
            && entry
                .shared
                .sources
                .get(index)
                .is_some_and(|known| at < known.last_arrival)
        {
            self.ignored = self.ignored.saturating_add(1);
            return;
        }
        if position.is_none() && entry.shared.sources.len() >= MAX_SOURCES_PER_KEY {
            let connection = self.config.device_rank(source);
            if !entry.make_room(self.last_tick, source, connection) {
                self.refused = self.refused.saturating_add(1);
                return;
            }
            self.evicted = self.evicted.saturating_add(1);
        }
        let timeout = entry.shared.timeout;
        let path = Arc::make_mut(&mut entry.shared);
        let index = position.unwrap_or_else(|| {
            path.sources.push(SourceState {
                id: source.clone(),
                sample: None,
                health: SourceHealth::Good,
                last_arrival: at,
            });
            let was_lost = entry.dropped_lost.iter().position(|id| id == source);
            if let Some(dropped) = was_lost {
                entry.dropped_lost.remove(dropped);
            }
            entry.tracks.push(Track {
                usable_since: None,
                device: self.config.device(source),
                connection: self.config.device_rank(source),
                lost: was_lost.is_some(),
                told: false,
                history: plausibility::History::default(),
            });
            path.sources.len().saturating_sub(1)
        });
        let Some(state) = path.sources.get_mut(index) else {
            return;
        };
        // A source that went quiet for longer than the timeout, or said it has no data, is no
        // longer "continuously usable", even if no tick saw the gap.
        let broken = at.since(state.last_arrival) > timeout || report == Report::NoValidData;
        if broken && let Some(track) = entry.tracks.get_mut(index) {
            track.usable_since = None;
        }
        state.last_arrival = at;
        match report {
            Report::Value { value, quality } => {
                let check = plausibility::Check::of(key.path.as_str()).filter(|_| {
                    self.config.plausibility
                        && quality == Quality::Good
                        && key.context == Context::SelfVessel
                });
                let quality = match (check, entry.tracks.get_mut(index)) {
                    (Some(check), Some(track)) => track.history.judge(check, &value, at),
                    _ => quality,
                };
                state.sample = Some(Sample {
                    value,
                    quality,
                    basis: stamp.basis,
                    valid: stamp.valid,
                    origin: stamp.origin,
                    observation: stamp.observation,
                    received: at,
                });
                state.health = SourceHealth::Good;
            }
            Report::NoValidData => state.health = SourceHealth::NoValidData,
        }
        self.dirty = true;
    }

    /// Looks at every key at `now`: fails over, switches back, raises events, and publishes a new
    /// snapshot if anything changed and at least the publish interval has passed since the last one.
    /// Returns whether a snapshot was published. A `now` before the previous tick is ignored and
    /// counted.
    pub fn tick(&mut self, now: Monotonic) -> bool {
        if now < self.last_tick {
            self.ignored = self.ignored.saturating_add(1);
            return false;
        }
        self.last_tick = now;
        self.ticked = true;
        let before = self.events.len();
        // The leaders first, so that their followers see where they are now and not a tick later.
        for leader in &mut self.leaders {
            leader.moved = false;
            let Some(entry) = self.entries.get_mut(&leader.key) else {
                continue;
            };
            update(&leader.key, entry, now, None, &mut self.events);
            if entry.selected_device() != leader.device.as_ref() {
                leader.device = entry.selected_device().cloned();
                leader.moved = true;
            }
        }
        for (key, entry) in &mut self.entries {
            let leader = match entry.role {
                Role::Leader => continue,
                Role::Alone => None,
                Role::Follower(index) => self.leaders.get(index),
            };
            update(key, entry, now, leader, &mut self.events);
        }
        let (courses_changed, change) = self.courses.tick(now);
        if let Some((change, key)) = change.zip(received_course_key()) {
            self.events.push(SourceChanged {
                key,
                from: change.from,
                to: change.to,
                reason: change.reason,
                at: now,
            });
        }
        self.dirty |= courses_changed || self.events.len() > before;
        recoveries(&mut self.entries, &mut self.courses, now, &mut self.events);
        if let Some(excess) = self.events.len().checked_sub(MAX_EVENTS).filter(|&n| n > 0) {
            self.events.drain(..excess);
            self.dropped_events = self.dropped_events.saturating_add(excess as u64);
        }
        self.dirty |= self.targets.tick(now);
        self.dirty |= self.messages.tick(now);
        self.remember(now);
        self.publish_if_due(now)
    }

    fn publish_if_due(&mut self, now: Monotonic) -> bool {
        let due = self
            .last_publish
            .is_none_or(|last| now.since(last) >= self.config.publish_interval);
        if !self.dirty || !due {
            return false;
        }
        self.sequence = self.sequence.saturating_add(1);
        let keys = self
            .entries
            .iter()
            .map(|(key, entry)| (key.clone(), Arc::clone(&entry.shared)))
            .collect();
        self.cell.store(Arc::new(Snapshot {
            sequence: self.sequence,
            published: now,
            keys,
            targets: self.targets.list(),
            messages: self.messages.list(),
            courses: self.courses.list(),
        }));
        self.last_publish = Some(now);
        self.dirty = false;
        true
    }
}

/// Whether a key follows or is followed.
fn role(config: &Config, leaders: &[Leader], key: &Key) -> Role {
    let place = |key: &Key| leaders.iter().position(|leader| leader.key == *key);
    match config.following.get(key).and_then(place) {
        Some(leader) => Role::Follower(leader),
        None if place(key).is_some() => Role::Leader,
        None => Role::Alone,
    }
}

/// Whether a source's last report is a value that is fresh at `now`.
fn source_usable(path: &PathState, index: usize, now: Monotonic) -> bool {
    path.sources.get(index).is_some_and(|source| {
        source.health == SourceHealth::Good
            && source
                .sample
                .as_ref()
                .is_some_and(|sample| sample.is_fresh(now, path.timeout, path.max_future))
    })
}

/// Moves the selection of a key if it must move at `now`, and adds the event that says so. The events
/// are pushed and not returned: this runs for every key on every tick, and most have none.
fn update(
    key: &Key,
    entry: &mut Entry,
    now: Monotonic,
    leader: Option<&Leader>,
    events: &mut Vec<SourceChanged>,
) {
    let device = leader.and_then(|leader| leader.device.as_ref());
    let Some(change) = select(entry, now, device) else {
        return;
    };
    let path = Arc::make_mut(&mut entry.shared);
    let id = |index: Option<usize>| Some(path.sources.get(index?)?.id.clone());
    let (from, to) = (id(path.selected), id(change.to));
    let reason = if leader.is_some_and(|leader| leader.moved) {
        ChangeReason::Followed
    } else {
        change.reason
    };
    let lost = matches!(
        reason,
        ChangeReason::Timeout | ChangeReason::NoValidData | ChangeReason::Followed
    );
    if lost && let Some(track) = path.selected.and_then(|index| entry.tracks.get_mut(index)) {
        track.lost = true;
        track.told = false;
    }
    if let Some(track) = change.to.and_then(|index| entry.tracks.get_mut(index)) {
        track.lost = false;
    }
    path.selected = change.to;
    events.push(SourceChanged {
        key: key.clone(),
        from,
        to,
        reason,
        at: now,
    });
}

struct Change {
    to: Option<usize>,
    reason: ChangeReason,
}

/// Tells which lost sources have been usable for the failback time again. Recovery belongs to a
/// source and not to one key, so each time one more of its values joins, every value it has
/// recovered is told: who listens can see whether all it needs are back at once.
fn recoveries(
    entries: &mut BTreeMap<Key, Entry>,
    courses: &mut CourseWriter,
    now: Monotonic,
    events: &mut Vec<SourceChanged>,
) {
    // Empty, and so not allocated, on every tick but the one that finds a recovery.
    let mut news: Vec<SourceId> = Vec::new();
    for entry in entries.values_mut() {
        for (source, track) in entry.shared.sources.iter().zip(&mut entry.tracks) {
            if !track.recovered(now, entry.failback) {
                track.told = false;
            } else if !track.told && !news.contains(&source.id) {
                news.push(source.id.clone());
            }
        }
    }
    courses.recovery_news(now, &mut news);
    if news.is_empty() {
        return;
    }
    for (key, entry) in entries {
        let path = &entry.shared;
        let selected = path.selected.and_then(|index| path.sources.get(index));
        for (source, track) in path.sources.iter().zip(&mut entry.tracks) {
            if news.contains(&source.id) && track.recovered(now, entry.failback) {
                track.told = true;
                events.push(SourceChanged {
                    key: key.clone(),
                    from: Some(source.id.clone()),
                    to: selected.map(|selected| selected.id.clone()),
                    reason: ChangeReason::Recovered,
                    at: now,
                });
            }
        }
    }
    if let Some(key) = received_course_key() {
        for (from, to) in courses.tell_recovered(now, &news) {
            events.push(SourceChanged {
                key: key.clone(),
                from: Some(from),
                to,
                reason: ChangeReason::Recovered,
                at: now,
            });
        }
    }
}

/// Decides which source a key should use at `now`, and updates how long each has been usable.
/// Only the sources of `device` can be selected, if one is given. Returns a change if the selection
/// must move.
fn select(entry: &mut Entry, now: Monotonic, device: Option<&Device>) -> Option<Change> {
    let count = entry.shared.sources.len();
    // No allocation here: this runs for every key on every tick.
    for (index, track) in entry.tracks.iter_mut().enumerate() {
        let usable = source_usable(&entry.shared, index, now);
        track.usable_since = if usable {
            track.usable_since.or(Some(now))
        } else {
            None
        };
    }
    // The usable source with the best rank.
    let best = (0..count)
        .filter(|&index| entry.usable(index, now, device))
        .filter_map(|index| entry.rank(index).map(|rank| (rank, index)))
        .min()
        .map(|(_, index)| index);
    let current = entry.shared.selected;
    let reordered = std::mem::take(&mut entry.reordered);
    match (current, best) {
        (None, Some(best)) => Some(Change {
            to: Some(best),
            reason: ChangeReason::Selected,
        }),
        (Some(current), best) if !entry.usable(current, now, device) => {
            let reason = match entry.shared.sources.get(current).map(|s| s.health) {
                Some(SourceHealth::NoValidData) => ChangeReason::NoValidData,
                _ => ChangeReason::Timeout,
            };
            Some(Change { to: best, reason })
        }
        (Some(current), Some(best)) if best != current && reordered => Some(Change {
            to: Some(best),
            reason: ChangeReason::Reconfigured,
        }),
        (Some(current), Some(best)) if best != current => {
            let steady = entry
                .tracks
                .get(best)
                .and_then(|track| track.usable_since)
                .is_some_and(|since| now.since(since) >= entry.failback);
            steady.then_some(Change {
                to: Some(best),
                reason: ChangeReason::Failback,
            })
        }
        // Nothing selected and nothing usable, or the selected source is still the best.
        _ => None,
    }
}

#[cfg(test)]
mod tests;
