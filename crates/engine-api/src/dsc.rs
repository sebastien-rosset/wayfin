//! A received DSC call, as a client reads it in the details of its alert (SPEC-0109).

use geodesy::Position;

/// The format specifier of a call.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CallFormat {
    /// A distress alert.
    Distress,
    /// To all ships.
    AllShips,
    /// To one station.
    Individual,
    /// To a group.
    Group,
    /// To the ships in an area.
    Area,
    /// Another, or none.
    #[default]
    Other,
}

/// The category of a call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallCategory {
    /// Routine.
    Routine,
    /// Safety.
    Safety,
    /// Urgency.
    Urgency,
    /// Distress.
    Distress,
    /// Another code.
    Other,
}

/// The nature of a distress.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DistressNature {
    /// Fire or explosion.
    FireOrExplosion,
    /// Flooding.
    Flooding,
    /// Collision.
    Collision,
    /// Grounding.
    Grounding,
    /// Listing, in danger of capsizing.
    Listing,
    /// Sinking.
    Sinking,
    /// Disabled and adrift.
    DisabledAdrift,
    /// Not designated.
    Undesignated,
    /// Abandoning ship.
    AbandoningShip,
    /// Piracy or armed robbery.
    Piracy,
    /// Man overboard.
    ManOverboard,
    /// Another code.
    Other,
}

/// Where the expansion of a call stands.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Expansion {
    /// The call says none follows.
    #[default]
    None,
    /// One is expected.
    Waiting,
    /// It has arrived.
    Added,
    /// It did not come.
    Missing,
}

/// A datum other than WGS 84 that a call's position is said to be in (SPEC-0109).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OtherDatum {
    /// WGS 72.
    Wgs72,
    /// Any other.
    Other,
}

/// A received call, as sent.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Call {
    /// Format specifier.
    pub format: CallFormat,
    /// Category.
    pub category: Option<CallCategory>,
    /// Nature of the distress.
    pub nature: Option<DistressNature>,
    /// The MMSI of the caller.
    pub caller: Option<u32>,
    /// The MMSI in distress.
    pub in_distress: Option<u32>,
    /// The position.
    pub position: Option<Position>,
    /// The time of day of the position, UTC: hour and minute.
    pub time: Option<(u8, u8)>,
    /// It relays another's distress.
    pub relay: bool,
    /// It acknowledges a distress.
    pub acknowledgement: bool,
    /// The vessel in distress cancelled it.
    pub cancelled: bool,
    /// Where the expansion stands.
    pub expansion: Expansion,
    /// The datum of the position, when the expansion names one that is not WGS 84. `None`: WGS 84,
    /// or none was given.
    pub datum: Option<OtherDatum>,
}
