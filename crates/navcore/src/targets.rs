//! AIS targets: the vessels, beacons and aids that the receivers hear (SPEC-0066).
//!
//! A [`Target`] is one record for one MMSI, made of groups that are each replaced as a whole. A source
//! fills it with [`TargetReport`]s through [`crate::store::Store::apply_target`], and readers find it in
//! the [`crate::store::Snapshot`]. Whether a motion is fresh is worked out when it is read, as for the
//! values of the store. Nothing here knows a message type.

// Indexing can panic; this module goes through `get` and iterators (criterion 12).
#![deny(clippy::indexing_slicing)]

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use geodesy::{Angle, Position};

use crate::store::{Freshness, Monotonic, Quality, SourceId};

mod messages;
pub(crate) use messages::Messages;
pub use messages::{KEPT_MESSAGES_FOR, MAX_MESSAGES, SafetyMessage, SafetyText};

/// Most targets the store holds.
pub const MAX_TARGETS: usize = 2000;
/// How long a target that is not heard any more is kept.
pub const KEPT_FOR: Duration = Duration::from_secs(20 * 60);
/// The same for a distress beacon that has been active, or whose state is not known.
pub const BEACON_KEPT_FOR: Duration = Duration::from_secs(24 * 60 * 60);
/// How long a motion is safe from the connections listed after the one that gave it.
pub const PREFERRED_FOR: Duration = Duration::from_secs(60);
/// How long an MMSI is taken as the own one after the transponder last sent it.
pub const OWN_FOR: Duration = Duration::from_secs(20 * 60);
/// Most connections whose own MMSI is remembered; the one heard longest ago makes room.
const MAX_OWN: usize = 64;

// --- What a target says -------------------------------------------------------------------------

/// The distress beacons that have a range of MMSIs of their own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DistressBeacon {
    /// A search and rescue transmitter (970).
    Sart,
    /// A person overboard (972).
    ManOverboard,
    /// An emergency position indicating beacon (974).
    Epirb,
}

impl DistressBeacon {
    /// The beacon that this MMSI belongs to, if it is one.
    pub fn of(mmsi: u32) -> Option<Self> {
        match mmsi / 1_000_000 {
            970 => Some(Self::Sart),
            972 => Some(Self::ManOverboard),
            974 => Some(Self::Epirb),
            _ => None,
        }
    }
}

/// What a station is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A ship with a class A transponder.
    ClassA,
    /// A vessel with a class B transponder.
    ClassB,
    /// A base station on shore.
    BaseStation,
    /// An aircraft of search and rescue.
    Aircraft,
    /// An aid to navigation.
    AidToNavigation,
    /// A distress beacon.
    Distress(DistressBeacon),
    /// Nothing it sent says what it is.
    Unknown,
}

/// What a report says about the kind of its sender.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KindReport {
    /// It is this.
    Is(Kind),
    /// It is this if nothing else has said what it is.
    Perhaps(Kind),
}

/// What the ship is doing, as its crew set it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavigationStatus {
    /// Under way using engine.
    UnderWayEngine,
    /// At anchor.
    AtAnchor,
    /// Not under command.
    NotUnderCommand,
    /// Restricted in her ability to manoeuvre.
    RestrictedManoeuvrability,
    /// Constrained by her draught.
    ConstrainedByDraught,
    /// Moored.
    Moored,
    /// Aground.
    Aground,
    /// Engaged in fishing.
    Fishing,
    /// Under way sailing.
    UnderWaySailing,
    /// Towing astern.
    TowingAstern,
    /// Pushing ahead or towing alongside.
    PushingAhead,
    /// An active distress beacon.
    BeaconActive,
    /// A value with no meaning yet.
    Reserved,
}

/// How fast a vessel turns, positive to starboard.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TurnRate {
    /// Radians per second.
    Rate(f64),
    /// To starboard, faster than the sensor or the message can say.
    ToStarboard,
    /// To port, faster than the sensor or the message can say.
    ToPort,
}

/// Where a position comes from, as its sender says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fix {
    /// A positioning system that works.
    Live,
    /// Entered by hand.
    Manual,
    /// Dead reckoning.
    DeadReckoning,
    /// A positioning system that does not work: the position is an old one.
    Inoperative,
}

