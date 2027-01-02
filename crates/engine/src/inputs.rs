//! Connections to the data store (SPEC-0051): the threads of `transport`, the lines they read, and the
//! store they fill. Connections come, change and go while it runs (SPEC-0077).

pub mod alert_output;
pub(crate) mod app;
pub mod course_output;
pub mod documents;
pub mod join;
pub mod relay;

use std::collections::{BTreeMap, BTreeSet};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use engine_api::Monotonic;
use engine_api::{
    Alert, AlertId, Bearings, Content, Details, Identity, Kind as Station, NotAcknowledged,
    NotEnded, NotRaised, NotSilenced, Output, OutputState, Priority, Record, SavedCourse, SourceId,
    Statement, Subject, Switched, Transition,
};
use engine_api::{
    DateSource, EngineDate, Freshness, Key, Quality, Reading, RefusedValue, SourceHealth, Value,
};
use geodesy::magnetic::{Date, Models};
use geodesy::{Angle, Position};
use ingest::mapping::assigned::Assignment;
use ingest::mapping::{Origin, source_prefixes, store_config_ranked};
use ingest::n2k::candump::{CandumpLine, parse_candump};
use ingest::n2k::claim::Identity as BusIdentity;
use ingest::n2k::stream::GatewayFormat;
use ingest::nmea0183::tag::{self, TagTime};
use ingest::output::OutputPolicy;
use ingest::receive::senders::Senders;
use ingest::receive::{Gateway, Received, Rejection, Sentences};
use ingest::stream::frame::Framing;
use ingest::stream::replay::Speed;
use navcore::active_course::{DEFAULT_ARRIVAL_RADIUS, Fix, Navigator};
use navcore::alerts::{Alerts, AlertsCell, NOT_SAVED, Raise, RefusedCell, Times};
use navcore::anchor::{Watch, Watcher};
use navcore::beacons::{Beacons, SILENT_AFTER, Sighting};
use navcore::collision::{ApproachCell, Assessor, Limits, Own};
use navcore::date::DateKeeper;
use navcore::datum::Datums;
use navcore::device_alerts::{DeviceAlerts, Refused};
use navcore::devices::{Devices, DevicesCell};
use navcore::dsc_calls::DscCalls;
use navcore::engine_warnings::EngineWarnings;
use navcore::history::History;
use navcore::limits::{Limit, Monitor, Sample};
use navcore::own_mmsi::Check;
use navcore::radar::{Radar, RadarCell};
use navcore::received_routes::{ReceivedRoutes, ReceivedRoutesCell};
use navcore::receivers::{Receivers, ReceiversCell};
use navcore::store::{ChangeReason, SnapshotCell, Store};
use navcore::targets::raise_safety_text;
use navcore::variation::MagneticVariation;
use navcore::wind::TrueWind;
use transport::file::LogFile;
use transport::serial::Serial;
use transport::socketcan::SocketCan;
use transport::tcp::Tcp;
use transport::tcp::server::{DEFAULT_LIMIT, ServerConfig, ServerEndpoint, TcpServer};
use transport::udp::Udp;
use transport::{
    BaudMode, Config, ConnectionId, Endpoint, Event, Handle, Reason, RunClock, State, Time,
    send_to_all, spawn,
};

use alert_output::AlertOutput;
use course_output::{CourseBearings, CourseOutput, CourseSentence, Ready};
use documents::{Baud, Connection, Kind, preference};
use ingest::output::{AlertFormat, Outgoing, Protocol, RelayKind};
use join::Joins;
use relay::{Relay, Target};

use crate::actions::Service;
use crate::recording::{Line, Recorder};

/// The longest the loop waits before it ticks the store.
pub const TICK: Duration = Duration::from_millis(50);

/// Events that may wait for the engine; more lines than this are dropped and counted.
const QUEUE: usize = 1024;

/// How far a line's time may be from the engine's date and still be taken to be now, in
/// milliseconds: a date from satellite time is right to about a second, and a tag time is often a
/// whole second (SPEC-0372).
const DATE_ACCURACY: i64 = 2000;

/// How long a connection may take to open for the first time before what cannot be handed to it
/// counts as lost (SPEC-0145, criterion 13).
const OPENING_PATIENCE: Duration = Duration::from_secs(1);

/// The longest a closing UDP connection is waited for: its reads time out ten times as often.
const UDP_CLOSE: Duration = Duration::from_secs(1);

/// The gap between the lines of a log that carry no time.
const LOG_GAP: Duration = Duration::from_millis(100);

/// Where a satellite time is in the store.
const DATE_TIME: &str = "navigation.datetime";

/// How long a date that a log said stands for the variation.
const PLAYED_FOR: Duration = Duration::from_secs(5);

/// No satellite time: frames are stamped by the computer's clock.
const NO_OFFSET: i64 = i64::MIN;

/// The time the app was built, in milliseconds since 1970 (see `build.rs`).
pub(crate) fn built_at() -> i64 {
    env!("BUILT_AT_SECONDS")
        .parse::<i64>()
        .unwrap_or_default()
        .saturating_mul(1000)
}

/// What has happened on one connection.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Status {
    /// The last state its thread reported.
    pub state: Option<State>,
    /// Why it last went down; kept while it is retried, cleared when it is connected again.
    pub down: Option<Reason>,
    /// Lines read.
    pub lines: u64,
    /// Lines that gave something for the store, or a part of an AIS message.
    pub used: u64,
    /// Lines that were not UTF-8.
    pub not_text: u64,
    /// Lines with a bad tag block, checksum or sentence, or an AIS message that cannot be read.
    pub invalid: u64,
    /// Sentences of a type that is not decoded.
    pub unsupported: u64,
    /// Decoded sentences that fill no path.
    pub no_values: u64,
    /// AIS messages given up because a sentence was missing (SPEC-0066).
    pub incomplete: u64,
    /// Lines of a sender there was no room for (SPEC-0115).
    pub crowded: u64,
}

/// What turns the lines of one connection into something for the store.
#[derive(Debug)]
enum Reader {
    Sentences(Sentences),
    Gateway(Gateway),
}

impl Reader {
    fn receive(&mut self, at: Duration, line: &[u8]) -> Result<Received, Rejection> {
        match self {
            Self::Sentences(sentences) => sentences.receive(at, line),
            Self::Gateway(gateway) => gateway.receive(at, line),
        }
    }
}

/// One connection of a [`Pipeline`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Source {
    /// What its sources are called by.
    pub name: String,
    /// The gateway whose lines it carries; `None` for NMEA 0183.
    pub format: Option<GatewayFormat>,
    /// The one interface of a `candump` log that is read (SPEC-0087).
    pub interface: Option<String>,
    /// How late its data is known to be (SPEC-0074).
    pub late: Duration,
    /// A line that says its time is as late as that says (SPEC-0372).
    pub late_from_tags: bool,
    /// What its transducers measure (SPEC-0075).
    pub transducers: Vec<Assignment>,
    /// A log that is being played: its times are never the date now (SPEC-0153).
    pub log: bool,
    /// A CAN interface: frames are written to it, and the engine is a device on its bus
    /// (SPEC-0251).
    pub can: bool,
    /// On an engine's own bus: its engine values may be relayed, and nothing is written to it
    /// (SPEC-0252).
    pub engine_bus: bool,
    /// The server it is a place of (SPEC-0157).
    pub server: Option<String>,
    /// The port a UDP connection listens on, and the one it sends to.
    pub udp: Option<(u16, Option<u16>)>,
    /// How preferred it is, a lower one coming first (SPEC-0169).
    pub tier: u32,
}

/// A connection with what reads the lines of each of its senders (SPEC-0115).
#[derive(Debug)]
struct Slot {
    source: Source,
    senders: Senders<Reader>,
    /// What the readers of senders that have left gave up (SPEC-0066).
    incomplete_of_gone: u64,
}

impl Slot {
    fn new(source: Source) -> Self {
        let senders = Senders::new(Origin::new(&source.name));
        Self {
            source,
            senders,
            incomplete_of_gone: 0,
        }
    }
}

/// The connection whose input an alert is about: of the device that sent it, or of the source it
/// names. `None` for one that no connection speaks for.
fn connection_of(identity: &Identity) -> Option<&str> {
    let name = match (&identity.origin, &identity.subject) {
        (engine_api::Origin::Device { source, .. }, _) => source,
        (_, Subject::Source(source)) => source,
        _ => return None,
    };
    let rest = name
        .strip_prefix("nmea0183:")
        .or_else(|| name.strip_prefix("nmea2000:"))?;
    rest.split(':').next()
}

/// The sender that a recorded line names: in its tag block, or as the interface of a frame.
fn recorded_sender(line: &[u8]) -> Option<IpAddr> {
    let text = std::str::from_utf8(line).ok()?;
    if text.starts_with('(') {
        return match parse_candump(text).ok()? {
            CandumpLine::Frame(frame) => frame.interface?.parse().ok(),
            CandumpLine::Other => None,
        };
    }
    tag::split(text).ok()?.tag?.ok()?.address
}

/// What reads the lines of one sender of `source`, whose sources are named after `origin`.
fn reader_of(source: &Source, origin: Origin) -> Reader {
    match source.format {
        Some(format) => {
            let gateway = Gateway::new(origin, format);
            Reader::Gateway(match &source.interface {
                Some(interface) => gateway.with_interface(interface),
                None => gateway,
            })
        }
        None => Reader::Sentences(Sentences::with_assigned(origin, source.transducers.clone())),
    }
}

/// The part of the loop with no I/O: events in, a ticked store out. A connection id is a place in the
/// pipeline; [`Pipeline::prefer`] says the order of preference, which is at first that of the ids.
#[derive(Debug)]
pub struct Pipeline {
    store: Store,
    /// The true winds computed from what the store has (SPEC-0098).
    true_wind: TrueWind,
    /// The variation computed from the magnetic model (SPEC-0148).
    variation: MagneticVariation,
    model_first: bool,
    /// Chooses the date (SPEC-0153).
    dates: DateKeeper,
    /// The date that a log which is played last said, and when.
    played: Option<(i64, Monotonic)>,
    /// What the computer's clock showed, and when it was looked at.
    computer: Option<(i64, Monotonic)>,
    alerts: Alerts,
    engine_warnings: EngineWarnings,
    /// The sources that were taken away since the last tick: that they stop is no loss.
    withdrawn: Vec<String>,
    slots: Vec<Option<Slot>>,
    statuses: Vec<Status>,
    /// The ids, the preferred one first.
    order: Vec<usize>,
    source_changes: u64,
    anchor: Watcher,
    navigator: Navigator,
    arrival_radius: f64,
    course: Option<engine_api::ActiveCourse>,
    device_alerts: DeviceAlerts,
    receivers: Receivers,
    devices: Devices,
    routes_heard: ReceivedRoutes,
    radar: Radar,
    /// The connections that dropped since the last tick, as the names of their sources start.
    dropped: Vec<String>,
    /// Devices with more alerts than are kept, to be said.
    device_problems: Vec<String>,
    own_mmsi: Check,
    datums: Datums,
    limits: Monitor,
    /// What was found wrong with limits while they were watched, to be said.
    limit_problems: Vec<String>,
    beacons: Beacons,
    dsc_calls: DscCalls,
    collision: Assessor,
    /// The connections on which the engine sends a course.
    sends_course: BTreeSet<usize>,
    /// Those of them that are marked for the course output: it may come back on any.
    hears_output: Vec<usize>,
    /// What is said of the course to an autopilot (SPEC-0145).
    output: CourseOutput,
    /// The measured values passed on to other connections (SPEC-0160).
    relay: Relay,
    alert_output: AlertOutput,
    /// The engine as a device on the buses of its frame gateways (SPEC-0190).
    joins: Joins,
    /// The time of the last tick.
    ticked: Monotonic,
    /// The restored alerts that the actions have not been told of.
    to_announce: Option<Arc<Vec<Alert>>>,
    /// A log is being read: its positions must not steer anything.
    replaying: bool,
}

