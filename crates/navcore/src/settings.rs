//! The settings that the store and the targets use (SPEC-0076).

use config::{Applies, Definition, Kind};

use engine_api::DistressBeacon;

/// The key of the own MMSI.
pub const OWN_MMSI: &str = "vessel.mmsi";

/// The key of the distance from the bow to the GNSS antenna.
pub const GNSS_FROM_BOW: &str = "vessel.gnss_from_bow";

/// The definitions of this crate.
pub const DEFINITIONS: &[Definition] = &[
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