/// Where a station is and how it moves. Replaced as a whole by the next report.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Motion {
    /// `navigation.position`: where it is now, if the report says so. A position that is no longer
    /// current is in [`Target::last_position`] only.
    pub position: Option<Position>,
    /// `navigation.speedOverGround`, in metres per second.
    pub speed: Option<f64>,
    /// `navigation.courseOverGroundTrue`.
    pub course: Option<Angle>,
    /// `navigation.headingTrue`.
    pub heading: Option<Angle>,
    /// `navigation.rateOfTurn`.
    pub turn_rate: Option<TurnRate>,
    /// Altitude of an aircraft, in metres.
    pub altitude: Option<f64>,
    /// `navigation.state`.
    pub status: Option<NavigationStatus>,
    /// Whether the position is said to be better than 10 m.
    pub high_accuracy: bool,
    /// Where the position comes from; `None` if the message does not say.
    pub fix: Option<Fix>,
    /// Whether the position is rounded to a tenth of a minute (about 185 m).
    pub coarse: bool,
    /// How long this report is fresh: it depends on how often its sender reports.
    pub fresh_for: Duration,
}

impl Motion {
    /// A motion that says nothing, fresh for this long.
    pub fn new(fresh_for: Duration) -> Self {
        Self {
            position: None,
            speed: None,
            course: None,
            heading: None,
            turn_rate: None,
            altitude: None,
            status: None,
            high_accuracy: false,
            fix: None,
            coarse: false,
            fresh_for,
        }
    }
}

/// How big a vessel is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Size {
    /// Distances from the reference point of the position, in metres; zero when not given.
    Dimensions {
        /// To the bow.
        to_bow: u16,
        /// To the stern.
        to_stern: u16,
        /// To the port side.
        to_port: u16,
        /// To the starboard side.
        to_starboard: u16,
    },
    /// Not given: it is a craft of the ship with this MMSI.
    MotherShip(u32),
}

/// What seldom changes about a vessel.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Static {
    /// `design.aisShipType`: the number of the ship type.
    pub ship_type: Option<u8>,
    /// `communication.callsignVhf`.
    pub call_sign: Option<Arc<str>>,
    /// `registrations.imo`.
    pub imo: Option<u32>,
    /// `design.length`, `design.beam`, `sensors.ais.fromBow` and `sensors.ais.fromCenter`.
    pub size: Option<Size>,
}

/// An estimated time of arrival, in UTC. It has no year.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Arrival {
    /// 1 to 12.
    pub month: Option<u8>,
    /// 1 to 31.
    pub day: Option<u8>,
    /// 0 to 23.
    pub hour: Option<u8>,
    /// 0 to 59.
    pub minute: Option<u8>,
}

/// Where a ship is going.
#[derive(Debug, Clone, PartialEq)]
pub struct Voyage {
    /// `navigation.destination.commonName`.
    pub destination: Option<Arc<str>>,
    /// `navigation.destination.eta`.
    pub arrival: Arrival,
    /// `design.draft`: the present draught in metres, if given.
    pub draught: Option<f64>,
}

/// What an aid to navigation is made of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AidStation {
    /// It floats.
    Floating,
    /// It stands on the ground.
    Fixed,
    /// It is there, but another station sends for it where it should be.
    SyntheticPredicted,
    /// It is there, and another station sends for it where it is.
    SyntheticMonitored,
    /// There is nothing there.
    Virtual,
    /// It moves.
    Mobile,
    /// A value with no meaning yet.
    Reserved(u8),
}

/// The state of an aid to navigation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AidStatus {
    /// On station.
    OnStation,
    /// On station, and hard to see.
    NotProperlyVisible,
    /// The position is the one intended.
    IntendedPosition,
    /// Off station, and nobody knows where.
    OffStationUnknown,
    /// Off station, at the position given.
    OffStation,
    /// Adrift.
    Adrift,
    /// Removed.
    Removed,
    /// Temporary.
    Temporary,
    /// It marks a hazard that has no other mark.
    UnmarkedHazard,
    /// It marks an obstruction that has no other mark.
    UnmarkedObstruction,
    /// A value with no meaning yet.
    Reserved(u8),
}

/// What an aid to navigation is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Aid {
    /// `atonType`: the number of the aid type.
    pub aid_type: u8,
    /// `offPosition`: whether a floating aid is out of its place, if its message says.
    pub off_position: Option<bool>,
    /// `virtual`: whether there is nothing there, if its message says.
    pub virtual_aid: Option<bool>,
    /// What it is made of, if its message says.
    pub station: Option<AidStation>,
    /// Its state, if its message says.
    pub status: Option<AidStatus>,
}

