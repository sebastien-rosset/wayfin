//! The settings that the store and the targets use (SPEC-0076).

use config::{Applies, Definition, Kind, Literal};

use engine_api::DistressBeacon;

/// The key of the own MMSI.
pub const OWN_MMSI: &str = "vessel.mmsi";

/// The key of the distance from the bow to the GNSS antenna.
pub const GNSS_FROM_BOW: &str = "vessel.gnss_from_bow";

/// The key of how near a point counts as arrived, where the leg says none.
pub const ARRIVAL_RADIUS: &str = "navigation.arrival_radius";

/// The key of whether the variation is taken from the model or from an instrument first.
pub const VARIATION_SOURCE: &str = "navigation.variation_source";

/// The key of the closest pass that is no danger.
pub const ALARM_CPA: &str = "alarm.cpa";

/// The key of how far ahead in time a close pass matters.
pub const ALARM_TCPA: &str = "alarm.tcpa";

/// The key of the range within which a silent target is told.
pub const ALARM_LOST_RANGE: &str = "alarm.lost_range";

/// The key of how long a silence lasts.
pub const ALARM_SILENCE: &str = "alarm.silence";

/// The key of how long a warning waits to be acknowledged before it is an alarm.
pub const ALARM_ESCALATION: &str = "alarm.escalation";

/// The key of the radius of the guard zone.
pub const ALARM_GUARD_RADIUS: &str = "alarm.guard_radius";

/// The key of which time zone screens show times in (SPEC-0155).
pub const DISPLAY_TIME_ZONE: &str = "display.time_zone";

/// The key of the offset of `display.time_zone = "fixed"`, in minutes ahead of UTC.
pub const DISPLAY_TIME_OFFSET: &str = "display.time_offset";

/// The key of the seconds between the points of the current track (SPEC-0166).
pub const TRACK_INTERVAL: &str = "track.interval";

/// The seconds between the points of the current track when the settings say none.
pub const DEFAULT_TRACK_INTERVAL: i64 = 30;

/// The key of the most bytes that the file of kept values takes (SPEC-0167).
pub const VALUES_LIMIT: &str = "values.limit";

/// The bytes of that file when the settings say none.
pub const DEFAULT_VALUES_LIMIT: i64 = 1_000_000_000;

/// The key of the boat's draft, named as Signal K names it (SPEC-0194).
pub const DESIGN_DRAFT: &str = "design.draft";

/// The key of the boat's height above the water, Signal K's `design.airHeight`.
pub const DESIGN_AIR_HEIGHT: &str = "design.air_height";

/// The key of the boat's width.
pub const DESIGN_BEAM: &str = "design.beam";

/// The key of the boat's length.
pub const DESIGN_LENGTH: &str = "design.length";

/// The greatest height above the water of a boat, in metres.
pub const MAX_AIR_DRAFT: f64 = 100.0;

/// The greatest width of a boat, in metres.
pub const MAX_BEAM: f64 = 40.0;

/// The greatest draft of a boat, in metres.
pub const MAX_DRAFT: f64 = 30.0;