/// A connection that a course cannot be sent to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotAnOutput;

impl Pipeline {
    /// A pipeline for connections with these names.
    pub fn new(names: &[String]) -> Self {
        Self::with_formats(names, &[])
    }

    /// A pipeline whose connections carry these gateway formats, in the order of the names; a
    /// connection with none, or past the end of the list, is NMEA 0183.
    pub fn with_formats(names: &[String], formats: &[Option<GatewayFormat>]) -> Self {
        Self::build(names.iter().enumerate().map(|(index, name)| Source {
            name: name.clone(),
            format: formats.get(index).copied().flatten(),
            ..Source::default()
        }))
    }

    /// A pipeline whose NMEA 0183 connections have these assigned transducers (SPEC-0075), in the
    /// order of the names.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "read by the tests; no client operation yet")
    )]
    pub fn with_transducers(names: &[String], transducers: &[Vec<Assignment>]) -> Self {
        Self::build(names.iter().enumerate().map(|(index, name)| Source {
            name: name.clone(),
            transducers: transducers.get(index).cloned().unwrap_or_default(),
            ..Source::default()
        }))
    }

    fn build(sources: impl Iterator<Item = Source>) -> Self {
        let slots: Vec<Option<Slot>> = sources.map(|source| Some(Slot::new(source))).collect();
        let order: Vec<usize> = (0..slots.len()).collect();
        Self {
            store: Store::new(config_of(&slots, &order, true)),
            true_wind: TrueWind::default(),
            variation: MagneticVariation::default(),
            model_first: true,
            dates: DateKeeper::new(built_at()),
            computer: None,
            played: None,
            alerts: Alerts::default(),
            engine_warnings: EngineWarnings::default(),
            withdrawn: Vec::new(),
            statuses: vec![Status::default(); slots.len()],
            slots,
            order,
            anchor: Watcher::default(),
            navigator: Navigator::default(),
            arrival_radius: DEFAULT_ARRIVAL_RADIUS,
            course: None,
            device_alerts: DeviceAlerts::default(),
            receivers: Receivers::default(),
            devices: Devices::default(),
            routes_heard: ReceivedRoutes::default(),
            radar: Radar::default(),
            dropped: Vec::new(),
            device_problems: Vec::new(),
            own_mmsi: Check::default(),
            datums: Datums::default(),
            limits: Monitor::default(),
            limit_problems: Vec::new(),
            beacons: Beacons::default(),
            dsc_calls: DscCalls::default(),
            collision: Assessor::default(),
            source_changes: 0,
            sends_course: BTreeSet::new(),
            hears_output: Vec::new(),
            output: CourseOutput::default(),
            relay: Relay::default(),
            alert_output: AlertOutput::default(),
            joins: Joins::default(),
            ticked: Monotonic::ZERO,
            to_announce: None,
            replaying: false,
        }
    }

    /// Adds a connection as the least preferred one. `None` when there is no id left.
    pub fn add(&mut self, source: &Source) -> Option<ConnectionId> {
        self.add_avoiding(source, &BTreeSet::new())
    }

    /// [`Pipeline::add`], with ids that may not be given yet: events of their last connection may
    /// still be on the way.
    fn add_avoiding(&mut self, source: &Source, avoid: &BTreeSet<usize>) -> Option<ConnectionId> {
        let index = (0..).find(|index| {
            !avoid.contains(index) && self.slots.get(*index).is_none_or(Option::is_none)
        })?;
        let id = ConnectionId::try_from(index).ok()?;
        if index >= self.slots.len() {
            self.slots.resize_with(index + 1, || None);
            self.statuses.resize(index + 1, Status::default());
        }
        if let Some(slot) = self.slots.get_mut(index) {
            *slot = Some(Slot::new(source.clone()));
        }
        self.order.push(index);
        self.arrange();
        Some(id)
    }

    /// Takes a connection away: its values are no longer live, what it said of the own vessel is
    /// forgotten, and nothing more is taken from it.
    pub fn remove(&mut self, connection: ConnectionId) {
        let index = usize::from(connection);
        self.dates.forget(index);
        let Some(slot) = self.slots.get_mut(index).and_then(Option::take) else {
            return;
        };
        let origin = Origin::new(&slot.source.name);
        let prefixes = source_prefixes(&origin);
        self.store.withdraw(&prefixes);
        self.withdrawn.extend(prefixes);
        if let Some(status) = self.statuses.get_mut(index) {
            *status = Status::default();
        }
        self.order.retain(|&other| other != index);
        self.sends_course.remove(&index);
        self.hears_output.retain(|&other| other != index);
        self.output.removed(connection);
        self.relay.removed(connection);
        self.alert_output.removed(connection);
        self.joins.lost(connection);
        if self.output.connection().is_none() {
            self.forget_output();
        }
        self.arrange();
    }

    /// Says the order of preference, each connection with its tier (SPEC-0169); connections that
    /// are not named come after, as they were.
    pub fn prefer(&mut self, connections: &[(ConnectionId, u32)]) {
        let mut changed = false;
        for &(id, tier) in connections {
            let slot = self.slots.get_mut(usize::from(id)).and_then(Option::as_mut);
            if let Some(slot) = slot {
                changed |= slot.source.tier != tier;
                slot.source.tier = tier;
            }
        }
        let mut order: Vec<usize> = connections
            .iter()
            .map(|&(id, _)| usize::from(id))
            .filter(|index| self.order.contains(index))
            .collect();
        let rest: Vec<usize> = self
            .order
            .iter()
            .copied()
            .filter(|index| !order.contains(index))
            .collect();
        order.extend(rest);
        if changed || order != self.order {
            self.order = order;
            self.arrange();
        }
    }

    /// Gives the store the settings of the connections there are now.
    fn arrange(&mut self) {
        self.store
            .reconfigure(config_of(&self.slots, &self.order, self.model_first));
    }

    /// The magnetic model in force, and whether it is used before an instrument (SPEC-0148).
    pub fn set_variation(&mut self, models: Models, model_first: bool) {
        self.variation.set_models(models);
        self.model_first = model_first;
        self.arrange();
    }

    /// Takes newer magnetic models into use (SPEC-0174).
    pub fn set_models(&mut self, models: Models) {
        self.variation.set_models(models);
    }

    /// What the computer's clock showed at `at`, in milliseconds since 1970.
    pub fn set_computer_clock(&mut self, millis: i64, at: Monotonic) {
        self.computer = Some((millis, at));
    }

    /// Takes `millis` as the time the app was built, for tests.
    #[cfg(test)]
    pub fn set_built(&mut self, millis: i64) {
        self.dates = DateKeeper::new(millis);
    }

    /// What the computer's clock showed, or will show, at `at`.
    fn computer_at(&self, at: Monotonic) -> Option<i64> {
        let (millis, looked) = self.computer?;
        let by = |time: Duration| i64::try_from(time.as_millis()).unwrap_or(i64::MAX);
        Some(
            millis
                .saturating_add(by(at.since(looked)))
                .saturating_sub(by(looked.since(at))),
        )
    }

    /// What chooses the date, for whoever reads it from another thread.
    pub(crate) fn dates(&self) -> &DateKeeper {
        &self.dates
    }

    /// The engine's date at `now` (SPEC-0153).
    pub fn date(&self, now: Monotonic) -> EngineDate {
        self.dates.date(now, self.computer_at(now))
    }

    /// How late a line that says its time is, by the engine's date; `None` when it says none, or
    /// when either time cannot be relied on (SPEC-0372).
    fn measured_lateness(&self, at: Monotonic, bytes: &[u8]) -> Option<Duration> {
        let line = std::str::from_utf8(bytes).ok()?;
        let said = match tag::split(line).ok()?.tag?.ok()?.time? {
            TagTime::Seconds(seconds) => seconds.checked_mul(1000)?,
            TagTime::Milliseconds(millis) => millis,
        };
        let date = self.date(at);
        if !matches!(
            date.source,
            DateSource::ComputerChecked | DateSource::Satellites
        ) {
            return None;
        }
        let age = date.millis?.checked_sub(i64::try_from(said).ok()?)?;
        if age > DATE_ACCURACY {
            u64::try_from(age).ok().map(Duration::from_millis)
        } else {
            (age >= -DATE_ACCURACY).then_some(Duration::ZERO)
        }
    }

    /// Gives the date keeper the satellite time that a line of a live connection said.
    fn hear_date(&mut self, index: usize, at: Monotonic, statements: &[Statement]) {
        let live = self.slots.get(index).and_then(Option::as_ref);
        let Some(log) = live.map(|slot| slot.source.log) else {
            return;
        };
        for statement in statements {
            let Content::Value {
                path,
                value: Value::Time(millis),
                quality: Quality::Good,
            } = &statement.content
            else {
                continue;
            };
            if path.as_str() != DATE_TIME {
                continue;
            }
            if log {
                self.played = Some((*millis, at));
                continue;
            }
            let source = statement.source.as_str();
            let zda = source.starts_with("nmea0183:") && source.ends_with("ZDA");
            let computer = self.computer_at(at);
            self.dates.report(index, source, zda, *millis, at, computer);
        }
    }

    /// The date for the variation. While a log is played it is the log's, where that says one.
    fn variation_date(&self, now: Monotonic) -> Option<Date> {
        let played = self
            .played
            .filter(|(_, at)| self.replaying && now.since(*at) <= PLAYED_FOR);
        let millis = match played {
            Some((millis, _)) => Some(millis),
            None => self.date(now).millis,
        };
        millis.map(|millis| Date::from_unix_seconds(millis.div_euclid(1000)))
    }

    /// The own MMSI as the skipper set it (SPEC-0076).
    pub fn set_own_mmsi(&mut self, mmsi: Option<u32>) {
        self.store.set_own_mmsi(mmsi);
        self.own_mmsi.set(mmsi);
    }

    /// Says whether the engine sends a course on a connection. While it does, no course is taken from
    /// there, and what was taken before is dropped: behind a multiplexer the engine would hear itself
    /// (SPEC-0069).
    pub fn set_sends_course(&mut self, connection: ConnectionId, sends: bool) {
        let index = usize::from(connection);
        if sends {
            self.sends_course.insert(index);
            // The store knows a connection by its place in the order of preference.
            if let Some(place) = self.order.iter().position(|&other| other == index) {
                self.store.forget_courses(place);
            }
        } else {
            self.sends_course.remove(&index);
        }
    }

    /// The reference of the bearings of the course that is sent (SPEC-0170).
    pub fn set_course_bearings(&mut self, bearings: CourseBearings) {
        self.output.set_bearings(bearings);
    }

    /// Chooses where the active course is sent, and as what; `None` sends nothing (SPEC-0145).
    /// Refused for a connection that is not there, that is a gateway other than Actisense binary, or
    /// that cannot carry one of the chosen (SPEC-0152).
    pub fn set_course_output(
        &mut self,
        to: Option<(ConnectionId, Vec<CourseSentence>)>,
    ) -> Result<(), NotAnOutput> {
        let mut messages = false;
        if let Some((connection, chosen)) = &to {
            let slot = self.slots.get(usize::from(*connection));
            let slot = slot.and_then(Option::as_ref);
            let slot = slot
                .filter(|slot| !slot.source.engine_bus)
                .ok_or(NotAnOutput)?;
            messages = match slot.source.format {
                _ if slot.source.can => true,
                None => false,
                Some(GatewayFormat::ActisenseBinary | GatewayFormat::YachtDevicesRaw) => true,
                Some(_) => return Err(NotAnOutput),
            };
            if !chosen.iter().all(|sentence| sentence.carried_by(messages)) {
                return Err(NotAnOutput);
            }
        }
        let connection = to.as_ref().map(|(connection, _)| *connection);
        self.forget_output();
        if let Some(connection) = connection {
            for index in self.hearers(usize::from(connection)) {
                if let Ok(id) = ConnectionId::try_from(index) {
                    self.set_sends_course(id, true);
                    self.hears_output.push(index);
                }
            }
        }
        match to {
            Some(to) if messages => self.output.choose_gateway(to),
            to => self.output.choose(to),
        }
        Ok(())
    }

    /// Chooses the connections that measured values are passed to (SPEC-0160). Refused for a
    /// connection that is not there, or that is a gateway other than Actisense binary. `orphaned`
    /// says that a wanted connection is not open.
    pub fn set_relay(
        &mut self,
        to: &[(ConnectionId, Vec<RelayKind>)],
        orphaned: bool,
    ) -> Result<(), NotAnOutput> {
        let mut targets = Vec::new();
        for (connection, kinds) in to {
            let slot = self.slots.get(usize::from(*connection));
            let slot = slot.and_then(Option::as_ref);
            let slot = slot
                .filter(|slot| !slot.source.engine_bus)
                .ok_or(NotAnOutput)?;
            let protocol = match slot.source.format {
                _ if slot.source.can => Protocol::Nmea2000,
                None => Protocol::Nmea0183,
                Some(GatewayFormat::ActisenseBinary | GatewayFormat::YachtDevicesRaw) => {
                    Protocol::Nmea2000
                }
                Some(_) => return Err(NotAnOutput),
            };
            if protocol == Protocol::Nmea0183 && kinds.contains(&RelayKind::Engine) {
                return Err(NotAnOutput);
            }
            targets.push(Target {
                connection: *connection,
                kinds: kinds.clone(),
                protocol,
                hearers: self.hearers(usize::from(*connection)),
            });
        }
        self.relay.choose(targets, orphaned);
        Ok(())
    }

    /// Chooses the connections that alerts are written to (SPEC-0189). Refused for a connection that
    /// is not there, or that cannot take one of the formats. `orphaned` says that a wanted connection
    /// is not open.
    pub fn set_alert_output(
        &mut self,
        to: &[(ConnectionId, Vec<AlertFormat>)],
        orphaned: bool,
    ) -> Result<(), NotAnOutput> {
        let mut targets = Vec::new();
        for (connection, formats) in to {
            let slot = self.slots.get(usize::from(*connection));
            let slot = slot.and_then(Option::as_ref).ok_or(NotAnOutput)?;
            let protocol = match slot.source.format {
                None => Protocol::Nmea0183,
                Some(GatewayFormat::ActisenseBinary) => Protocol::Nmea2000,
                Some(_) => return Err(NotAnOutput),
            };
            if formats.iter().any(|format| format.protocol() != protocol) {
                return Err(NotAnOutput);
            }
            targets.push(alert_output::Target {
                connection: *connection,
                formats: formats.clone(),
            });
        }
        self.alert_output.choose(targets, orphaned);
        Ok(())
    }

    /// The connections that alerts are written to.
    pub fn alerted(&self) -> std::collections::BTreeSet<ConnectionId> {
        self.alert_output.connections().collect()
    }

    /// Says that a report of an alert could not be handed to its connection or written.
    pub fn alert_output_unsent(&mut self, now: Monotonic) {
        self.alert_output.unsent(now);
    }

    /// The connections that are passed values.
    pub fn relayed_to(&self) -> std::collections::BTreeSet<ConnectionId> {
        self.relay.connections()
    }

    /// Says that a relayed value could not be handed to its connection or written.
    pub fn relay_unsent(&mut self, connection: ConnectionId, now: Monotonic) {
        self.relay.unsent(connection, now);
    }

    /// The connections on which what is sent on `to` may come back: itself, the other places of its
    /// server, and the UDP connections that listen on the port it sends to (SPEC-0157).
    fn hearers(&self, to: usize) -> Vec<usize> {
        let source = |index: usize| self.slots.get(index)?.as_ref().map(|slot| &slot.source);
        let Some(out) = source(to) else {
            return Vec::new();
        };
        let port = out.udp.and_then(|(_, sends_to)| sends_to);
        (0..self.slots.len())
            .filter(|&index| {
                source(index).is_some_and(|other| {
                    index == to
                        || out.server.is_some() && other.server == out.server
                        || port.is_some() && other.udp.map(|(listens, _)| listens) == port
                })
            })
            .collect()
    }

    /// Takes courses again where the output was heard.
    fn forget_output(&mut self) {
        for index in std::mem::take(&mut self.hears_output) {
            self.sends_course.remove(&index);
        }
    }

    /// The connection the course is sent to.
    pub fn course_output(&self) -> Option<ConnectionId> {
        self.output.connection()
    }

    /// The connection that is to be written to could not be opened.
    pub fn lose_course_output(&mut self) {
        self.forget_output();
        self.output.lose();
    }

    /// Says whether a log is being read.
    pub fn set_replaying(&mut self, replaying: bool) {
        self.replaying = replaying;
    }

    /// What is to be written since the last call. A message for a gateway that takes frames
    /// becomes the frames from the engine's address, or nothing while it holds none.
    pub fn take_output(&mut self) -> Vec<Ready> {
        let mut said = self.output.take();
        said.extend(self.relay.take());
        said.extend(self.alert_output.take());
        let mut ready = self.joins.take();
        for Ready {
            connection,
            outgoing,
        } in said
        {
            let outgoing = match outgoing {
                Outgoing::Message(message) if self.takes_frames(usize::from(connection)) => {
                    let index = usize::from(connection);
                    let slot = self.slots.get(index).and_then(Option::as_ref);
                    let can = slot.is_some_and(|slot| slot.source.can);
                    let frames = self.joins.carry(self.ticked, connection, message, can);
                    frames.map(Outgoing::from)
                }
                other => Some(other),
            };
            ready.extend(outgoing.map(|outgoing| Ready {
                connection,
                outgoing,
            }));
        }
        ready
    }

    /// Whether the connection is a gateway that takes CAN frames, on whose bus the engine is a
    /// device.
    fn takes_frames(&self, index: usize) -> bool {
        let slot = self.slots.get(index).and_then(Option::as_ref);
        slot.is_some_and(|slot| {
            slot.source.can || slot.source.format == Some(GatewayFormat::YachtDevicesRaw)
        })
    }

    /// Says who the engine is on a bus.
    pub fn set_identity(&mut self, identity: BusIdentity) {
        self.joins.set_identity(identity);
    }

    /// Who the engine is with the address it holds, to be kept.
    pub fn held_identity(&self) -> Option<BusIdentity> {
        self.joins.held()
    }

    /// Joins the buses of the connections that something is switched on for, and no others.
    fn step_joins(&mut self, now: Monotonic) {
        let wanted = self
            .output
            .connection()
            .into_iter()
            .chain(self.relay.connections())
            .filter(|&id| self.takes_frames(usize::from(id)))
            .collect();
        self.joins.choose(&wanted);
        let statuses = &self.statuses;
        let connected = |id: ConnectionId| {
            let status = statuses.get(usize::from(id));
            status.is_some_and(|status| status.state == Some(State::Connected))
        };
        self.joins
            .step(self.replaying, connected, &mut self.alerts, now);
    }

    /// Says that a sentence could not be handed to its connection or written.
    pub fn output_unsent(&mut self, now: Monotonic) {
        self.output.unsent(now);
    }

    /// Says how late the data of a connection is known to be (SPEC-0074).
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "read by the tests; a connection says its own delay"
        )
    )]
    pub fn set_late(&mut self, connection: ConnectionId, by: Duration) {
        if let Some(Some(slot)) = self.slots.get_mut(usize::from(connection)) {
            slot.source.late = by;
        }
    }

    /// Takes one event of a connection. Times in events become the store's times.
    pub fn handle(&mut self, event: &Event) {
        match event {
            Event::Line {
                connection,
                at,
                sender,
                bytes,
            } => self.line(usize::from(*connection), monotonic(*at), *sender, bytes),
            Event::State {
                connection, state, ..
            } => {
                let index = usize::from(*connection);
                if self.slots.get(index).is_none_or(Option::is_none) {
                    return;
                }
                if let Some(status) = self.statuses.get_mut(index) {
                    status.state = Some(*state);
                    match *state {
                        State::Disconnected(reason) => {
                            self.joins.lost(*connection);
                            status.down = Some(reason);
                            if let Some(Some(slot)) = self.slots.get(index) {
                                let origin = Origin::new(&slot.source.name);
                                self.dropped.extend(source_prefixes(&origin));
                            }
                        }
                        State::Connected => status.down = None,
                        _ => {}
                    }
                }
            }
        }
    }

    fn line(&mut self, index: usize, at: Monotonic, sender: Option<IpAddr>, bytes: &[u8]) {
        let measured = self.measured_lateness(at, bytes);
        let (Some(Some(slot)), Some(status)) =
            (self.slots.get_mut(index), self.statuses.get_mut(index))
        else {
            return;
        };
        status.lines += 1;
        // A recording says who sent each line of a connection that had several (SPEC-0095).
        let sender = sender.or_else(|| slot.source.log.then(|| recorded_sender(bytes))?);
        let read = Duration::from_nanos(at.as_nanos());
        // What the line says is as old as the connection is late. `None`: from before the engine
        // started, which the store has no time for.
        let late = measured
            .filter(|_| slot.source.late_from_tags && !slot.source.log)
            .unwrap_or(slot.source.late);
        let stamp = read.checked_sub(late).map(monotonic);
        let source = &slot.source;
        let Some(mut turn) = slot
            .senders
            .turn(read, sender, |origin| reader_of(source, origin))
        else {
            status.crowded += 1;
            return;
        };
        if let Some(Reader::Sentences(gone)) = &mut turn.retired {
            // A call that was waiting for its expansion will not get it now.
            for news in gone.expire(Duration::MAX) {
                self.dsc_calls.take(news, &mut self.alerts, at);
            }
            slot.incomplete_of_gone = slot.incomplete_of_gone.saturating_add(gone.incomplete());
        }
        if !turn.withdraw.is_empty() {
            self.store.withdraw(&turn.withdraw);
            self.withdrawn.extend(turn.withdraw);
        }
        let connection = SourceId::new(&slot.source.name);
        let own = self.joins.own();
        match turn.reader {
            Reader::Sentences(sentences) => sentences.set_own(&own),
            Reader::Gateway(gateway) => gateway.set_own(&own),
        }
        if let Ok(id) = ConnectionId::try_from(index) {
            if slot.source.can {
                if self.joins.frame(id, bytes, at) {
                    status.used += 1;
                    return;
                }
            } else if slot.source.format == Some(GatewayFormat::YachtDevicesRaw) {
                self.joins.line(id, bytes, at);
            }
        }
        match turn.reader.receive(read, bytes) {
            Ok(Received::Waiting) => status.used += 1,
            Ok(Received::Incomplete) => {}
            Ok(Received::Withdraw(prefixes)) => {
                self.store.withdraw(&prefixes);
                self.engine_warnings
                    .withdraw(&prefixes, &mut self.alerts, at);
                if let Some(at) = stamp {
                    self.device_alerts.renamed(&prefixes, &mut self.alerts, at);
                }
                self.withdrawn.extend(prefixes);
            }
            Ok(received) => {
                status.used += 1;
                let (records, mut values): (Vec<Statement>, Vec<Statement>) = received
                    .into_statements(&connection)
                    .into_iter()
                    .partition(|statement| matches!(statement.content, Content::Record(_)));
                let Some(at) = stamp else { return };
                if !values.is_empty() {
                    self.relay
                        .hear(index, at, slot.source.engine_bus, &mut values);
                    self.hear_date(index, at, &values);
                    self.store
                        .apply_group(at, engine_api::StatementOrigin::Input, values);
                }
                for statement in records {
                    if let Content::Record(record) = statement.content
                        && self
                            .relay
                            .hear_record(index, at, &statement.source, &record)
                    {
                        self.apply_record(index, at, &statement.source, *record);
                    }
                }
            }
            Err(Rejection::NotText) => status.not_text += 1,
            Err(Rejection::Invalid) => status.invalid += 1,
            Err(Rejection::Unsupported) => status.unsupported += 1,
            Err(Rejection::NoValues) => status.no_values += 1,
        }
    }

    /// Gives a record to whoever keeps its kind (SPEC-0162).
    fn apply_record(&mut self, index: usize, at: Monotonic, source: &SourceId, record: Record) {
        match record {
            Record::Station { mmsi, report } => {
                if let Some(text) = self.store.apply_target(at, mmsi, source, *report) {
                    raise_safety_text(&mut self.alerts, mmsi, &text, at);
                }
            }
            Record::OwnMmsi(mmsi) => {
                self.store.apply_own_mmsi(at, source, mmsi);
                self.own_mmsi.said(source, mmsi, at);
            }
            Record::Course { sender, report } => {
                // It may be the engine's own course that comes back (SPEC-0069, Decision 4).
                if !self.sends_course.contains(&index) {
                    self.store.apply_course(at, &sender, *report);
                }
            }
            Record::Call(news) => self.dsc_calls.take(*news, &mut self.alerts, at),
            Record::Sky(report) => self.receivers.sky(source, report, at),
            Record::Route(report) => self.routes_heard.take(source, report, at),
            Record::Radar(report) => self.radar.take(source, *report, at),
            Record::ReceiverText(text) => {
                self.receivers.text(source, &text, &mut self.alerts, at);
            }
            Record::ManOverboard(report) => self.beacons.notified(report, &mut self.alerts, at),
            Record::Datum(report) => self.datums.take(report, &mut self.alerts, at),
            Record::EngineStatus { device, report } => {
                self.engine_warnings
                    .report(&device, report, &mut self.alerts, at);
            }
            Record::EngineFaults { device, report } => {
                let engine_bus = self
                    .slots
                    .get(index)
                    .and_then(Option::as_ref)
                    .is_some_and(|slot| slot.source.engine_bus);
                self.relay.hear_faults(at, engine_bus, &device, &report);
                self.engine_warnings
                    .faults(&device, &report, &mut self.alerts, at);
            }
            Record::DeviceAlert(report) => {
                // What was written here and is heard again is no alert of a device (SPEC-0189).
                if self.alert_output.is_echo(&report) {
                    return;
                }
                let Some(refused) = self.device_alerts.report(*report, &mut self.alerts, at) else {
                    return;
                };
                let problem = match refused {
                    Refused::Device(device) => {
                        format!("{device}: more alerts than are kept; the rest are left out")
                    }
                    Refused::List(device) => {
                        format!("{device}: the list of alerts is full; an alert is left out")
                    }
                };
                // Said once while it waits, however often the device repeats.
                if !self.device_problems.contains(&problem) {
                    self.device_problems.push(problem);
                }
            }
        }
    }

    /// Ticks the store, gives its events to the alerts and does what is due for them.
    pub fn tick(&mut self, now: Monotonic) {
        for (slot, status) in self.slots.iter_mut().zip(&mut self.statuses) {
            if let Some(slot) = slot {
                let mut incomplete = slot.incomplete_of_gone;
                for reader in slot.senders.readers_mut() {
                    if let Reader::Sentences(sentences) = reader {
                        for news in sentences.expire(Duration::from_nanos(now.as_nanos())) {
                            self.dsc_calls.take(news, &mut self.alerts, now);
                        }
                        incomplete = incomplete.saturating_add(sentences.incomplete());
                    }
                }
                status.incomplete = incomplete;
            }
        }
        let date = self.variation_date(now);
        self.variation
            .update(&mut self.store, &mut self.alerts, now, date);
        self.true_wind.update(&mut self.store, now);
        self.store.tick(now);
        let changes = self.store.drain_events();
        self.alerts.observe(&changes, &self.withdrawn, now);
        self.device_alerts
            .lost(&self.withdrawn, &mut self.alerts, now);
        let dropped = std::mem::take(&mut self.dropped);
        self.device_alerts.lost(&dropped, &mut self.alerts, now);
        self.device_alerts.tick(&mut self.alerts, now);
        self.receivers.lost(&self.withdrawn, &mut self.alerts, now);
        self.receivers.lost(&dropped, &mut self.alerts, now);
        self.receivers.tick(now);
        self.publish_devices();
        self.routes_heard.withdraw(&self.withdrawn);
        self.routes_heard.withdraw(&dropped);
        self.routes_heard.publish(now);
        self.radar.lost(&self.withdrawn);
        self.radar.lost(&dropped);
        self.radar.tick(now);
        self.engine_warnings.tick(&mut self.alerts, now);
        let position = self.fresh_position(now);
        self.anchor.step(position, &mut self.alerts, now);
        self.step_course(position, now);
        self.send_course(now);
        let data = self.store.cell().load();
        let store = &self.store;
        self.relay.step(
            &data,
            |mmsi| store.is_own_mmsi(mmsi),
            self.replaying,
            &mut self.alerts,
            now,
        );
        self.own_mmsi.withdraw(&self.withdrawn);
        self.own_mmsi.step(&mut self.alerts, now);
        self.datums.withdraw(&self.withdrawn, &mut self.alerts, now);
        self.datums.tick(&mut self.alerts, now);
        self.watch_limits(now);
        self.watch_beacons(now);
        self.dsc_calls.tick(&mut self.alerts, now);
        self.assess(position, now);
        self.alerts.tick(now);
        self.ticked = now;
        self.step_joins(now);
        // Last, so that everything raised at this tick is written at it.
        self.alert_output
            .step(self.replaying, &mut self.alerts, now);
        self.withdrawn.clear();
        self.source_changes = self.source_changes.saturating_add(
            // A recovery is told among them, but changes no selection.
            changes
                .iter()
                .filter(|change| change.reason != ChangeReason::Recovered)
                .fold(0_u64, |count, _| count.saturating_add(1)),
        );
    }

    /// The devices found with too many alerts since the last call.
    pub fn take_device_problems(&mut self) -> Vec<String> {
        std::mem::take(&mut self.device_problems)
    }

    /// Watches the crew's limits (SPEC-0110).
    fn watch_limits(&mut self, now: Monotonic) {
        let data = self.store.cell().load();
        let sample = |path: &str| {
            let fresh = Key::own(path).ok().and_then(|key| {
                data.sources(&key, now)
                    .into_iter()
                    .find(|source| source.selected && source.health == SourceHealth::Good)?
                    .reading
                    .filter(|r| r.freshness == Freshness::Fresh && r.quality == Quality::Good)
            });
            match fresh.map(|reading| reading.value) {
                Some(Value::Number(number)) if number.is_finite() => Sample::Fresh(number),
                Some(Value::Number(_)) | None => Sample::Nothing,
                Some(_) => Sample::NotANumber,
            }
        };
        for name in self.limits.step(sample, &mut self.alerts, now) {
            self.limit_problems
                .push(format!("limits/{name}.toml: path: holds no number"));
        }
    }

    /// The limits there are now.
    pub fn set_limits(&mut self, limits: &[Limit], now: Monotonic) {
        self.limits.set(limits, &mut self.alerts, now);
    }

    /// The limits that cannot be read, and whether their folder can.
    pub fn limits_unreadable(&mut self, names: &[String], folder: bool, now: Monotonic) {
        self.limits.unreadable(names, folder, &mut self.alerts, now);
    }

    /// What was found wrong with limits since the last call.
    pub fn take_limit_problems(&mut self) -> Vec<String> {
        std::mem::take(&mut self.limit_problems)
    }

    /// Assesses the targets for collision and the like (SPEC-0108).
    fn assess(&mut self, position: Option<Position>, now: Monotonic) {
        let number = |path| match self.fresh(path, now)? {
            Value::Number(number) => Some(number),
            _ => None,
        };
        let own = position.map(|position| Own {
            position,
            speed: number("navigation.speedOverGround"),
            course: number("navigation.courseOverGroundTrue").map(Angle::from_radians),
        });
        let data = self.store.cell().load();
        self.collision
            .step(own, data.targets(), &mut self.alerts, now);
    }

    /// The times of the alerts in force.
    pub fn set_alert_times(&mut self, times: Times) {
        self.alerts.set_times(times);
    }

    /// The limits of the collision alarms in force.
    pub fn set_alarm_limits(&mut self, limits: Limits) {
        self.collision.set_limits(limits);
    }

    /// The position that can be relied on at `now`: of the selected source, valid, fresh and not
    /// doubted.
    pub fn fresh_position(&self, now: Monotonic) -> Option<Position> {
        match self.fresh("navigation.position", now)? {
            Value::Position(position) => Some(position),
            _ => None,
        }
    }

    /// The number at this path at `now`.
    pub fn fresh_number(&self, path: &str, now: Monotonic) -> Option<f64> {
        match self.fresh(path, now)? {
            Value::Number(number) => Some(number),
            _ => None,
        }
    }

    /// The true heading at `now`, also from a magnetic one and its variation.
    pub fn fresh_heading(&self, now: Monotonic) -> Option<Angle> {
        let number = |path| match self.fresh(path, now)? {
            Value::Number(number) => Some(number),
            _ => None,
        };
        number("navigation.headingTrue")
            .or_else(|| {
                Some(
                    number("navigation.headingMagnetic")? + number("navigation.magneticVariation")?,
                )
            })
            .map(Angle::from_radians)
    }

    fn fresh(&self, path: &str, now: Monotonic) -> Option<Value> {
        self.fresh_reading(path, now).map(|reading| reading.value)
    }

    fn fresh_reading(&self, path: &str, now: Monotonic) -> Option<Reading> {
        let key = Key::own(path).ok()?;
        self.store
            .cell()
            .load()
            .sources(&key, now)
            .into_iter()
            .find(|source| source.selected && source.health == SourceHealth::Good)?
            .reading
            .filter(|reading| {
                reading.freshness == Freshness::Fresh && reading.quality == Quality::Good
            })
    }

    /// Gives what the store holds of the distress beacons to their alerts (SPEC-0114).
    fn watch_beacons(&mut self, now: Monotonic) {
        let snapshot = self.store.cell().load();
        for target in snapshot.targets() {
            let Station::Distress(beacon) = target.kind() else {
                continue;
            };
            if target.is_own() {
                continue;
            }
            let sighting = Sighting {
                mmsi: target.mmsi(),
                beacon,
                state: target.beacon().map(|state| state.value),
                // Not the place of an earlier day, which the store keeps.
                position: target
                    .motion
                    .as_ref()
                    .filter(|motion| now.since(motion.received) < SILENT_AFTER)
                    .and_then(|motion| motion.value.position),
                heard: target.last_heard(),
            };
            self.beacons.sighted(sighting, &mut self.alerts, now);
        }
        self.beacons.tick(&mut self.alerts, now);
    }

    /// The man overboard button, at the position that can be relied on, if there is one.
    pub fn raise_mob(&mut self, actor: &str, at: Monotonic) -> Result<(), NotRaised> {
        let position = self.fresh_position(at);
        self.beacons.press(position, actor, &mut self.alerts, at)
    }

    /// Ends an alert that only a person can close.
    pub fn end_alert(&mut self, id: AlertId, actor: &str, at: Monotonic) -> Result<(), NotEnded> {
        self.dsc_calls
            .end(id, actor, &mut self.alerts, at)
            .unwrap_or_else(|| self.beacons.end(id, actor, &mut self.alerts, at))
    }

    /// The anchor watch, for the document and the client that set it.
    pub fn watch(&mut self, watch: Option<Watch>, now: Monotonic) {
        self.anchor.set(watch, &mut self.alerts, now);
    }

    /// Says whether the document of the watch can be read.
    pub fn watch_unreadable(&mut self, unreadable: bool) {
        self.anchor.unreadable(unreadable);
    }

    /// How far the boat is from the anchor, with a watch and a position.
    pub fn anchor_distance(&self) -> Option<f64> {
        self.anchor.distance()
    }

    /// Says what is due of the course to the connection that was chosen.
    fn send_course(&mut self, now: Monotonic) {
        let age_of = |path| self.fresh_reading(path, now).map(|reading| reading.age);
        let age = age_of("navigation.position");
        // The store keeps a speed longer than an autopilot may be told it.
        let limit = OutputPolicy::default().max_age;
        let recent = |path| age_of(path).is_some_and(|age| age <= limit);
        let mut course = self.course.clone();
        if let Some(values) = course.as_mut().and_then(|course| course.values.as_mut())
            && !(recent("navigation.speedOverGround") && recent("navigation.courseOverGroundTrue"))
        {
            values.closing_speed = None;
            values.time_to_go = None;
        }
        // A date and time is as it was when it arrived.
        let utc = self.fresh_reading("navigation.datetime", now);
        let utc = utc.and_then(|reading| match reading.value {
            Value::Time(millis) => {
                let age = i64::try_from(reading.age.as_millis()).ok()?;
                millis.checked_add(age)
            }
            _ => None,
        });
        self.output.set_clock(utc);
        self.output
            .step(course.as_ref(), age, self.replaying, &mut self.alerts, now);
    }

    fn step_course(&mut self, position: Option<Position>, now: Monotonic) {
        let number = |path| match self.fresh(path, now) {
            Some(Value::Number(number)) => Some(number),
            _ => None,
        };
        let fix = position.map(|position| Fix {
            position,
            speed: number("navigation.speedOverGround"),
            course: number("navigation.courseOverGroundTrue").map(Angle::from_radians),
            variation: number("navigation.magneticVariation"),
        });
        if self.replaying {
            self.navigator.unconfirm();
        }
        let date = self.date(now);
        self.navigator.dated(&date, now);
        self.course = self
            .navigator
            .tick(fix, self.arrival_radius, &mut self.alerts, now);
    }

    /// Does something to the active course, with the position now; the course that is shown follows
    /// at once.
    pub fn navigate<T>(
        &mut self,
        now: Monotonic,
        what: impl FnOnce(&mut Navigator, Option<Position>, &mut Alerts, Monotonic) -> T,
    ) -> T {
        let position = self.fresh_position(now);
        let done = what(&mut self.navigator, position, &mut self.alerts, now);
        self.step_course(position, now);
        done
    }

    /// The active course as it is saved, and as it is shown.
    pub fn course(&self) -> (Option<SavedCourse>, Option<engine_api::ActiveCourse>) {
        (self.navigator.saved(), self.course.clone())
    }

    /// The arrival radius where a leg says none.
    pub fn set_arrival_radius(&mut self, metres: f64) {
        self.arrival_radius = metres;
    }

    /// Puts back the alerts that were saved and tells the producers of theirs (SPEC-0214).
    pub fn restore_alerts(&mut self, saved: Vec<Alert>, last_id: u64, now: Monotonic) {
        self.alerts.restore(saved, last_id, now);
        let restored = self.alerts.cell().load();
        self.engine_warnings.take_up(&restored, now);
        self.device_alerts.take_up(&restored, now);
        self.datums.take_up(&restored, now);
        self.beacons.take_up(&restored, now);
        self.dsc_calls.take_up(&restored, now);
        self.collision.take_up(&restored, now);
        self.to_announce = Some(restored);
    }

    /// Ends the restored alerts of the connections that are not among `configured`: nothing will
    /// ever speak for them (SPEC-0214).
    pub fn settle_restored(&mut self, configured: &BTreeSet<String>, now: Monotonic) {
        let gone: Vec<Identity> = self
            .alerts
            .cell()
            .load()
            .iter()
            .map(|alert| &alert.identity)
            .filter(|identity| self.alerts.restored(identity))
            .filter(|identity| {
                connection_of(identity).is_some_and(|name| !configured.contains(name))
            })
            .cloned()
            .collect();
        for identity in &gone {
            self.alerts.end(identity, now);
        }
    }

    /// Whether an alert was restored and its producer has not spoken of it since.
    pub fn alert_restored(&self, identity: &Identity) -> bool {
        self.alerts.restored(identity)
    }

    /// The restored alerts, once, for whoever announces them.
    pub fn take_restored(&mut self) -> Option<Arc<Vec<Alert>>> {
        self.to_announce.take()
    }

    /// The last id that was given to an alert.
    pub fn last_alert_id(&self) -> u64 {
        self.alerts.last_id()
    }

    /// Where readers load how many alerts found no room (SPEC-0099).
    pub fn alerts_refused(&self) -> RefusedCell {
        self.alerts.refused_cell()
    }

    /// Where readers load the alerts (SPEC-0099).
    pub fn alerts(&self) -> AlertsCell {
        self.alerts.cell()
    }

    /// Where readers load how close each target will come (SPEC-0108).
    pub fn approaches(&self) -> ApproachCell {
        self.collision.approaches()
    }

    /// Where readers load the radar targets (SPEC-0182).
    pub fn radar(&self) -> RadarCell {
        self.radar.cell()
    }

    /// The bus devices that have said what they are (SPEC-0081), over every connection.
    fn publish_devices(&mut self) {
        let devices = self
            .slots
            .iter_mut()
            .flatten()
            .flat_map(|slot| slot.senders.readers_mut())
            .filter_map(|reader| match reader {
                Reader::Gateway(gateway) => Some(gateway.devices()),
                Reader::Sentences(_) => None,
            })
            .flatten()
            .collect();
        self.devices.publish(devices);
    }

    /// Where readers load the routes that other devices send.
    pub fn received_routes(&self) -> ReceivedRoutesCell {
        self.routes_heard.cell()
    }

    /// Where readers load the bus devices.
    pub fn devices(&self) -> DevicesCell {
        self.devices.cell()
    }

    /// Where readers load what the GNSS receivers say (SPEC-0181).
    pub fn receivers(&self) -> ReceiversCell {
        self.receivers.cell()
    }

    /// Acknowledges an alert for a person or a client; nothing here does it by itself.
    pub fn acknowledge(
        &mut self,
        id: AlertId,
        actor: &str,
        at: Monotonic,
    ) -> Result<(), NotAcknowledged> {
        self.alerts.acknowledge(id, actor, at)
    }

    /// Quietens an alert for a person or a client (SPEC-0100).
    pub fn silence(&mut self, id: AlertId, actor: &str, at: Monotonic) -> Result<(), NotSilenced> {
        self.alerts.silence(id, actor, at)
    }

    /// A producer outside the pipeline says a condition is so.
    pub fn raise(&mut self, raise: Raise, at: Monotonic) {
        // What there is no room for is counted by the manager.
        let _ = self.alerts.raise(raise, at);
    }

    /// A producer outside the pipeline says a condition is over.
    pub fn end(&mut self, identity: &Identity, at: Monotonic) {
        self.alerts.end(identity, at);
    }

    /// The alert transitions since the last call, in order.
    pub fn drain_alert_transitions(&mut self) -> Vec<Transition> {
        self.alerts.drain_transitions()
    }

    /// The last hour of positions and values (SPEC-0161).
    pub fn history(&self) -> &History {
        self.store.history()
    }

    /// Where readers load snapshots.
    pub fn cell(&self) -> SnapshotCell {
        self.store.cell()
    }

    /// The status of each connection, by its id; an id with no connection has the default.
    pub fn statuses(&self) -> &[Status] {
        &self.statuses
    }

    /// Reports the store has ignored because their time went backwards or was too far ahead.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "read by the tests; no client operation yet")
    )]
    pub fn ignored_reports(&self) -> u64 {
        self.store.ignored()
    }

    /// AIS targets that made room for others.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "read by the tests; no client operation yet")
    )]
    pub fn replaced_targets(&self) -> u64 {
        self.store.replaced_targets()
    }

    /// Source changes the store has reported so far.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "read by the tests; no client operation yet")
    )]
    pub fn source_changes(&self) -> u64 {
        self.source_changes
    }
}