/// The state of a distress beacon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BeaconState {
    /// Somebody needs help.
    Active,
    /// Being tested.
    Test,
    /// Switched off.
    Off,
    /// The alarm was withdrawn.
    Cancelled,
    /// It says something that nobody recognised, and nothing else so far.
    Unknown,
}

/// The course of a mobile aid, or why it has none.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AidCourse {
    /// Over the ground, from true north.
    Course(Angle),
    /// Not reported.
    Unreported,
    /// Held on station by its own propulsion.
    HeldOnStation,
    /// Adrift on purpose.
    Adrift,
    /// Tethered.
    Tethered,
    /// Unknown.
    Unknown,
}

/// What a line of an area is part of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AidLine {
    /// It starts at the position and is the right-hand edge of an area.
    FromPosition,
    /// It starts at the position and closes a sector.
    SectorSide,
    /// Its middle is the position and it bounds an area.
    ThroughPosition,
    /// Its middle is the position and it closes a quadrilateral.
    QuadrilateralSide,
}

/// The size, movement or area of a mobile aid, or one part of its area. Lengths are in metres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Extent {
    /// The size of the structure around the position.
    Structure {
        /// Radius.
        radius: Option<f64>,
        /// Height above sea level.
        height: Option<f64>,
    },
    /// The circle a floating aid swings in around the position.
    SwingCircle {
        /// Radius.
        radius: Option<f64>,
    },
    /// The movement of the aid.
    Movement {
        /// Course.
        course: AidCourse,
        /// Speed over ground, metres per second.
        speed: Option<f64>,
    },
    /// One corner of a polygon.
    PolygonCorner {
        /// Its number from 1; 0 is the last, which joins the first.
        number: u16,
        /// How many lines the polygon has, as sent.
        lines: u16,
    },
    /// An area around the position.
    Circle {
        /// Radius.
        radius: Option<f64>,
    },
    /// A line at the edge of an area.
    Line {
        /// What it is part of.
        kind: AidLine,
        /// Its direction, clockwise from true north.
        bearing: Angle,
        /// Its length.
        length: Option<f64>,
    },
}

/// One part as a source tells it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ExtentReport {
    /// The part.
    pub extent: Extent,
    /// The position of its message.
    pub position: Option<Position>,
    /// Whether other messages carry more parts.
    pub more: bool,
}

/// One part as it is held.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ExtentPart {
    /// The part.
    pub extent: Extent,
    /// The position of its message.
    pub position: Option<Position>,
}

/// Most parts one target holds.
pub const MAX_EXTENTS: usize = 20;
/// How long a part is shown after it was last heard.
pub const EXTENT_KEPT_FOR: Duration = Duration::from_secs(9 * 60);

// --- What a source tells ------------------------------------------------------------------------

/// When a motion replaces the one the target has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Replaces {
    /// Always.
    Always,
    /// Only one that is not fresh, has no current position or is itself coarse.
    Coarse,
    /// Only one that is not fresh.
    NotFresh,
    /// Only one that is not fresh, has no current position or is at the same place: the position is one
    /// of several that belong to the target, such as the corners of an area.
    Part,
}

/// A motion as a source tells it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MotionReport {
    /// The motion, with the position it gives.
    pub motion: Motion,
    /// Whether the position is said not to be where the station is now.
    pub outdated: bool,
    /// Which motions it replaces.
    pub replaces: Replaces,
}

/// The static data as a source tells them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StaticReport {
    /// The data.
    pub data: Static,
    /// Whether the message has a field for the call sign. If not, the one that is known stays.
    pub has_call_sign: bool,
}

/// What one message says about its sender. With no group and no kind it says only that the sender was
/// heard, and makes no target.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TargetReport {
    /// The kind of station.
    pub kind: Option<KindReport>,
    /// Where it is and how it moves.
    pub motion: Option<MotionReport>,
    /// Its name; the inner `None` when it has none.
    pub name: Option<Option<Arc<str>>>,
    /// Its static data.
    pub data: Option<StaticReport>,
    /// Its voyage.
    pub voyage: Option<Voyage>,
    /// What it is as an aid to navigation.
    pub aid: Option<Aid>,
    /// What it says as a distress beacon; nothing for any other MMSI.
    pub beacon: Option<BeaconState>,
    /// The size, movement or area of a mobile aid, or one part of it.
    pub extent: Option<ExtentReport>,
    /// A safety message it sent; it is kept apart from the target.
    pub safety: Option<SafetyText>,
}

