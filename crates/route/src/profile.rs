//! Routing profiles (ADR-0021, SPEC-0194): the settings, each declared once here, the shipped
//! Standard profile, and the reading of a profile document. Pure: no I/O, never panics.

#[cfg(test)]
mod tests;

use config::Kind;
use config::Literal;
use config::document::{Document, DocumentType, Field, Record, TableField};
use engine_api::{
    BoatDimensions, CheckLimits, CloseQuarters, Margins, NightBegins, ProfileSettings,
    RoutingProfile,
};

/// The id of the shipped profile.
pub const STANDARD_ID: &str = "standard";

mod sets;

/// The furthest a passage clearance reaches: 2 NM.
const FURTHEST: f64 = 3_704.0;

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
    /// Its value at night in Standard, where that differs from the day's.
    pub night: Option<f64>,
    /// What it means.
    pub description: &'static str,
}

/// Declares every setting once: a line here and a field of [`ProfileSettings`] are all that a new
/// setting needs for documents to be read with it, checked and listed. The compiler names whichever
/// of the two is missing.
macro_rules! settings {
    ($($field:ident: $unit:literal, $min:tt ..= $max:tt, $standard:tt, $safer:ident,
       $description:literal $(, night $night:literal)?;)+) => {
        /// Every setting.
        pub const PARAMETERS: &[Parameter] = &[$(Parameter {
            name: stringify!($field),
            unit: $unit,
            min: $min,
            max: $max,
            standard: $standard,
            safer: Safer::$safer,
            night: first([$($night)?]),
            description: $description,
        }),+];

        /// The settings of Standard.
        pub const STANDARD: ProfileSettings = ProfileSettings {
            $($field: $standard,)+
            cable_margin: None,
            channel_preference: CHANNEL_PREFERENCE_STANDARD,
            turbulence_detour: TURBULENCE_STANDARD,
            traffic_rules: true,
            avoid_ship_channels: false,
            avoid_schemes: false,
            scheme_distance: SCHEME_DISTANCE_STANDARD,
        };

        /// What a profile document is made of.
        pub const DOCUMENT: DocumentType = DocumentType {
            title: "routing profile",
            fields: &[NAME, CABLE_MARGIN, CHANNEL_PREFERENCE, TURBULENCE_DETOUR, TRAFFIC_RULES, AVOID_SHIP_CHANNELS,
                AVOID_SCHEMES, SCHEME_DISTANCE, SOLVE_TIME_LIMIT, NIGHT_BEGINS, $(Field {
                name: stringify!($field),
                kind: Kind::Number { unit: $unit, min: $min, max: $max },
                required: false,
                default: Some(Literal::Number($standard)),
                description: $description,
            }),+],
            tables: &[sets::MINIMUM, sets::CLOSE_QUARTERS, TableField {
                name: NIGHT,
                fields: &[$(Field {
                    name: stringify!($field),
                    kind: Kind::Number { unit: $unit, min: $min, max: $max },
                    required: false,
                    default: None,
                    description: $description,
                }),+],
                max: 1,
                single: true,
                description: "The settings that differ at night.",
            }],
        };

        /// The values, in the order of [`PARAMETERS`].
        fn values(settings: &ProfileSettings) -> [f64; PARAMETERS.len()] {
            [$(settings.$field),+]
        }

        /// The settings at night: the safer of the day's and what the night table says, or
        /// Standard's night value where it says nothing.
        fn at_night(day: &ProfileSettings, table: Option<&Record>) -> ProfileSettings {
            ProfileSettings {
                cable_margin: day.cable_margin,
                channel_preference: day.channel_preference,
                turbulence_detour: day.turbulence_detour,
                traffic_rules: day.traffic_rules,
                avoid_ship_channels: day.avoid_ship_channels,
                avoid_schemes: day.avoid_schemes,
                scheme_distance: day.scheme_distance,
                $($field: {
                    let stated = table.and_then(|t| t.number(stringify!($field)));
                    let night = stated.or(first([$($night)?]));
                    night.map_or(day.$field, |night| safest(Safer::$safer, day.$field, night))
                }),+
            }
        }

        /// The settings of a document that was read; Standard's where it states none.
        fn stated(record: &Record) -> ProfileSettings {
            ProfileSettings {
                $($field: record.number(stringify!($field)).unwrap_or($standard),)+
                cable_margin: record.number(CABLE_MARGIN.name),
                channel_preference: record
                    .number(CHANNEL_PREFERENCE.name)
                    .unwrap_or(CHANNEL_PREFERENCE_STANDARD),
                turbulence_detour: record
                    .number(TURBULENCE_DETOUR.name)
                    .unwrap_or(TURBULENCE_STANDARD),
                traffic_rules: record.yes(TRAFFIC_RULES.name).unwrap_or(true),
                avoid_ship_channels: record.yes(AVOID_SHIP_CHANNELS.name).unwrap_or(false),
                avoid_schemes: record.yes(AVOID_SCHEMES.name).unwrap_or(false),
                scheme_distance: record
                    .number(SCHEME_DISTANCE.name)
                    .unwrap_or(SCHEME_DISTANCE_STANDARD),
            }
        }
    };
}