/// The computer's time since 1970. Nothing else in the engine reads it: what needs a date takes the
/// engine's (SPEC-0153).
#[allow(clippy::disallowed_methods)] // The one place.
fn wall_clock() -> Duration {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
}

/// What the computer's clock shows, in milliseconds since 1970.
pub(crate) fn computer_clock() -> i64 {
    i64::try_from(wall_clock().as_millis()).unwrap_or(i64::MAX)
}

/// A time since the origin as a time of the store.
pub(crate) fn monotonic(since_origin: Duration) -> Monotonic {
    Monotonic::from_nanos(u64::try_from(since_origin.as_nanos()).unwrap_or(u64::MAX))
}

/// The time to record: the engine's date, or with none `computer`, so that recording goes on with the
/// computer's clock.
fn dated(computer: Duration, date: &EngineDate) -> Duration {
    date.millis
        .and_then(|millis| u64::try_from(millis).ok())
        .map_or(computer, Duration::from_millis)
}

/// The date in milliseconds, if the satellites said it or agree with it.
fn satellite_date(date: &EngineDate) -> Option<i64> {
    matches!(
        date.source,
        DateSource::Satellites | DateSource::ComputerChecked
    )
    .then_some(date.millis)
    .flatten()
}

/// What satellite time is ahead of the time since the engine started, in milliseconds, while it is
/// the date; [`NO_OFFSET`] otherwise.
fn satellite_offset(date: &EngineDate, now: Monotonic) -> i64 {
    let since = i64::try_from(now.as_nanos() / 1_000_000).unwrap_or(i64::MAX);
    date.millis
        .filter(|_| date.source == DateSource::Satellites)
        .map_or(NO_OFFSET, |millis| millis.saturating_sub(since))
}