impl TargetReport {
    /// Whether it says anything about a station with this MMSI.
    fn says_something(&self, beacon: Option<DistressBeacon>) -> bool {
        self.kind.is_some()
            || self.motion.is_some()
            || self.name.is_some()
            || self.data.is_some()
            || self.voyage.is_some()
            || self.aid.is_some()
            || self.extent.is_some()
            || (self.beacon.is_some() && beacon.is_some())
    }
}

// --- What readers see ---------------------------------------------------------------------------

/// A group of a target, with where it came from.
#[derive(Debug, Clone, PartialEq)]
pub struct Group<T> {
    /// What it says.
    pub value: T,
    /// Who reported it.
    pub source: SourceId,
    /// When it arrived.
    pub received: Monotonic,
    /// How far it can be trusted.
    pub quality: Quality,
}

/// A motion as the reader sees it at one moment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MotionReading<'a> {
    /// The motion and where it came from.
    pub group: &'a Group<Motion>,
    /// Its age at the time of the read.
    pub age: Duration,
    /// Fresh or stale at the time of the read.
    pub freshness: Freshness,
}

/// The last place a station is known to have been.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LastPosition {
    /// The place.
    pub position: Position,
    /// Whether it is rounded to a tenth of a minute.
    pub coarse: bool,
}

impl LastPosition {
    /// Whether both can be the same place: exactly, or within the tenth of a minute to which a coarse one
    /// is rounded.
    fn is_same_place(&self, other: &Self) -> bool {
        const COARSE: f64 = 0.1 / 60.0;
        if !self.coarse && !other.coarse {
            return self.position == other.position;
        }
        let near = |a: f64, b: f64| (a - b).abs() <= COARSE;
        let longitude = self.position.longitude_degrees() - other.position.longitude_degrees();
        near(
            self.position.latitude_degrees(),
            other.position.latitude_degrees(),
        ) && (near(longitude, 0.0) || near(longitude.abs(), 360.0))
    }
}

/// What a station sends every few minutes. Apart from the rest, because a target is copied when a
/// position arrives.
#[derive(Debug, Clone, PartialEq, Default)]
struct Details {
    name: Option<Group<Option<Arc<str>>>>,
    data: Option<Group<Static>>,
    voyage: Option<Group<Voyage>>,
    aid: Option<Group<Aid>>,
    /// In the order they were last heard, oldest first.
    extents: Vec<Group<ExtentPart>>,
}

/// One station, as the last messages left it.
#[derive(Debug, Clone, PartialEq)]
pub struct Target {
    mmsi: u32,
    kind: Kind,
    own: bool,
    first_heard: Monotonic,
    last_heard: Monotonic,
    max_future: Duration,
    motion: Option<Group<Motion>>,
    /// The place in the order of the connections of the one that gave the motion.
    motion_rank: usize,
    last_position: Option<Group<LastPosition>>,
    details: Arc<Details>,
    beacon: Option<Group<BeaconState>>,
    has_been_active: bool,
}

impl Target {
    /// Its MMSI. It is not checked: two stations with the same number are one target.
    pub fn mmsi(&self) -> u32 {
        self.mmsi
    }

    /// Its Signal K context, `urn:mrn:imo:mmsi:` and nine digits.
    pub fn context(&self) -> String {
        format!("urn:mrn:imo:mmsi:{:09}", self.mmsi)
    }

    /// What it is.
    pub fn kind(&self) -> Kind {
        self.kind
    }

    /// Whether it has the MMSI that the own transponder sends: the chart and the collision alarm leave
    /// it out.
    pub fn is_own(&self) -> bool {
        self.own
    }

    /// When its first message arrived.
    pub fn first_heard(&self) -> Monotonic {
        self.first_heard
    }

    /// When its last message arrived.
    pub fn last_heard(&self) -> Monotonic {
        self.last_heard
    }

