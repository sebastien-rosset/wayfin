//! AIS targets and safety messages (SPEC-0066, SPEC-0079).

use std::sync::Arc;
use std::time::Duration;

use geodesy::{Angle, Position};

use crate::{Freshness, Monotonic, Quality, SourceId};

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

/// One part as it is held.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ExtentPart {
    /// The part.
    pub extent: Extent,
    /// The position of its message.
    pub position: Option<Position>,
}

/// How long a part is shown after it was last heard.
pub const EXTENT_KEPT_FOR: Duration = Duration::from_secs(9 * 60);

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

/// A safety message as it is held.
#[derive(Debug, Clone, PartialEq)]
pub struct SafetyMessage {
    /// The sender.
    pub from: u32,
    /// The station it is for; `None` for a broadcast.
    pub to: Option<u32>,
    /// The text.
    pub text: Arc<str>,
    /// The source that heard it last.
    pub source: SourceId,
    /// When it was first heard.
    pub first_heard: Monotonic,
    /// When it was last heard.
    pub last_heard: Monotonic,
}

/// What a station sends every few minutes. Apart from the rest, because a target is copied when a
/// position arrives.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TargetDetails {
    /// `name`; the inner `None` when it says it has none.
    pub name: Option<Group<Option<Arc<str>>>>,
    /// Its static data.
    pub data: Option<Group<Static>>,
    /// Its voyage.
    pub voyage: Option<Group<Voyage>>,
    /// What it is as an aid to navigation.
    pub aid: Option<Group<Aid>>,
    /// In the order they were last heard, oldest first.
    pub extents: Vec<Group<ExtentPart>>,
}

/// One station, as the last messages left it.
#[derive(Debug, Clone, PartialEq)]
pub struct Target {
    /// Its MMSI. It is not checked: two stations with the same number are one target.
    pub mmsi: u32,
    /// What it is.
    pub kind: Kind,
    /// Whether it has the MMSI that the own transponder sends.
    pub own: bool,
    /// When its first message arrived.
    pub first_heard: Monotonic,
    /// When its last message arrived.
    pub last_heard: Monotonic,
    /// How far after the read a time may be and still be taken as recent.
    pub max_future: Duration,
    /// Where it is and how it moves, fresh or not: read it with [`Target::motion`].
    pub motion: Option<Group<Motion>>,
    /// The last place it is known to have been.
    pub last_position: Option<Group<LastPosition>>,
    /// What it sends every few minutes.
    pub details: Arc<TargetDetails>,
    /// Its state as a distress beacon.
    pub beacon: Option<Group<BeaconState>>,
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
            freshness: if group.is_fresh(now, self.max_future) {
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

    /// The shapes of the parts heard lately (SPEC-0184).
    pub fn areas(&self, now: Monotonic) -> Vec<crate::AidArea> {
        let parts: Vec<_> = self.extents(now).map(|group| &group.value).collect();
        crate::aid_area::areas(&parts)
    }

    /// Its state as a distress beacon.
    pub fn beacon(&self) -> Option<&Group<BeaconState>> {
        self.beacon.as_ref()
    }
}

impl Group<Motion> {
    /// Whether the motion is recent enough to be shown as live at `now`.
    pub fn is_fresh(&self, now: Monotonic, max_future: Duration) -> bool {
        self.received <= now.plus(max_future) && now.since(self.received) <= self.value.fresh_for
    }
}