/// The clock that stamps the lines that `transport` makes. `satellite` is what satellite time is ahead
/// of the time since `origin`, in milliseconds, while that is the date; it then goes by the monotonic
/// clock, whatever the computer's clock does.
fn line_clock(origin: impl Into<Time>, satellite: &Arc<AtomicI64>) -> transport::socketcan::Clock {
    let origin = origin.into();
    let satellite = Arc::clone(satellite);
    Arc::new(move || match satellite.load(Ordering::Relaxed) {
        NO_OFFSET => wall_clock(),
        ahead => {
            let since = i64::try_from(origin.elapsed().as_millis()).unwrap_or(i64::MAX);
            Duration::from_millis(u64::try_from(ahead.saturating_add(since)).unwrap_or_default())
        }
    })
}

/// The settings of the store for these connections, in this order of preference.
fn config_of(slots: &[Option<Slot>], order: &[usize], model_first: bool) -> navcore::store::Config {
    let sources: Vec<&Source> = order
        .iter()
        .filter_map(|&index| Some(&slots.get(index)?.as_ref()?.source))
        .collect();
    let origins: Vec<Origin> = sources
        .iter()
        .map(|s| Origin::new(&s.name).with_tier(s.tier))
        .collect();
    let assigned: Vec<Assignment> = sources
        .iter()
        .flat_map(|s| s.transducers.iter().cloned())
        .collect();
    store_config_ranked(&origins, &assigned, model_first)
}