    /// Where it is and how it moves, as a reader at `now` sees it.
    pub fn motion(&self, now: Monotonic) -> Option<MotionReading<'_>> {
        let group = self.motion.as_ref()?;
        Some(MotionReading {
            group,
            age: now.since(group.received),
            freshness: if is_fresh(group, now, self.max_future) {
                Freshness::Fresh
            } else {
                Freshness::Stale
            },
        })
    }

    /// The last place it is known to have been, current or not. Its time is when it was first told.
    pub fn last_position(&self) -> Option<&Group<LastPosition>> {
        self.last_position.as_ref()
    }

    /// `name`; the inner `None` when it says it has none.
    pub fn name(&self) -> Option<&Group<Option<Arc<str>>>> {
        self.details.name.as_ref()
    }

    /// Its static data.
    pub fn data(&self) -> Option<&Group<Static>> {
        self.details.data.as_ref()
    }

    /// Its voyage.
    pub fn voyage(&self) -> Option<&Group<Voyage>> {
        self.details.voyage.as_ref()
    }

    /// What it is as an aid to navigation.
    pub fn aid(&self) -> Option<&Group<Aid>> {
        self.details.aid.as_ref()
    }

    /// The parts of its size and area that were heard lately (SPEC-0079).
    pub fn extents(&self, now: Monotonic) -> impl Iterator<Item = &Group<ExtentPart>> {
        self.details.extents.iter().filter(move |part| {
            part.received <= now.plus(self.max_future)
                && now.since(part.received) <= EXTENT_KEPT_FOR
        })
    }

    /// Its state as a distress beacon.
    pub fn beacon(&self) -> Option<&Group<BeaconState>> {
        self.beacon.as_ref()
    }
}

// --- The rules ----------------------------------------------------------------------------------

fn is_fresh(motion: &Group<Motion>, now: Monotonic, max_future: Duration) -> bool {
    motion.received <= now.plus(max_future) && now.since(motion.received) <= motion.value.fresh_for
}

/// Whether one part takes the place of the other: of the same kind, the same corner or the same line.
fn same_part(a: Extent, b: Extent) -> bool {
    match (a, b) {
        (Extent::PolygonCorner { number: a, .. }, Extent::PolygonCorner { number: b, .. }) => {
            a == b
        }
        (Extent::Line { kind: a, .. }, Extent::Line { kind: b, .. }) => a == b,
        _ => std::mem::discriminant(&a) == std::mem::discriminant(&b),
    }
}

/// Whether both are corners, of polygons with different numbers of lines.
fn other_polygon(a: Extent, b: Extent) -> bool {
    matches!(
        (a, b),
        (Extent::PolygonCorner { lines: a, .. }, Extent::PolygonCorner { lines: b, .. }) if a != b
    )
}

/// Puts a value in its place, unless the one there is newer. Returns whether it did.
fn replace<T>(held: &mut Option<Group<T>>, at: Monotonic, source: &SourceId, value: T) -> bool {
    if held.as_ref().is_some_and(|held| at < held.received) {
        return false;
    }
    *held = Some(Group {
        value,
        source: source.clone(),
        received: at,
        quality: Quality::Good,
    });
    true
}

impl Details {
    /// Takes one part of an extent. Returns `false` if it is older than what it would replace.
    fn apply_extent(&mut self, at: Monotonic, source: &SourceId, report: ExtentReport) -> bool {
        // A part that says none follow replaces all of them, so none may be newer.
        let older = |held: &Group<ExtentPart>| {
            at < held.received
                && (!report.more
                    || same_part(held.value.extent, report.extent)
                    || other_polygon(held.value.extent, report.extent))
        };
        if self.extents.iter().any(older) {
            return false;
        }
        self.extents.retain(|held| {
            report.more
                && !same_part(held.value.extent, report.extent)
                && !other_polygon(held.value.extent, report.extent)
                && at.since(held.received) <= EXTENT_KEPT_FOR
        });
        let part = Group {
            value: ExtentPart {
                extent: report.extent,
                position: report.position,
            },
            source: source.clone(),
            received: at,
            quality: Quality::Good,
        };
        let place = self.extents.partition_point(|held| held.received <= at);
        self.extents.insert(place, part);
        if self.extents.len() > MAX_EXTENTS {
            self.extents.remove(0);
        }
        true
    }

