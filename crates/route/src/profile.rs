//! Routing profiles (ADR-0021, SPEC-0194): the settings, each declared once here, the shipped
//! Standard profile, and the reading of a profile document. Pure: no I/O, never panics.

#[cfg(test)]
mod tests;

use config::Kind;
use config::Literal;
use config::document::{DocumentType, Field, Record};
use engine_api::{BoatDimensions, CheckLimits, ProfileSettings, RoutingProfile};

/// The id of the shipped profile.
pub const STANDARD_ID: &str = "standard";

/// Which way a setting is safer (ADR-0017). The limit on the unsafe side is its floor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Safer {
    /// More of it is safer, as of a clearance.
    Larger,
    /// Less of it is safer, as of the most wind.
    Smaller,
}

/// One setting of a profile.
#[derive(Debug, Clone, Copy)]
pub struct Parameter {
    /// Its name in a document.
    pub name: &'static str,
    /// Its SI unit.
    pub unit: &'static str,
    /// The least.
    pub min: f64,
    /// The greatest.
    pub max: f64,
    /// Its value in Standard, and where a document does not state it.
    pub standard: f64,
    /// Which way is safer.
    pub safer: Safer,
    /// What it means.
    pub description: &'static str,
}

/// Declares every setting once: a line here and a field of [`ProfileSettings`] are all that a new
/// setting needs for documents to be read with it, checked and listed. The compiler names whichever
/// of the two is missing.
macro_rules! settings {
    ($($field:ident: $unit:literal, $min:literal ..= $max:literal, $standard:literal, $safer:ident,
       $description:literal;)+) => {
        /// Every setting.
        pub const PARAMETERS: &[Parameter] = &[$(Parameter {
            name: stringify!($field),
            unit: $unit,
            min: $min,
            max: $max,
            standard: $standard,
            safer: Safer::$safer,
            description: $description,
        }),+];

        /// The settings of Standard.
        pub const STANDARD: ProfileSettings = ProfileSettings { $($field: $standard),+ };

        /// What a profile document is made of.
        pub const DOCUMENT: DocumentType = DocumentType {
            title: "routing profile",
            fields: &[NAME, $(Field {
                name: stringify!($field),
                kind: Kind::Number { unit: $unit, min: $min, max: $max },
                required: false,
                default: Some(Literal::Number($standard)),
                description: $description,
            }),+],
            tables: &[],
        };

        /// The values, in the order of [`PARAMETERS`].
        fn values(settings: &ProfileSettings) -> [f64; PARAMETERS.len()] {
            [$(settings.$field),+]
        }

        /// The settings of a document that was read; Standard's where it states none.
        fn stated(record: &Record) -> ProfileSettings {
            ProfileSettings {
                $($field: record.number(stringify!($field)).unwrap_or($standard)),+
            }
        }
    };
}

/// The name that the crew calls a profile by.
const NAME: Field = Field {
    name: "name",
    kind: Kind::Text {
        pattern: "^.{1,64}$",
        check: |text| (1..=64).contains(&text.chars().count()),
    },
    required: true,
    default: None,
    description: "What the crew calls the profile.",
};

settings! {
    under_keel: "m", 0.1..=50.0, 0.5, Larger, "The clearance under the keel.";
    overhead: "m", 0.1..=50.0, 1.0, Larger, "The clearance above the mast.";
    land: "m", 1.0..=1000.0, 50.0, Larger, "The clearance from land and coastline.";
    dangers: "m", 1.0..=1000.0, 50.0, Larger,
        "The clearance from shoals, dangers and unsurveyed water.";
    lit_marks: "m", 1.0..=1000.0, 20.0, Larger, "The clearance from marks with a light.";
    unlit_marks: "m", 1.0..=1000.0, 30.0, Larger, "The clearance from marks without a light.";
    structures: "m", 1.0..=1000.0, 20.0, Larger, "The clearance from structures in the water.";
}

/// Whether `value` is less safe than `than`.
fn less(safer: Safer, value: f64, than: f64) -> bool {
    match safer {
        Safer::Larger => value < than,
        Safer::Smaller => value > than,
    }
}

/// The names of the settings that are less safe than those of Standard.
fn less_safe(settings: &ProfileSettings) -> Vec<String> {
    PARAMETERS
        .iter()
        .zip(values(settings))
        .filter(|(parameter, value)| less(parameter.safer, *value, parameter.standard))
        .map(|(parameter, _)| parameter.name.to_owned())
        .collect()
}

/// Whether a text is the id of a profile: 1 to 64 letters, digits, `-` and `_`. Such a text names a
/// file of the folder of profiles and nothing outside it.
#[must_use]
pub fn is_id(text: &str) -> bool {
    (1..=64).contains(&text.len())
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// The shipped profile.
#[must_use]
pub fn standard() -> RoutingProfile {
    RoutingProfile {
        id: STANDARD_ID.to_owned(),
        name: "Standard".to_owned(),
        settings: STANDARD,
        less_safe: Vec::new(),
    }
}

/// The profile that the document of this id describes, or everything that is wrong with it.
///
/// # Errors
///
/// Each fault, as `field: why`.
pub fn read(id: &str, text: &str) -> Result<RoutingProfile, Vec<String>> {
    if !is_id(id) {
        let why = "the id is 1 to 64 letters, digits, - and _";
        return Err(vec![why.to_owned()]);
    }
    if id == STANDARD_ID {
        let why = "the shipped profile is not edited: copy it under another name";
        return Err(vec![why.to_owned()]);
    }
    let fields = DOCUMENT.parse(text)?.fields;
    let settings = stated(&fields);
    Ok(RoutingProfile {
        id: id.to_owned(),
        name: fields.text(NAME.name).unwrap_or_default().to_owned(),
        less_safe: less_safe(&settings),
        settings,
    })
}

/// The limits of a route check: the boat's dimensions and the profile's margins.
#[must_use]
pub fn limits(boat: &BoatDimensions, settings: &ProfileSettings) -> CheckLimits {
    // Every setting is named, so that one that is declared cannot be left out of the check.
    let ProfileSettings {
        under_keel,
        overhead,
        land,
        dangers,
        lit_marks,
        unlit_marks,
        structures,
    } = *settings;
    CheckLimits {
        draft: boat.draft,
        under_keel,
        air_draft: boat.air_draft,
        overhead,
        beam: boat.beam,
        land,
        dangers,
        lit_marks,
        unlit_marks,
        structures,
    }
}