/// A connection that is open.
#[derive(Debug)]
struct Running {
    connection: Connection,
    /// One id, or one for each place of a server.
    ids: Vec<ConnectionId>,
    // Dropped in this order: the threads stop, then the server closes.
    handles: Vec<Handle>,
    server: Option<TcpServer>,
    /// When it was opened.
    since: Monotonic,
}

/// Whether a change from one to the other needs the connection to be opened anew.
fn same_link(a: &Connection, b: &Connection) -> bool {
    (
        &a.kind,
        a.format,
        &a.interface,
        a.late,
        &a.transducers,
        a.send_to,
        a.engine_bus,
    ) == (
        &b.kind,
        b.format,
        &b.interface,
        b.late,
        &b.transducers,
        b.send_to,
        b.engine_bus,
    )
}

/// Running connections and the pipeline they feed.
#[derive(Debug)]
pub struct Inputs {
    pipeline: Pipeline,
    running: Vec<Running>,
    /// Connections that were told to stop and may still send.
    retiring: Vec<(Vec<ConnectionId>, Vec<Handle>)>,
    /// Whether a connection that should be open could not be opened.
    unopened: bool,
    /// The paths that the user gave to transducers.
    #[cfg(test)]
    paths: Vec<String>,
    sender: SyncSender<Event>,
    events: Receiver<Event>,
    origin: Time,
    /// What the engine's clock showed at `origin`: it goes on from where it was before a restart,
    /// so that restored times keep their meaning (SPEC-0214).
    base: Duration,
    /// For `line_clock`.
    satellite: Arc<AtomicI64>,
    finished: bool,
    recorder: Option<Recorder>,
    /// The connection of the application's positions, once it has given one.
    app: Option<ConnectionId>,
    actions: Option<Service>,
    /// What happened to the alerts that nobody has taken yet.
    transitions: Vec<Transition>,
    /// How many sentences the output's connection had lost at the last look.
    output_lost: u64,
    /// The same for the connections that are passed values.
    relay_lost: BTreeMap<ConnectionId, u64>,
    alert_lost: u64,
    /// Where who the engine is on the buses is kept, and what was last written there.
    identity: Option<(PathBuf, Option<BusIdentity>)>,
    /// Whether a log is among the connections, for who reads the store from another thread.
    reading_log: Arc<AtomicBool>,
}