    /// Takes the groups of one report. Returns `false` if one was older than what it would replace.
    fn apply(
        &mut self,
        at: Monotonic,
        source: &SourceId,
        name: Option<Option<Arc<str>>>,
        data: Option<StaticReport>,
        voyage: Option<Voyage>,
        aid: Option<Aid>,
    ) -> bool {
        let mut in_order = true;
        if let Some(name) = name {
            in_order &= replace(&mut self.name, at, source, name);
        }
        if let Some(StaticReport {
            mut data,
            has_call_sign,
        }) = data
        {
            if !has_call_sign {
                let known = self.data.as_ref().map(|held| held.value.call_sign.clone());
                data.call_sign = known.flatten();
            }
            in_order &= replace(&mut self.data, at, source, data);
        }
        if let Some(voyage) = voyage {
            in_order &= replace(&mut self.voyage, at, source, voyage);
        }
        if let Some(aid) = aid {
            in_order &= replace(&mut self.aid, at, source, aid);
        }
        in_order
    }
}

impl Target {
    fn new(mmsi: u32, at: Monotonic, own: bool, max_future: Duration) -> Self {
        Self {
            mmsi,
            kind: DistressBeacon::of(mmsi).map_or(Kind::Unknown, Kind::Distress),
            own,
            first_heard: at,
            last_heard: at,
            max_future,
            motion: None,
            motion_rank: usize::MAX,
            last_position: None,
            details: Arc::default(),
            beacon: None,
            has_been_active: false,
        }
    }

    /// Whether it is a beacon that may still need help.
    fn is_distress(&self) -> bool {
        let unknown = self
            .beacon
            .as_ref()
            .is_none_or(|beacon| beacon.value == BeaconState::Unknown);
        matches!(self.kind, Kind::Distress(_)) && (self.has_been_active || unknown)
    }

    /// The last moment at which it is kept if nothing more is heard.
    fn kept_until(&self) -> Monotonic {
        self.last_heard.plus(if self.is_distress() {
            BEACON_KEPT_FOR
        } else {
            KEPT_FOR
        })
    }

    /// Takes one report. Returns whether every group was taken or left alone by a rule, and none was
    /// older than the one it would replace.
    fn apply(
        &mut self,
        at: Monotonic,
        source: &SourceId,
        rank: usize,
        report: TargetReport,
    ) -> bool {
        let latest = at >= self.last_heard;
        self.last_heard = self.last_heard.max(at);
        match report.kind {
            _ if !latest || matches!(self.kind, Kind::Distress(_)) => {}
            Some(KindReport::Is(kind)) => self.kind = kind,
            Some(KindReport::Perhaps(kind)) if self.kind == Kind::Unknown => self.kind = kind,
            _ => {}
        }
        let mut in_order = true;
        let mut beacon = report.beacon;
        if let Some(motion) = report.motion {
            if motion.motion.status == Some(NavigationStatus::BeaconActive) {
                beacon = Some(BeaconState::Active);
            }
            in_order &= self.apply_motion(at, source, rank, motion);
        }
        if report.name.is_some()
            || report.data.is_some()
            || report.voyage.is_some()
            || report.aid.is_some()
            || report.extent.is_some()
        {
            let TargetReport {
                name,
                data,
                voyage,
                aid,
                extent,
                ..
            } = report;
            let details = Arc::make_mut(&mut self.details);
            in_order &= details.apply(at, source, name, data, voyage, aid);
            if let Some(extent) = extent {
                in_order &= details.apply_extent(at, source, extent);
            }
        }
        if let (Some(state), Kind::Distress(_)) = (beacon, self.kind) {
            self.has_been_active |= state == BeaconState::Active;
            // A text that is not recognised never clears a known state.
            if state != BeaconState::Unknown || self.beacon.is_none() {
                in_order &= replace(&mut self.beacon, at, source, state);
            }
        }
        in_order
    }