/// The definitions of this crate.
pub const DEFINITIONS: &[Definition] = &[
    Definition {
        key: ALARM_CPA,
        kind: Kind::Number {
            unit: "m",
            min: 50.0,
            max: 18_520.0,
        },
        default: Some(Literal::Number(926.0)),
        applies: Applies::AtOnce,
        description: "A vessel that will pass closer than this is an alarm.",
    },
    Definition {
        key: ALARM_ESCALATION,
        kind: Kind::Number {
            unit: "s",
            min: 60.0,
            max: 300.0,
        },
        default: Some(Literal::Number(300.0)),
        applies: Applies::AtOnce,
        description: "A warning that nobody acknowledges for this long is an alarm.",
    },
    Definition {
        key: ALARM_GUARD_RADIUS,
        kind: Kind::Number {
            unit: "m",
            min: 50.0,
            max: 18_520.0,
        },
        default: None,
        applies: Applies::AtOnce,
        description: "A target closer than this is a warning. With no value there is no guard zone.",
    },
    Definition {
        key: ALARM_LOST_RANGE,
        kind: Kind::Number {
            unit: "m",
            min: 500.0,
            max: 100_000.0,
        },
        default: Some(Literal::Number(3704.0)),
        applies: Applies::AtOnce,
        description: "A vessel under way closer than this is missed when it is no longer heard.",
    },
    Definition {
        key: ALARM_SILENCE,
        kind: Kind::Number {
            unit: "s",
            min: 10.0,
            max: 120.0,
        },
        default: Some(Literal::Number(30.0)),
        applies: Applies::AtOnce,
        description: "How long a silenced alert stays quiet.",
    },
    Definition {
        key: ALARM_TCPA,
        kind: Kind::Number {
            unit: "s",
            min: 60.0,
            max: 3600.0,
        },
        default: Some(Literal::Number(900.0)),
        applies: Applies::AtOnce,
        description: "How far ahead a close pass is an alarm.",
    },
    Definition {
        key: DESIGN_AIR_HEIGHT,
        kind: Kind::Number {
            unit: "m",
            min: 0.1,
            max: MAX_AIR_DRAFT,
        },
        default: None,
        applies: Applies::AtOnce,
        description: "The boat's height above the water.",
    },
    Definition {
        key: DESIGN_BEAM,
        kind: Kind::Number {
            unit: "m",
            min: 0.1,
            max: MAX_BEAM,
        },
        default: None,
        applies: Applies::AtOnce,
        description: "The boat's width.",
    },
    Definition {
        key: DESIGN_DRAFT,
        kind: Kind::Number {
            unit: "m",
            min: 0.1,
            max: MAX_DRAFT,
        },
        default: None,
        applies: Applies::AtOnce,
        description: "The boat's draft.",
    },
    Definition {
        key: DESIGN_LENGTH,
        kind: Kind::Number {
            unit: "m",
            min: 0.1,
            max: 500.0,
        },
        default: None,
        applies: Applies::AtOnce,
        description: "The boat's length overall.",
    },
    Definition {
        key: DISPLAY_TIME_OFFSET,
        kind: Kind::Integer {
            min: -720,
            max: 840,
        },
        default: Some(Literal::Integer(0)),
        applies: Applies::AtOnce,
        description: "Minutes ahead of UTC of the fixed time zone.",
    },
    Definition {
        key: DISPLAY_TIME_ZONE,
        kind: Kind::Choice(&["computer", "utc", "arrival", "position", "fixed"]),
        default: Some(Literal::Text("computer")),
        applies: Applies::AtOnce,
        description: "Which time zone screens show times in.",
    },
    Definition {
        key: ARRIVAL_RADIUS,
        kind: Kind::Number {
            unit: "m",
            min: 10.0,
            max: 2_000.0,
        },
        default: Some(Literal::Number(
            crate::active_course::DEFAULT_ARRIVAL_RADIUS,
        )),
        applies: Applies::AfterRestart,
        description: "How near a point of the course counts as arrived, where its leg says nothing.",
    },
    Definition {
        key: GNSS_FROM_BOW,
        kind: Kind::Number {
            unit: "m",
            min: 0.0,
            max: 100.0,
        },
        default: None,
        applies: Applies::AtOnce,
        description: "How far the GNSS antenna is behind the bow. An anchor watch puts the anchor that far ahead.",
    },
    Definition {
        key: TRACK_INTERVAL,
        kind: Kind::Integer { min: 1, max: 3600 },
        default: Some(Literal::Integer(DEFAULT_TRACK_INTERVAL)),
        applies: Applies::AfterRestart,
        description: "Seconds between the points of the current track.",
    },
    Definition {
        key: VALUES_LIMIT,
        kind: Kind::Integer {
            min: 10_000_000,
            max: 1_000_000_000_000,
        },
        default: Some(Literal::Integer(DEFAULT_VALUES_LIMIT)),
        applies: Applies::AfterRestart,
        description: "The most bytes the kept values take; the oldest go first.",
    },
    Definition {
        key: VARIATION_SOURCE,
        kind: Kind::Choice(&["model", "instruments"]),
        default: Some(Literal::Text("model")),
        applies: Applies::AfterRestart,
        description: "Whether the magnetic variation of the built-in model or of an instrument is used when there are both.",
    },
    Definition {
        key: OWN_MMSI,
        kind: Kind::Text {
            pattern: "^(?!000000000)(?!97[024])[0-9]{9}$",
            check: |text| mmsi(text).is_some(),
        },
        default: None,
        applies: Applies::AtOnce,
        description: "The MMSI of the own vessel. Without it, what the transponder says is used.",
    },
];

/// The MMSI of a vessel in a text: nine digits, not all zero, and not of a distress beacon.
pub fn mmsi(text: &str) -> Option<u32> {
    if text.len() != 9 || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let number = text.parse().ok()?;
    (number != 0 && DistressBeacon::of(number).is_none()).then_some(number)
}

#[cfg(test)]
mod tests;