/// The table of the settings that differ at night.
const NIGHT: &str = "night";

/// The value of a list of none or one.
const fn first<const N: usize>(values: [f64; N]) -> Option<f64> {
    match values.first_chunk::<1>() {
        Some([value]) => Some(*value),
        None => None,
    }
}

/// The safer of two values.
fn safest(safer: Safer, one: f64, other: f64) -> f64 {
    if less(safer, one, other) { other } else { one }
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

/// The margin under a cable that charts no safe clearance (ADR-0020). Not among the settings of
/// the macro: Standard has none, and the night keeps the day's.
const CABLE_MARGIN: Field = Field {
    name: "cable_margin",
    kind: Kind::Number {
        unit: "m",
        min: 0.1,
        max: 50.0,
    },
    required: false,
    default: None,
    description: "Pass under a cable that charts no safe clearance, keeping this far below its \
                  charted one. Not stated: such a cable is in the way.",
};

/// How much longer a way may be to stay in a dredged channel (SPEC-0204), as a part of its
/// length, in Standard.
const CHANNEL_PREFERENCE_STANDARD: f64 = 1.0;

/// A preference and no margin, so not among the settings of the macro: it has no floor, and the
/// night keeps the day's.
const CHANNEL_PREFERENCE: Field = Field {
    name: "channel_preference",
    kind: Kind::Number {
        unit: "",
        min: 0.0,
        max: 1.0,
    },
    required: false,
    default: Some(Literal::Number(CHANNEL_PREFERENCE_STANDARD)),
    description: "How much longer a way may be to stay in a dredged channel, as a part of its \
                  length: 0 for no preference.",
};

const TURBULENCE_STANDARD: f64 = 1.0;

/// A preference and no margin, so not among the settings of the macro; the night keeps the day's.
const TURBULENCE_DETOUR: Field = Field {
    name: "turbulence_detour",
    kind: Kind::Number {
        unit: "",
        min: 0.0,
        max: 5.0,
    },
    required: false,
    default: Some(Literal::Number(TURBULENCE_STANDARD)),
    description: "How much longer a way may be to keep clear of charted overfalls, tide rips, \
                  eddies and breakers, as a part of the length it would run through them: 0 to \
                  say nothing of them.",
};

/// The words of `night_begins`, and what each is.
const TWILIGHTS: [(&str, NightBegins); 4] = [
    ("sunset", NightBegins::Sunset),
    ("civil", NightBegins::CivilTwilight),
    ("nautical", NightBegins::NauticalTwilight),
    ("astronomical", NightBegins::AstronomicalTwilight),
];

/// When night begins (ADR-0017). Not among the settings of the macro: it is one value for the day and
/// the night.
const NIGHT_BEGINS: Field = Field {
    name: "night_begins",
    kind: Kind::Choice(&["sunset", "civil", "nautical", "astronomical"]),
    required: false,
    default: Some(Literal::Text("sunset")),
    description: "When the night begins and ends: at sunset, or at the end of a twilight.",
};

/// Whether the traffic rules are heeded (ADR-0042). Not among the settings of the macro: it is no
/// number, and the night keeps the day's.
const TRAFFIC_RULES: Field = Field {
    name: "traffic_rules",
    kind: Kind::Bool,
    required: false,
    default: Some(Literal::Bool(true)),
    description: "Heed traffic lanes, separation zones and lines. Off, routes and checks say \
                  nothing of them.",
};

/// A choice of where to go and no margin, so not among the settings of the macro; the night keeps
/// the day's, as for the next two.
const AVOID_SHIP_CHANNELS: Field = Field {
    name: "avoid_ship_channels",
    kind: Kind::Bool,
    required: false,
    default: Some(Literal::Bool(false)),
    description: "Keep out of fairways where there is water enough outside them.",
};

const AVOID_SCHEMES: Field = Field {
    name: "avoid_schemes",
    kind: Kind::Bool,
    required: false,
    default: Some(Literal::Bool(false)),
    description: "Keep clear of traffic schemes where there is a way round.",
};

/// The distance from a scheme that is avoided, in Standard, in metres.
const SCHEME_DISTANCE_STANDARD: f64 = 200.0;

const SCHEME_DISTANCE: Field = Field {
    name: "scheme_distance",
    kind: Kind::Number {
        unit: "m",
        min: 1.0,
        max: FURTHEST,
    },
    required: false,
    default: Some(Literal::Number(SCHEME_DISTANCE_STANDARD)),
    description: "How far to keep from a traffic scheme that is avoided.",
};

/// The longest a solve may take (ADR-0020). Not among the settings of the macro: it says nothing of
/// the boat's safety, and is the same day and night.
const SOLVE_TIME_LIMIT: Field = Field {
    name: "solve_time_limit",
    kind: Kind::Number {
        unit: "s",
        min: 1.0,
        max: USUAL_SECONDS,
    },
    required: false,
    default: Some(Literal::Number(USUAL_SECONDS)),
    description: "The longest a route may be searched for.",
};

/// Standard's time limit, and the longest a profile may state (SPEC-0206): a backstop, long so
/// that it does not get in the way.
const USUAL_SECONDS: f64 = 600.0;

/// The least, the greatest and the usual lane angle: 5°, 45° and 30°.
const LEAST_ANGLE: f64 = 5_f64.to_radians();
const MOST_ANGLE: f64 = std::f64::consts::FRAC_PI_4;
const USUAL_ANGLE: f64 = std::f64::consts::FRAC_PI_6;

settings! {
    under_keel: "m", 0.1..=50.0, 0.5, Larger, "The clearance under the keel.";
    overhead: "m", 0.1..=50.0, 1.0, Larger, "The clearance above the mast.";
    land: "m", 1.0..=FURTHEST, 50.0, Larger, "The clearance from land and coastline.";
    dangers: "m", 1.0..=FURTHEST, 50.0, Larger,
        "The clearance from shoals, dangers and unsurveyed water.";
    lit_marks: "m", 1.0..=FURTHEST, 20.0, Larger, "The clearance from marks with a light.";
    unlit_marks: "m", 1.0..=FURTHEST, 30.0, Larger, "The clearance from marks without a light.",
        night 50.0;
    structures: "m", 1.0..=FURTHEST, 20.0, Larger, "The clearance from structures in the water.";
    zone_margin: "m", 50.0..=500.0, 500.0, Larger,
        "The margin of position of zones of confidence C, D and U.";
    course_mark: "m", 1.0..=1852.0, 100.0, Larger,
        "The least distance from a position of a race course that is rounded or passed between.";
    lane_angle: "rad", LEAST_ANGLE..=MOST_ANGLE, USUAL_ANGLE, Smaller,
        "How far off a traffic lane's direction, or off square to it, a course is not noted.";
}

/// Whether `value` is less safe than `than`.
fn less(safer: Safer, value: f64, than: f64) -> bool {
    match safer {
        Safer::Larger => value < than,
        Safer::Smaller => value > than,
    }
}

/// The names of the settings that are less safe than those of Standard, by day and at night.
/// A setting that is the same day and night is named once.
fn less_safe(day: &ProfileSettings, night: &ProfileSettings) -> Vec<String> {
    let standard_night = at_night(&STANDARD, None);
    let each = || PARAMETERS.iter().zip(values(day)).zip(values(night));
    let by_day = each()
        .filter(|((p, day), _)| less(p.safer, *day, p.standard))
        .map(|((p, _), _)| p.name.to_owned());
    let by_night = each()
        .zip(values(&standard_night))
        .filter(|(((p, day), night), usual)| {
            less(p.safer, *night, *usual) && !(night == day && less(p.safer, *day, p.standard))
        })
        .map(|(((p, _), _), _)| format!("{NIGHT}.{}", p.name));
    // Standard passes no cable on a clearance that is not a safe one.
    let cables = day.cable_margin.map(|_| CABLE_MARGIN.name.to_owned());
    let traffic = (!day.traffic_rules).then(|| TRAFFIC_RULES.name.to_owned());
    let turbulence = (day.turbulence_detour <= 0.0).then(|| TURBULENCE_DETOUR.name.to_owned());
    by_day
        .chain(cables)
        .chain(traffic)
        .chain(turbulence)
        .chain(by_night)
        .collect()
}

/// A profile of these settings.
fn profile(
    id: &str,
    name: &str,
    day: ProfileSettings,
    table: Option<&Record>,
    minimum: Margins,
    close_quarters: CloseQuarters,
    solve_time_limit: f64,
) -> RoutingProfile {
    let night = at_night(&day, table);
    let mut less_safe = less_safe(&day, &night);
    less_safe.extend(sets::less_safe(&minimum, &close_quarters));
    RoutingProfile {
        id: id.to_owned(),
        name: name.to_owned(),
        less_safe,
        settings: day,
        night,
        night_begins: NightBegins::Sunset,
        minimum,
        close_quarters,
        solve_time_limit,
    }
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
    profile(
        STANDARD_ID,
        "Standard",
        STANDARD,
        None,
        sets::STANDARD_MINIMUM,
        sets::STANDARD_CLOSE_QUARTERS,
        USUAL_SECONDS,
    )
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
    let document: Document = DOCUMENT.parse(text)?;
    let fields = &document.fields;
    let day = stated(fields);
    let minimum = sets::minimum(&day, document.table(sets::MINIMUM.name).first())?;
    let mut read = profile(
        id,
        fields.text(NAME.name).unwrap_or_default(),
        day,
        document.table(NIGHT).first(),
        minimum,
        sets::close_quarters(document.table(sets::CLOSE_QUARTERS.name).first()),
        fields
            .number(SOLVE_TIME_LIMIT.name)
            .unwrap_or(USUAL_SECONDS),
    );
    let twilight = TWILIGHTS
        .iter()
        .find(|(word, _)| fields.text(NIGHT_BEGINS.name) == Some(word));
    read.night_begins = twilight.map_or_else(NightBegins::default, |(_, begins)| *begins);
    // A later night is a shorter one.
    if read.night_begins != NightBegins::Sunset {
        read.less_safe.push(NIGHT_BEGINS.name.to_owned());
    }
    Ok(read)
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
        zone_margin,
        lane_angle,
        cable_margin,
        channel_preference: _,
        course_mark: _,
        turbulence_detour,
        traffic_rules,
        avoid_ship_channels,
        avoid_schemes,
        scheme_distance,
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
        zone_margin,
        lane_angle,
        cable_margin,
        traffic_rules,
        avoid_ship_channels,
        scheme_distance: avoid_schemes.then_some(scheme_distance),
        turbulence_detour,
    }
}