    /// Takes a motion if the rules let it. Returns `false` if it is older than the one it would replace.
    fn apply_motion(
        &mut self,
        at: Monotonic,
        source: &SourceId,
        rank: usize,
        report: MotionReport,
    ) -> bool {
        let mut motion = report.motion;
        if let Some(held) = &self.motion {
            if at < held.received {
                return false;
            }
            if rank > self.motion_rank && at.since(held.received) <= PREFERRED_FOR {
                return true;
            }
            let open = !is_fresh(held, at, self.max_future);
            let nowhere = held.value.position.is_none();
            let replaces = match report.replaces {
                Replaces::Always => true,
                Replaces::Coarse => open || nowhere || held.value.coarse,
                Replaces::NotFresh => open,
                Replaces::Part => open || nowhere || held.value.position == motion.position,
            };
            if !replaces {
                return true;
            }
        }
        let mut quality = match motion.fix {
            Some(Fix::Manual | Fix::DeadReckoning) => Quality::Suspect,
            _ => Quality::Good,
        };
        let outdated = report.outdated || motion.fix == Some(Fix::Inoperative);
        if let Some(position) = motion.position {
            let last = LastPosition {
                position,
                coarse: motion.coarse,
            };
            // An old position that is sent again and again does not get younger, nor less exact.
            let repeated = self
                .last_position
                .as_mut()
                .filter(|held| outdated && held.value.is_same_place(&last));
            match repeated {
                Some(held) if held.value.coarse => held.value = last,
                Some(_) => {}
                None => {
                    self.last_position = Some(Group {
                        value: last,
                        source: source.clone(),
                        received: at,
                        quality,
                    });
                }
            }
        }
        if outdated {
            motion.position = None;
            // The speed and the course come from the same system.
            quality = Quality::Suspect;
        }
        self.motion = Some(Group {
            value: motion,
            source: source.clone(),
            received: at,
            quality,
        });
        self.motion_rank = rank;
        true
    }
}

/// Whether the name of a source starts like one of these.
pub(crate) fn named(source: &SourceId, prefixes: &[String]) -> bool {
    prefixes
        .iter()
        .any(|prefix| source.as_str().starts_with(prefix.as_str()))
}

// --- The writer's side --------------------------------------------------------------------------

/// What a connection's transponder last said the own MMSI is.
#[derive(Debug)]
struct Own {
    rank: usize,
    source: SourceId,
    mmsi: u32,
    at: Monotonic,
}

/// Every target, as the writer of the store keeps them.
#[derive(Debug)]
pub(crate) struct Targets {
    max_future: Duration,
    // Ordered, so that a snapshot can be searched and a replayed session gives the same list.
    held: BTreeMap<u32, Arc<Target>>,
    own: Vec<Own>,
    /// The own MMSI as the skipper set it; while there is one, the transponders' are not used.
    set_own: Option<u32>,
    /// No target is dropped before this moment has passed.
    next_drop: Option<Monotonic>,
    replaced: u64,
    /// The last list that was published, until something changes.
    published: Option<Arc<[Arc<Target>]>>,
}

impl Targets {
    pub(crate) fn new(max_future: Duration) -> Self {
        Self {
            max_future,
            held: BTreeMap::new(),
            own: Vec::new(),
            set_own: None,
            next_drop: None,
            replaced: 0,
            published: None,
        }
    }

    /// Targets that made room for a new one.
    pub(crate) fn replaced(&self) -> u64 {
        self.replaced
    }

    /// Whether something changed since the last list.
    pub(crate) fn is_changed(&self) -> bool {
        self.published.is_none() && !self.held.is_empty()
    }

    /// Takes a report from the connection with this place in the order of preference. Returns `false` if
    /// any of it came too late.
    pub(crate) fn apply(
        &mut self,
        at: Monotonic,
        mmsi: u32,
        source: &SourceId,
        rank: usize,
        report: TargetReport,
    ) -> bool {
        if !self.held.contains_key(&mmsi) {
            if !report.says_something(DistressBeacon::of(mmsi)) {
                return true;
            }
            self.make_room();
        }
        let is_own = self.is_own(mmsi);
        let target = self
            .held
            .entry(mmsi)
            .or_insert_with(|| Arc::new(Target::new(mmsi, at, is_own, self.max_future)));
        let target = Arc::make_mut(target);
        let in_order = target.apply(at, source, rank, report);
        let until = target.kept_until();
        self.next_drop = Some(self.next_drop.map_or(until, |next| next.min(until)));
        self.published = None;
        in_order
    }

    /// Drops the target heard longest ago if there is no place left; a beacon only if all are.
    fn make_room(&mut self) {
        if self.held.len() < MAX_TARGETS {
            return;
        }
        let oldest = self
            .held
            .values()
            .min_by_key(|target| (target.is_distress(), target.last_heard))
            .map(|target| target.mmsi);
        if let Some(mmsi) = oldest {
            self.held.remove(&mmsi);
            self.replaced = self.replaced.saturating_add(1);
        }
    }