impl Inputs {
    /// Inputs with these connections. What cannot be opened is left for the next [`Inputs::apply`],
    /// which says why.
    pub fn start(connections: &[Connection]) -> Self {
        let (sender, events) = mpsc::sync_channel(QUEUE);
        let mut inputs = Self {
            reading_log: Arc::default(),
            pipeline: Pipeline::new(&[]),
            running: Vec::new(),
            retiring: Vec::new(),
            unopened: false,
            #[cfg(test)]
            paths: Vec::new(),
            sender,
            events,
            origin: Time::Since(Instant::now()),
            base: Duration::ZERO,
            satellite: Arc::new(AtomicI64::new(NO_OFFSET)),
            finished: false,
            recorder: None,
            app: None,
            actions: None,
            transitions: Vec::new(),
            output_lost: 0,
            relay_lost: BTreeMap::new(),
            alert_lost: 0,
            identity: None,
        };
        inputs.apply(connections);
        inputs
    }

    /// Makes these the connections: opens the new ones, closes the ones that are gone, opens anew the
    /// ones whose link changed, and takes the new order of preference. Others are not touched. Says
    /// which could not be opened, each as `id: why`; they are tried again at the next call.
    pub fn apply(&mut self, connections: &[Connection]) -> Vec<String> {
        let wanted: Vec<&Connection> = connections.iter().filter(|c| c.enabled).collect();
        for mut running in std::mem::take(&mut self.running) {
            let kept = wanted
                .iter()
                .find(|c| c.id == running.connection.id && same_link(c, &running.connection));
            match kept {
                Some(connection) => {
                    running.connection = (*connection).clone();
                    self.running.push(running);
                }
                None => self.close(running),
            }
        }
        let mut problems = Vec::new();
        for connection in &wanted {
            if self
                .running
                .iter()
                .any(|r| r.connection.id == connection.id)
            {
                continue;
            }
            // Said before the log is opened, so that nothing of it is in the store unsaid.
            if matches!(connection.kind, Kind::Log(_)) {
                self.reading_log.store(true, Ordering::SeqCst);
            }
            match self.open(connection) {
                Ok(running) => self.running.push(running),
                Err(why) => problems.push(format!("{}: {why}", connection.id)),
            }
        }
        self.unopened = !problems.is_empty();
        let open: Vec<Connection> = self.running.iter().map(|r| r.connection.clone()).collect();
        let order: Vec<(ConnectionId, u32)> = preference(&open)
            .into_iter()
            .filter_map(|c| self.running.iter().find(|r| r.connection.id == c.id))
            .flat_map(|r| {
                let tier = documents::tier(
                    r.connection.priority,
                    r.connection.late,
                    r.connection.late_from_tags,
                );
                r.ids.iter().map(move |&id| (id, tier))
            })
            .collect();
        self.pipeline.prefer(&order);
        self.apply_course_output(&wanted, &mut problems);
        self.apply_relay(&wanted, &mut problems);
        self.apply_alert_output(&wanted, &mut problems);
        self.finished &= self.ended();
        problems
    }

