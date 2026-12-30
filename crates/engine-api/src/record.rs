//! Records: parts that are only true together, which a codec tells the engine (ADR-0035, SPEC-0162).

use std::sync::Arc;

use geodesy::Position;

use crate::{
    Aid, Arrived, BeaconState, Call, CrossTrackError, Direction, DistressBeacon, Extent, Kind,
    Motion, Priority, Range, SourceId, Static, Voyage,
};

/// What a report says about the kind of its sender.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KindReport {
    /// It is this.
    Is(Kind),
    /// It is this if nothing else has said what it is.
    Perhaps(Kind),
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
    /// The second of the minute at which the position was fixed, when the report gives one.
    pub second: Option<u8>,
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
    #[must_use]
    pub fn says_something(&self, beacon: Option<DistressBeacon>) -> bool {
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

/// A safety message as a source tells it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SafetyText {
    /// The station it is for; `None` for a broadcast.
    pub to: Option<u32>,
    /// The text.
    pub text: Arc<str>,
}

/// A part of a statement and its place among the types of statement that have it; the lowest counts.
pub type Ranked<T> = Option<(u8, T)>;

/// What one message says about the course. [`Default`] says nothing.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CourseSays {
    /// Whether this type of message has a field for the name of the destination.
    pub names_destination: bool,
    /// The name of the destination, never empty.
    pub destination: Option<Arc<str>>,
    /// Its position.
    pub position: Option<Position>,
    /// The place of this type among those that say which leg it is; `None` if it never does.
    pub leg: Option<u8>,
    /// The name of the place the leg starts from.
    pub origin: Ranked<Arc<str>>,
    /// Distance and bearing to the destination.
    pub range: Ranked<Range>,
    /// Distance to the track.
    pub cross_track_error: Ranked<CrossTrackError>,
    /// `bearingTrackTrue` and `bearingTrackMagnetic`: the direction of the track.
    pub track: Ranked<Direction>,
    /// `nextPoint.velocityMadeGood`, in metres per second; negative when moving away.
    pub closing_speed: Ranked<f64>,
    /// `nextPoint.timeToGo`, in seconds.
    pub time_to_go: Ranked<f64>,
    /// The heading that the sender wants to be steered.
    pub heading_to_steer: Ranked<Direction>,
    /// Whether the boat has arrived.
    pub arrived: Ranked<Arrived>,
    /// The radius of the arrival circle, in metres.
    pub arrival_radius: Ranked<f64>,
    /// Whether the sender follows a route.
    pub follows_route: Ranked<bool>,
}

/// One message about the course.
#[derive(Debug, Clone, PartialEq)]
pub struct CourseReport {
    /// Its sender and type: it replaces the last one from the same source.
    pub source: SourceId,
    /// What it says, or `None` when it says that it is not valid.
    pub says: Option<CourseSays>,
}

/// What a device says of one of its alerts.
#[derive(Debug, Clone, PartialEq)]
pub enum DeviceSays {
    /// It is so.
    Active {
        /// How urgent.
        priority: Priority,
        /// In the device's words, if this message has them.
        text: Option<String>,
        /// Whether the device says someone there has acknowledged it.
        acknowledged: bool,
    },
    /// It is over.
    Over,
    /// Its words.
    Text(String),
    /// Nothing that changes it, such as a test.
    Nothing,
    /// The device's list of its alerts has this one (SPEC-0180): it was heard of, and no other.
    Listed,
}

/// One message about an alert.
#[derive(Debug, Clone, PartialEq)]
pub struct DeviceReport {
    /// The device, as the names of its sources start.
    pub device: String,
    /// What of the device it is about.
    pub about: String,
    /// The device's number for the alert.
    pub number: u32,
    /// What it says.
    pub says: DeviceSays,
}

/// What an emitter on the bus says (PGN 127233).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MobSays {
    /// Someone is overboard: activated, the button, or nothing about its state.
    Overboard,
    /// It is being tested.
    Test,
    /// It is not active.
    Over,
}

/// One man overboard notification.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MobReport {
    /// The emitter, as it numbers itself.
    pub emitter: Option<u32>,
    /// Its state.
    pub says: MobSays,
    /// Where it is.
    pub position: Option<Position>,
}

/// What a connection made of the DSC and DSE sentences.
#[derive(Debug, Clone, PartialEq)]
pub enum CallNews {
    /// A call arrived.
    Received(Call),
    /// Its expansion arrived, with the finer position.
    Expanded(Call),
    /// Its expansion did not come.
    Missing(Call),
}

/// What a status is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum EnginePart {
    /// An engine (PGN 127489): two words.
    Engine,
    /// Its transmission (PGN 127493): one word, the first.
    Transmission,
}

/// The status that one message gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StatusReport {
    /// What it is about.
    pub part: EnginePart,
    /// Which one.
    pub instance: u8,
    /// The status words; `None` for one that the message does not give.
    pub words: [Option<u16>; 2],
}

/// One active fault code of an engine or its transmission (SPEC-0196).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fault {
    /// The code, the same while the fault is the same: SPN and failure mode.
    pub code: u32,
    /// What it is, in words.
    pub text: String,
}

/// The fault codes that one message lists: all that are active.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FaultReport {
    /// What they are about.
    pub part: EnginePart,
    /// Which one.
    pub instance: u8,
    /// How urgent they are.
    pub priority: Priority,
    /// The codes; none when there is no fault.
    pub faults: Vec<Fault>,
}

/// What one message says of the datum its sender's positions are in.
#[derive(Debug, Clone, PartialEq)]
pub struct DatumReport {
    /// The message's source.
    pub source: SourceId,
    /// The datum's code or name, as sent.
    pub name: String,
    /// Offset from the reference datum in radians, north positive.
    pub latitude_offset: Option<f64>,
    /// Offset from the reference datum in radians, east positive.
    pub longitude_offset: Option<f64>,
    /// Offset in metres.
    pub altitude_offset: Option<f64>,
}

/// What a record says (SPEC-0162).
#[derive(Debug, Clone, PartialEq)]
pub enum Record {
    /// What a station said about itself.
    Station {
        /// Its MMSI.
        mmsi: u32,
        /// What it said.
        report: Box<TargetReport>,
    },
    /// The own transponder sends this MMSI.
    OwnMmsi(u32),
    /// What a sender, a connection and a device, says about the course it is steering.
    Course {
        /// The sender.
        sender: SourceId,
        /// What it says.
        report: Box<CourseReport>,
    },
    /// What came of a selective call.
    Call(Box<CallNews>),
    /// A man overboard notification.
    ManOverboard(MobReport),
    /// What a sender says of the routes it has (SPEC-0069).
    Route(crate::RouteReport),
    /// The datum a sender says its positions are in.
    Datum(DatumReport),
    /// The status words of an engine or its transmission.
    EngineStatus {
        /// The device, as the names of its sources start.
        device: String,
        /// What it says.
        report: StatusReport,
    },
    /// The fault codes of an engine or its transmission (SPEC-0196).
    EngineFaults {
        /// The device, as the names of its sources start.
        device: String,
        /// What it lists.
        report: FaultReport,
    },
    /// What a device says of one of its alerts.
    DeviceAlert(Box<DeviceReport>),
    /// What a GNSS receiver says of its satellites (SPEC-0181).
    Sky(crate::SkyReport),
    /// What a radar says of its targets (SPEC-0182).
    Radar(Box<crate::RadarReport>),
    /// A text of a GNSS receiver.
    ReceiverText(String),
}