    /// Takes what a transponder says the own MMSI is. Returns `false` if it came too late.
    pub(crate) fn apply_own(
        &mut self,
        at: Monotonic,
        mmsi: u32,
        source: &SourceId,
        rank: usize,
    ) -> bool {
        if mmsi == 0 || DistressBeacon::of(mmsi).is_some() {
            return true;
        }
        let known = self.own.iter().position(|own| {
            // A source that no connection is listed for stands for itself.
            own.rank == rank && (rank != usize::MAX || own.source == *source)
        });
        if let Some(own) = known.and_then(|index| self.own.get_mut(index)) {
            if at < own.at {
                return false;
            }
            own.at = at;
            if own.mmsi != mmsi {
                own.mmsi = mmsi;
                self.mark_own();
            }
            return true;
        }
        if self.own.len() >= MAX_OWN
            && let Some(oldest) = (0..self.own.len()).min_by_key(|&i| self.own.get(i).map(|o| o.at))
        {
            self.own.remove(oldest);
        }
        self.own.push(Own {
            rank,
            source: source.clone(),
            mmsi,
            at,
        });
        self.mark_own();
        true
    }

    /// Whether this is the MMSI of the own vessel: the one that was set, or else one that a
    /// transponder says (SPEC-0076).
    fn is_own(&self, mmsi: u32) -> bool {
        match self.set_own {
            Some(set) => set == mmsi,
            None => self.own.iter().any(|own| own.mmsi == mmsi),
        }
    }

    /// Takes the own MMSI as the skipper set it.
    pub(crate) fn set_own(&mut self, mmsi: Option<u32>) {
        self.set_own = mmsi;
        self.mark_own();
    }

    /// Forgets what the sources whose names start like these said the own MMSI is, and lets any
    /// receiver move what they moved (SPEC-0077). What they heard stays.
    pub(crate) fn withdraw(&mut self, prefixes: &[String]) {
        self.own.retain(|own| !named(&own.source, prefixes));
        self.mark_own();
        for target in self.held.values_mut() {
            let theirs = target
                .motion
                .as_ref()
                .is_some_and(|motion| named(&motion.source, prefixes));
            if theirs {
                Arc::make_mut(target).motion_rank = usize::MAX;
            }
        }
    }

    /// Takes the places of the connections anew (SPEC-0077).
    pub(crate) fn rerank(&mut self, rank: impl Fn(&SourceId) -> usize) {
        for own in &mut self.own {
            own.rank = rank(&own.source);
        }
        for target in self.held.values_mut() {
            // One that was withdrawn stays without a place until it is moved again.
            if let Some(new) = target.motion.as_ref().map(|motion| rank(&motion.source))
                && target.motion_rank != usize::MAX
                && new != target.motion_rank
            {
                Arc::make_mut(target).motion_rank = new;
            }
        }
    }

    /// Marks the targets that have an own MMSI, and no other.
    fn mark_own(&mut self) {
        let marks: Vec<(u32, bool)> = self
            .held
            .values()
            .map(|target| (target.mmsi, self.is_own(target.mmsi)))
            .filter(|&(mmsi, own)| self.held.get(&mmsi).is_some_and(|target| target.own != own))
            .collect();
        for (mmsi, own) in marks {
            if let Some(target) = self.held.get_mut(&mmsi) {
                Arc::make_mut(target).own = own;
                self.published = None;
            }
        }
    }

    /// Drops what has not been heard for too long. Returns whether anything is to be published.
    pub(crate) fn tick(&mut self, now: Monotonic) -> bool {
        let before = self.own.len();
        self.own.retain(|own| now.since(own.at) <= OWN_FOR);
        if self.own.len() != before {
            self.mark_own();
        }
        let mut dropped = false;
        if self.next_drop.is_some_and(|next| now > next) {
            let count = self.held.len();
            self.held.retain(|_, target| now <= target.kept_until());
            dropped = self.held.len() != count;
            if dropped {
                self.published = None;
            }
            self.next_drop = self.held.values().map(|target| target.kept_until()).min();
        }
        dropped || self.is_changed()
    }

    /// The list for a snapshot: the same one until something changes.
    pub(crate) fn list(&mut self) -> Arc<[Arc<Target>]> {
        Arc::clone(
            self.published
                .get_or_insert_with(|| self.held.values().cloned().collect()),
        )
    }
}

/// The target with this MMSI in a list of [`Targets::list`].
pub(crate) fn find(list: &[Arc<Target>], mmsi: u32) -> Option<&Target> {
    let index = list
        .binary_search_by_key(&mmsi, |target| target.mmsi)
        .ok()?;
    list.get(index).map(|target| &**target)
}

#[cfg(test)]
mod tests;