    fn close(&mut self, running: Running) {
        for handle in &running.handles {
            handle.signal_stop();
        }
        for &id in &running.ids {
            self.pipeline.remove(id);
        }
        // A UDP socket is waited for too: what takes its place binds the same port, and would
        // otherwise find it taken and leave the output without a connection for a second.
        if matches!(running.connection.kind, Kind::Udp(_)) {
            let deadline = Instant::now() + UDP_CLOSE;
            while !running.handles.iter().all(Handle::is_finished) && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(1));
            }
        }
        // Closed at once, so that the port is free for a server that takes its place.
        drop(running.server);
        self.retiring.push((running.ids, running.handles));
    }

    fn open(&mut self, connection: &Connection) -> Result<Running, String> {
        let server = match &connection.kind {
            Kind::Listen(port, allowlist) => {
                // IPv6 only when an entry needs it: a system without it can still have a server.
                let address = if allowlist.has_ipv6() {
                    IpAddr::V6(Ipv6Addr::UNSPECIFIED)
                } else {
                    IpAddr::V4(Ipv4Addr::UNSPECIFIED)
                };
                let server = TcpServer::bind(ServerConfig {
                    address: Some(address),
                    port: *port,
                    allowlist: allowlist.clone(),
                    limit: DEFAULT_LIMIT,
                })
                .map_err(|error| format!("{error:?}"))?;
                Some(server)
            }
            _ => None,
        };
        let busy: BTreeSet<usize> = self
            .retiring
            .iter()
            .flat_map(|(ids, _)| ids.iter().map(|&id| usize::from(id)))
            .collect();
        let mut running = Running {
            connection: connection.clone(),
            ids: Vec::new(),
            handles: Vec::new(),
            server,
            since: self.now(),
        };
        let mut places = running.server.as_ref().map(TcpServer::places);
        let mut places = places.take().into_iter().flatten();
        for name in connection.names() {
            let source = Source {
                name,
                format: connection.format,
                interface: connection.interface.clone(),
                late: connection.late,
                late_from_tags: connection.late_from_tags,
                tier: documents::tier(
                    connection.priority,
                    connection.late,
                    connection.late_from_tags,
                ),
                transducers: connection.transducers.clone(),
                log: matches!(connection.kind, Kind::Log(_)),
                can: matches!(connection.kind, Kind::SocketCan(_)),
                engine_bus: connection.engine_bus,
                server: matches!(connection.kind, Kind::Listen(..)).then(|| connection.id.clone()),
                udp: match &connection.kind {
                    Kind::Udp(address) => address
                        .rsplit_once(':')
                        .and_then(|(_, port)| port.parse().ok())
                        .map(|port| (port, connection.send_to.map(|to| to.port()))),
                    _ => None,
                },
            };
            let started = self
                .pipeline
                .add_avoiding(&source, &busy)
                .ok_or_else(|| "too many connections".to_owned())
                .and_then(|id| {
                    running.ids.push(id);
                    self.spawn(id, connection, places.next())
                });
            match started {
                Ok(handle) => running.handles.push(handle),
                Err(why) => {
                    self.close(running);
                    return Err(why);
                }
            }
        }
        #[cfg(test)]
        {
            let paths = connection.transducers.iter().map(|a| a.path().to_owned());
            self.paths.extend(paths);
            self.paths.sort_unstable();
            self.paths.dedup();
        }
        Ok(running)
    }

    /// Starts the thread of one connection, or of one place of a server.
    fn spawn(
        &self,
        id: ConnectionId,
        connection: &Connection,
        place: Option<ServerEndpoint>,
    ) -> Result<Handle, String> {
        let framed = |config| framed_for(connection.format, config);
        match &connection.kind {
            Kind::Tcp(address) => {
                self.thread(id, Tcp::new(address.as_str()), framed(Config::tcp()))
            }
            Kind::Udp(address) => {
                let mut endpoint = Udp::new(address.as_str());
                if let Some(to) = connection.send_to {
                    endpoint = endpoint.sending_to(to);
                }
                self.thread(id, endpoint, framed(Config::udp()))
            }
            Kind::Serial(path, baud) => {
                let config = serial_config(connection.format, *baud);
                self.thread(id, Serial::new(path.as_str()), config)
            }
            Kind::Log(path) => {
                let mut replay = LogFile::new(path, Speed::Ratio(1.0), LOG_GAP);
                if let Time::Run(clock) = &self.origin {
                    replay = replay.on(Arc::clone(clock));
                }
                if connection.format == Some(GatewayFormat::ActisenseBinary) {
                    let framing = Config::log().with_framing(Framing::ActisenseLog);
                    self.thread(id, replay.binary(), framing)
                } else {
                    self.thread(id, replay, framed(Config::log()))
                }
            }
            Kind::SocketCan(interface) => self.thread(
                id,
                SocketCan::new(
                    interface.as_str(),
                    line_clock(self.origin.clone(), &self.satellite),
                ),
                framed(Config::can()),
            ),
            Kind::Listen(..) => {
                let place = place.ok_or("the server has no place left")?;
                self.thread(id, place, framed(Config::server()))
            }
        }
    }

    fn thread<E: Endpoint>(
        &self,
        id: ConnectionId,
        endpoint: E,
        config: Config,
    ) -> Result<Handle, String> {
        spawn(
            id,
            endpoint,
            config,
            self.origin.clone(),
            self.sender.clone(),
        )
        .map_err(|error| error.to_string())
    }

    /// The times of the alerts in force (SPEC-0100).
    pub fn set_alert_times(&mut self, times: Times) {
        self.pipeline.set_alert_times(times);
    }

    /// The limits of the collision alarms in force (SPEC-0108).
    pub fn set_alarm_limits(&mut self, limits: Limits) {
        self.pipeline.set_alarm_limits(limits);
    }

    /// The magnetic model in force, and whether it is used before an instrument (SPEC-0148).
    pub fn set_variation(&mut self, models: Models, model_first: bool) {
        self.pipeline.set_variation(models, model_first);
    }

    /// Takes newer magnetic models into use (SPEC-0174).
    pub fn set_models(&mut self, models: Models) {
        self.pipeline.set_models(models);
    }

    /// The own MMSI as the skipper set it (SPEC-0076).
    pub fn set_own_mmsi(&mut self, mmsi: Option<u32>) {
        self.pipeline.set_own_mmsi(mmsi);
    }

    /// Records what is received with this recorder (SPEC-0095).
    pub fn record_with(&mut self, recorder: Recorder) {
        self.recorder = Some(recorder);
    }

    /// Takes a position of the application (SPEC-0345), as a connection after every other.
    pub fn app_position(&mut self, fix: &engine_api::AppFix) -> Result<(), engine_api::FixRefused> {
        // The engine's clock has no time before it started, and a fix must not look newer.
        let age = Duration::from_millis(fix.age_ms);
        let Some(read) = self.since_start().checked_sub(age) else {
            return Err(engine_api::FixRefused::Old);
        };
        let connection = match self.app {
            Some(connection) => connection,
            None => {
                let source = Source {
                    name: app::NAME.to_owned(),
                    tier: u32::MAX,
                    ..Source::default()
                };
                let Some(connection) = self.pipeline.add(&source) else {
                    return Ok(());
                };
                *self.app.insert(connection)
            }
        };
        let bytes = app::sentence(fix).into_bytes();
        self.pipeline
            .line(usize::from(connection), monotonic(read), None, &bytes);
        Ok(())
    }

    /// Acts on alert changes with this service (SPEC-0101).
    pub fn act_with(&mut self, actions: Service) {
        self.actions = Some(actions);
    }

    /// The actions, when there are any.
    pub fn actions(&mut self) -> Option<&mut Service> {
        self.actions.as_mut()
    }

    /// The recorder, when there is one.
    pub fn recorder(&mut self) -> Option<&mut Recorder> {
        self.recorder.as_mut()
    }

    /// Tells the pipeline what the computer's clock shows, and what stamps lines what the date is.
    fn look_at_clock(&mut self) {
        let now = self.now();
        self.pipeline.set_computer_clock(computer_clock(), now);
        let date = self.pipeline.date(now);
        self.satellite
            // Lines are stamped from `origin`, not on the engine's clock, which began before it.
            .store(
                satellite_offset(&date, monotonic(self.origin.elapsed())),
                Ordering::Relaxed,
            );
    }

    /// Takes one event, for the store and for the recorder. Its time is put on the engine's clock.
    fn take(&mut self, mut event: Event) {
        if let Event::Line { at, .. } = &mut event {
            *at = at.saturating_add(self.base);
        }
        let event = &event;
        let since_start = self.since_start();
        if let (
            Some(recorder),
            Event::Line {
                connection,
                at,
                sender,
                bytes,
            },
        ) = (&mut self.recorder, event)
        {
            let found = self.running.iter().find_map(|running| {
                let place = running.ids.iter().position(|id| id == connection)?;
                Some((
                    &running.connection,
                    running.connection.names().into_iter().nth(place)?,
                ))
            });
            if let Some((source, name)) = found {
                let age = since_start.saturating_sub(*at);
                let wall = dated(
                    wall_clock().saturating_sub(age),
                    &self.pipeline.date(monotonic(*at)),
                );
                recorder.line(
                    &Line {
                        connection: &source.id,
                        name: &name,
                        format: source.format,
                        interface: source.interface.as_deref(),
                        sender: *sender,
                        bytes,
                        read: monotonic(*at),
                    },
                    wall,
                );
            }
        }
        self.pipeline.handle(event);
    }

    /// Whether there is nothing left to wait for: every connection is a log, and each has ended.
    fn ended(&self) -> bool {
        !self.unopened
            && !self.running.is_empty()
            && self.running.iter().all(|running| {
                matches!(running.connection.kind, Kind::Log(_))
                    && running.handles.iter().all(Handle::is_finished)
            })
    }

    /// Takes the events that arrive within [`TICK`] and ticks the store.
    pub fn run_once(&mut self) {
        // Looked at before the channel: what an ended thread sent is there by now.
        let ended = self.ended();
        let stopped: Vec<bool> = self
            .retiring
            .iter()
            .map(|(_, handles)| handles.iter().all(Handle::is_finished))
            .collect();
        let mut idle = false;
        let received = self.events.recv_timeout(TICK);
        // Looked at once for all the events that are taken now.
        self.look_at_clock();
        match received {
            Ok(event) => {
                self.take(event);
                // Bounded, so that a fast sender cannot keep the store from being ticked.
                for _ in 0..QUEUE {
                    let Ok(event) = self.events.try_recv() else {
                        break;
                    };
                    self.take(event);
                }
            }
            Err(RecvTimeoutError::Timeout) => idle = true,
            // Not while this holds a sender.
            Err(RecvTimeoutError::Disconnected) => {
                std::thread::sleep(TICK);
                idle = true;
            }
        }
        // Their events are gone from the queue, so their ids are free.
        let mut stopped = stopped.into_iter();
        self.retiring.retain(|_| !stopped.next().unwrap_or(false));
        let now = self.now();
        let replaying = self
            .running
            .iter()
            .any(|running| matches!(running.connection.kind, Kind::Log(_)));
        self.pipeline.set_replaying(replaying);
        self.pipeline.tick(now);
        // After the tick, which is after what a log that was closed said has been withdrawn.
        self.reading_log.store(replaying, Ordering::SeqCst);
        self.write_output(now);
        self.keep_identity();
        // Only the last tick's: whoever wants them takes them after each.
        self.transitions = match &mut self.actions {
            Some(actions) => actions.step(&mut self.pipeline, now),
            None => self.pipeline.drain_alert_transitions(),
        };
        let date = self.pipeline.date(now);
        if let Some(recorder) = &mut self.recorder
            && let Some(truth) = satellite_date(&date).and_then(|m| u64::try_from(m).ok())
        {
            recorder.dated(Duration::from_millis(truth), now);
        }
        self.finished = ended && idle;
    }

    /// What happened to the alerts in the last [`Inputs::run_once`], in order.
    pub fn take_transitions(&mut self) -> Vec<Transition> {
        std::mem::take(&mut self.transitions)
    }

    /// Puts back the alerts that were saved, and sets the clock to go on from when they were
    /// (SPEC-0214). Nothing may have read the clock or raised an alert before.
    pub fn restore_alerts(&mut self, saved: database::alerts::Saved) {
        // A computer's clock that is behind makes no time pass backwards.
        let off = u64::try_from(computer_clock().saturating_sub(saved.time)).unwrap_or(0);
        let then = Duration::from_nanos(saved.clock.as_nanos());
        self.continue_clock(then.saturating_add(Duration::from_millis(off)));
        let now = self.now();
        self.pipeline
            .restore_alerts(saved.alerts, saved.last_id, now);
    }

    /// Raises the caution that the alerts are not saved, with why, or ends it (SPEC-0214).
    pub fn alerts_saved(&mut self, why_not: Option<&str>) {
        let now = self.now();
        let identity = Identity {
            kind: NOT_SAVED.into(),
            subject: Subject::OwnVessel,
            origin: engine_api::Origin::Engine("alerts".into()),
        };
        match why_not {
            None => self.pipeline.end(&identity, now),
            Some(why) => self.pipeline.raise(
                Raise {
                    identity,
                    priority: Priority::Caution,
                    details: Details {
                        text: Some(why.to_owned()),
                        ..Details::default()
                    },
                },
                now,
            ),
        }
    }

    /// Acknowledges an alert now, for this client.
    ///
    /// # Errors
    ///
    /// Why nothing was done.
    pub fn acknowledge(&mut self, id: AlertId, client: &str) -> Result<(), NotAcknowledged> {
        let now = self.now();
        self.pipeline.acknowledge(id, client, now)
    }

    /// Quietens an alert now, for this client.
    ///
    /// # Errors
    ///
    /// Why nothing was done.
    pub fn silence(&mut self, id: AlertId, client: &str) -> Result<(), NotSilenced> {
        let now = self.now();
        self.pipeline.silence(id, client, now)
    }

    /// The man overboard button.
    pub fn raise_mob(&mut self, client: &str) -> Result<(), NotRaised> {
        let now = self.now();
        self.pipeline.raise_mob(client, now)
    }

    /// Ends an alert that only a person can close.
    pub fn end_alert(&mut self, id: AlertId, client: &str) -> Result<(), NotEnded> {
        let now = self.now();
        self.pipeline.end_alert(id, client, now)
    }

    /// The date, once it is one that the satellites have confirmed.
    pub fn satellite_date(&self) -> Option<i64> {
        satellite_date(&self.pipeline.date(self.now()))
    }

    /// [`Inputs::is_replaying`], as another thread reads it.
    pub fn reading_log(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.reading_log)
    }

    /// Whether a log is being replayed, whose positions are not where the boat is now.
    pub fn is_replaying(&self) -> bool {
        self.pipeline.replaying
    }

    /// The position that can be relied on now.
    pub fn fresh_position(&self) -> Option<Position> {
        self.pipeline.fresh_position(self.now())
    }

    /// The engine's date now, in milliseconds since 1970.
    pub fn date_now(&self) -> Option<i64> {
        self.pipeline.date(self.now()).millis
    }

    /// The number at this path of the own vessel now.
    pub fn fresh_number(&self, path: &str) -> Option<f64> {
        self.pipeline.fresh_number(path, self.now())
    }

    /// The true heading now.
    pub fn fresh_heading(&self) -> Option<Angle> {
        self.pipeline.fresh_heading(self.now())
    }

    /// See [`Pipeline::navigate`].
    pub fn navigate<T>(
        &mut self,
        what: impl FnOnce(&mut Navigator, Option<Position>, &mut Alerts, Monotonic) -> T,
    ) -> T {
        let now = self.now();
        self.pipeline.navigate(now, what)
    }

    /// The active course as it is saved, and as it is shown.
    pub fn course(&self) -> (Option<SavedCourse>, Option<engine_api::ActiveCourse>) {
        self.pipeline.course()
    }

    /// The arrival radius where a leg says none.
    pub fn set_arrival_radius(&mut self, metres: f64) {
        self.pipeline.set_arrival_radius(metres);
    }

    /// Ends the restored alerts of connections that are not configured any more.
    pub fn settle_restored(&mut self, configured: &BTreeSet<String>) {
        let now = self.now();
        self.pipeline.settle_restored(configured, now);
    }

    /// Takes the anchor watch.
    pub fn watch(&mut self, watch: Option<Watch>) {
        let now = self.now();
        self.pipeline.watch(watch, now);
    }

    /// How far the boat is from the anchor, with a watch and a position.
    pub fn anchor_distance(&self) -> Option<f64> {
        self.pipeline.anchor_distance()
    }

    /// The devices found with too many alerts since the last call (SPEC-0111).
    pub fn take_device_problems(&mut self) -> Vec<String> {
        self.pipeline.take_device_problems()
    }

    /// The limits there are now (SPEC-0110).
    pub fn set_limits(&mut self, limits: &[Limit]) {
        let now = self.now();
        self.pipeline.set_limits(limits, now);
    }

    /// The limits that cannot be read, and whether their folder can (SPEC-0110).
    pub fn limits_unreadable(&mut self, names: &[String], folder: bool) {
        let now = self.now();
        self.pipeline.limits_unreadable(names, folder, now);
    }

    /// What was found wrong with limits since the last call.
    pub fn take_limit_problems(&mut self) -> Vec<String> {
        self.pipeline.take_limit_problems()
    }

    /// Says whether the document of the watch can be read.
    pub fn watch_unreadable(&mut self, unreadable: bool) {
        self.pipeline.watch_unreadable(unreadable);
    }

    /// The instant that the clock of the store and the events starts at.
    pub fn origin(&self) -> Time {
        self.origin.clone()
    }

    /// Counts time on the clock of a replay, before anything is read from the engine's clock.
    pub fn run_on(&mut self, clock: Arc<RunClock>) {
        self.origin = Time::Run(clock);
    }

    /// The time on the clock of the store and the events.
    pub fn now(&self) -> Monotonic {
        monotonic(self.since_start())
    }

    fn since_start(&self) -> Duration {
        self.base.saturating_add(self.origin.elapsed())
    }

    /// Where the engine's clock is to go on from. To be said before anything is read from it.
    pub fn continue_clock(&mut self, base: Duration) {
        self.base = base;
    }

    /// What the engine's clock showed at [`Inputs::origin`].
    pub fn base(&self) -> Duration {
        self.base
    }

    /// Chooses where the active course is sent (SPEC-0145).
    pub fn choose_course_output(
        &mut self,
        to: Option<(ConnectionId, Vec<CourseSentence>)>,
    ) -> Result<(), NotAnOutput> {
        if let Some((id, _)) = &to {
            // Nothing else can be written to.
            let writable = self.running.iter().any(|running| {
                let connection = &running.connection;
                running.ids.contains(id)
                    && match connection.kind {
                        Kind::Tcp(_) | Kind::Serial(..) => true,
                        Kind::Udp(_) => connection.send_to.is_some(),
                        Kind::Listen(..) => true,
                        Kind::SocketCan(_) => true,
                        Kind::Log(_) => false,
                    }
            });
            if !writable {
                return Err(NotAnOutput);
            }
        }
        // The count of what was lost starts over only with another connection.
        let connection = to.as_ref().map(|(id, _)| *id);
        if connection != self.pipeline.course_output() {
            self.output_lost = self.output_failures(connection);
        }
        self.pipeline.set_course_output(to)
    }

    /// Switches the course output on as the documents say (SPEC-0147): the preferred connection that
    /// names sentences.
    fn apply_course_output(&mut self, wanted: &[&Connection], problems: &mut Vec<String>) {
        let all: Vec<Connection> = wanted.iter().map(|&c| c.clone()).collect();
        let mut named = preference(&all)
            .into_iter()
            .filter(|c| !c.course_output.is_empty());
        let first = named.next();
        for other in named {
            problems.push(format!(
                "{}: course_output: only one connection is written to, the preferred one",
                other.id
            ));
        }
        let to = match first {
            None => None,
            Some(first) => {
                let open = self.running.iter().find(|r| r.connection.id == first.id);
                // Nothing goes to another in its place.
                let Some(&id) = open.and_then(|running| running.ids.first()) else {
                    self.pipeline.lose_course_output();
                    return;
                };
                self.pipeline.set_course_bearings(first.course_bearings);
                Some((id, first.course_output.clone()))
            }
        };
        // A connection that is open and names sentences can be written to: its document was checked.
        if self.choose_course_output(to).is_err() {
            problems.push("course_output: cannot be written to".to_owned());
        }
    }

    /// Passes on what the documents say (SPEC-0160). Every place of a server is written to.
    fn apply_relay(&mut self, wanted: &[&Connection], problems: &mut Vec<String>) {
        let mut to = Vec::new();
        let mut orphaned = false;
        for connection in wanted.iter().filter(|c| !c.relay.is_empty()) {
            let open = self
                .running
                .iter()
                .find(|r| r.connection.id == connection.id);
            match open.and_then(|running| running.ids.first()) {
                Some(&id) => to.push((id, connection.relay.clone())),
                None => orphaned = true,
            }
        }
        // A connection that is open and asks for it can be written to: its document was checked.
        if self.pipeline.set_relay(&to, orphaned).is_err() {
            problems.push("relay: cannot be written to".to_owned());
        }
        self.relay_lost = self.relay_failures();
    }

    /// Writes alerts as the documents say (SPEC-0189). Every place of a server is written to.
    fn apply_alert_output(&mut self, wanted: &[&Connection], problems: &mut Vec<String>) {
        let mut to = Vec::new();
        let mut orphaned = false;
        for connection in wanted.iter().filter(|c| !c.alert_output.is_empty()) {
            let open = self
                .running
                .iter()
                .find(|r| r.connection.id == connection.id);
            match open.and_then(|running| running.ids.first()) {
                Some(&id) => to.push((id, connection.alert_output.clone())),
                None => orphaned = true,
            }
        }
        // A connection that is open and asks for it can be written to: its document was checked.
        if self.pipeline.set_alert_output(&to, orphaned).is_err() {
            problems.push("alert_output: cannot be written to".to_owned());
        }
        self.alert_lost = self.lost_of(self.pipeline.alerted());
    }

    /// The writes that these connections took and could not do.
    fn lost_of(&self, connections: std::collections::BTreeSet<ConnectionId>) -> u64 {
        connections.into_iter().fold(0, |lost: u64, connection| {
            lost.saturating_add(self.output_failures(Some(connection)))
        })
    }

    /// The writes that each connection that is passed values took and could not do.
    fn relay_failures(&self) -> BTreeMap<ConnectionId, u64> {
        let to = self.pipeline.relayed_to().into_iter();
        to.map(|id| (id, self.output_failures(Some(id)))).collect()
    }

    /// The open connection that has this id.
    fn running_of(&self, connection: ConnectionId) -> Option<&Running> {
        self.running
            .iter()
            .find(|running| running.ids.contains(&connection))
    }

    /// Whether the connection is still being opened for the first time, and not for too long: it
    /// has neither connected nor failed. A server is open as soon as it listens: with no client,
    /// what is due is lost.
    fn opening(&self, connection: ConnectionId, now: Monotonic) -> bool {
        self.running_of(connection).is_some_and(|running| {
            running.server.is_none()
                && now.since(running.since) < OPENING_PATIENCE
                && running.ids.iter().all(|&id| {
                    let status = self.pipeline.statuses.get(usize::from(id));
                    status.is_some_and(|status| {
                        status.down.is_none()
                            && matches!(status.state, None | Some(State::Connecting))
                    })
                })
        })
    }

    /// The sentences that a connection took and could not write.
    fn output_failures(&self, connection: Option<ConnectionId>) -> u64 {
        let running = connection.and_then(|id| self.running_of(id));
        // All places of a server are written to, and no other connection has more than one.
        let handles = running.map(|running| running.handles.as_slice());
        handles.unwrap_or_default().iter().fold(0, |lost, handle| {
            let stats = handle.stats();
            lost.saturating_add(stats.send_failed)
                .saturating_add(stats.expired)
        })
    }

    /// Takes who the engine is on the buses from `data`, and keeps it there (SPEC-0190).
    pub fn identify(&mut self, data: &Path) {
        self.pipeline.set_identity(join::read_identity(data));
        self.identity = Some((data.to_owned(), None));
    }

    /// Writes who the engine is once it holds an address, and when that changes.
    fn keep_identity(&mut self) {
        let Some((data, kept)) = &mut self.identity else {
            return;
        };
        let held = self.pipeline.held_identity();
        if held.is_none() || held == *kept {
            return;
        }
        *kept = held;
        if let Some(Err(error)) = held.map(|identity| join::write_identity(data, identity)) {
            self.pipeline
                .device_problems
                .push(format!("the address on the bus was not kept: {error}"));
        }
    }

    /// Hands the sentences of this tick to their connection, and says what did not get out.
    fn write_output(&mut self, now: Monotonic) {
        let lost = self.output_failures(self.pipeline.course_output());
        // A connection that was opened anew counts from nothing.
        let mut unsent = lost > self.output_lost;
        self.output_lost = lost;
        let lost = self.relay_failures();
        for (&id, &count) in &lost {
            if count > self.relay_lost.get(&id).copied().unwrap_or_default() {
                self.pipeline.relay_unsent(id, now);
            }
        }
        self.relay_lost = lost;
        let lost = self.lost_of(self.pipeline.alerted());
        let mut alert_unsent = lost > self.alert_lost;
        self.alert_lost = lost;
        let relayed_to = self.pipeline.relayed_to();
        let alerted = self.pipeline.alerted();
        for ready in self.pipeline.take_output() {
            let taken = self
                .running_of(ready.connection)
                .is_some_and(|running| send_to_all(&running.handles, ready.outgoing).is_ok());
            // What is due again is sent once it is open.
            if !taken && self.opening(ready.connection, now) {
                continue;
            }
            if !taken && alerted.contains(&ready.connection) {
                alert_unsent = true;
            }
            if !taken && relayed_to.contains(&ready.connection) {
                self.pipeline.relay_unsent(ready.connection, now);
            }
            if !taken && self.pipeline.course_output() == Some(ready.connection) {
                unsent = true;
            }
        }
        if unsent {
            self.pipeline.output_unsent(now);
        }
        if alert_unsent {
            self.pipeline.alert_output_unsent(now);
        }
    }

    /// What each of these documents says is written to the boat, and what each part is doing
    /// (SPEC-0188).
    pub fn outputs<'a>(&self, documents: impl Iterator<Item = &'a Connection>) -> Vec<Output> {
        documents.map(|document| self.output_of(document)).collect()
    }

    fn output_of(&self, document: &Connection) -> Output {
        let running = self
            .running
            .iter()
            .find(|running| running.connection.id == document.id);
        // Open is what is connected, on any place of a server.
        let open = |id: &ConnectionId| {
            let status = self.pipeline.statuses.get(usize::from(*id));
            status.is_some_and(|status| status.state == Some(State::Connected))
        };
        let id = running
            .filter(|running| running.ids.iter().any(open))
            .and_then(|running| running.ids.first())
            .copied()
            .filter(|_| document.enabled);
        let joining = |id| self.pipeline.joins.state(id);
        let course = |sentence: CourseSentence| match id {
            None => OutputState::NotOpen,
            Some(id) if self.pipeline.course_output() != Some(id) => OutputState::NotChosen,
            Some(id) => joining(id).unwrap_or_else(|| self.pipeline.output.state(sentence)),
        };
        let relay = |kind: RelayKind| match id {
            None => OutputState::NotOpen,
            Some(id) => joining(id).unwrap_or_else(|| self.pipeline.relay.state(id, kind)),
        };
        Output {
            connection: document.id.clone(),
            carries: document.carries(),
            course: document
                .course_output
                .iter()
                .map(|&sentence| Switched {
                    name: sentence.name().to_owned(),
                    state: course(sentence),
                })
                .collect(),
            bearings: match document.course_bearings {
                CourseBearings::Magnetic => Bearings::Magnetic,
                CourseBearings::True => Bearings::True,
            },
            relay: document
                .relay
                .iter()
                .map(|&kind| Switched {
                    name: kind.name().to_owned(),
                    state: relay(kind),
                })
                .collect(),
        }
    }

    /// The values that were refused of the sources of the connection with this name (SPEC-0141).
    pub fn refused(&self, name: &str) -> Vec<RefusedValue> {
        let prefixes = source_prefixes(&Origin::new(name));
        self.pipeline
            .store
            .refused_values()
            .filter(|(_, source, _)| {
                prefixes
                    .iter()
                    .any(|prefix| source.as_str().starts_with(prefix.as_str()))
            })
            .map(|(path, source, count)| RefusedValue {
                path: path.as_str().to_owned(),
                source: source.as_str().to_owned(),
                count,
            })
            .collect()
    }

    /// The pipeline.
    pub fn pipeline(&self) -> &Pipeline {
        &self.pipeline
    }

    /// The open connections, each place of a server by itself, in order of id.
    pub fn connections(&self) -> Vec<(ConnectionId, String)> {
        let mut open: Vec<(ConnectionId, String)> = self
            .running
            .iter()
            .flat_map(|r| r.ids.iter().copied().zip(r.connection.names()))
            .collect();
        open.sort_unstable();
        open
    }

    /// The names of the open connections, in the order of [`Inputs::connections`].
    #[cfg(test)]
    pub fn names(&self) -> Vec<String> {
        self.connections()
            .into_iter()
            .map(|(_, name)| name)
            .collect()
    }

    /// The paths that the user gave to transducers (SPEC-0075), each once; those of a connection
    /// that is gone stay, as their last values do.
    #[cfg(test)]
    pub fn assigned_paths(&self) -> &[String] {
        &self.paths
    }

    fn handle(&self, connection: usize) -> Option<&Handle> {
        self.running.iter().find_map(|running| {
            let place = running
                .ids
                .iter()
                .position(|&id| usize::from(id) == connection)?;
            running.handles.get(place)
        })
    }

    /// Lines dropped on a connection because the engine was slow.
    pub fn dropped(&self, connection: usize) -> u64 {
        self.handle(connection)
            .map_or(0, |handle| handle.stats().dropped)
    }

    /// Lines of a connection whose sentence was longer than the standard allows (SPEC-0029).
    pub fn over_standard(&self, connection: usize) -> u64 {
        self.handle(connection)
            .map_or(0, |handle| handle.stats().framer.over_standard)
    }

    /// Every connection is a log that has ended, and its events have been taken.
    pub fn is_finished(&self) -> bool {
        self.finished
    }
}

impl Drop for Inputs {
    /// Tells every connection to stop before any is waited for, so that the waits do not add up.
    fn drop(&mut self) {
        let running = self.running.iter().flat_map(|r| &r.handles);
        let retiring = self.retiring.iter().flat_map(|(_, handles)| handles);
        for handle in running.chain(retiring) {
            handle.signal_stop();
        }
    }
}

#[cfg(test)]
mod connections_tests;
/// The transport's settings for a connection whose lines are of a gateway's format.
fn framed_for(format: Option<GatewayFormat>, config: Config) -> Config {
    match format {
        Some(GatewayFormat::ActisenseBinary) => config.with_framing(Framing::ActisenseBinary),
        Some(_) => config.with_framing(Framing::Text),
        None => config,
    }
}

/// How a serial port is opened: a speed that is not said is detected from what the port is to send
/// (SPEC-0025, criterion 18).
fn serial_config(format: Option<GatewayFormat>, baud: Baud) -> Config {
    let mode = match baud {
        Baud::Fixed(speed) => BaudMode::Fixed(speed),
        Baud::Auto => BaudMode::Auto { hint: None },
    };
    let mut config = Config::serial(mode);
    config.detector.expects = format;
    framed_for(format, config)
}

#[cfg(test)]
mod tests;
