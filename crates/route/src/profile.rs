//! Routing profiles (ADR-0021, SPEC-0194): the settings, each declared once here, the shipped
//! Standard profile, and the reading of a profile document. Pure: no I/O, never panics.

#[cfg(test)]
mod tests;

use crate::settings::{
    CABLE_MARGIN, CHANNEL_PREFERENCE, COURSE_MARK, DANGERS, LAND, LANE_ANGLE, LIT_MARKS, OVERHEAD,
    SCHEME_DISTANCE, SOLVE_TIME_LIMIT, STRUCTURES, TURBULENCE_DETOUR, UNDER_KEEL, UNLIT_MARKS,
    ZONE_MARGIN,
};
use config::Kind;
use config::Literal;
use config::document::{Document, DocumentType, Field, Record, TableField};
use config::reference::Doc;
use engine_api::{
    BoatDimensions, CheckLimits, CloseQuarters, Margins, NightBegins, ProfileSettings,
    RoutingProfile,
};

/// The id of the shipped profile.
pub const STANDARD_ID: &str = "standard";

mod sets;

pub use crate::settings::{Parameter, Safer};

/// Declares the margins that may differ at night: a line here, a [`Parameter`] in
/// [`crate::settings`] and a field of [`ProfileSettings`] are all that a new one needs for documents
/// to be read with it, checked and listed. The compiler names whichever is missing.
macro_rules! margins {
    ($($field:ident: $number:ident;)+) => {
        /// Every margin that may differ at night.
        pub const PARAMETERS: &[Parameter] = &[$($number),+];

        /// The settings of Standard.
        pub const STANDARD: ProfileSettings = ProfileSettings {
            $($field: $number.usual(),)+
            cable_margin: CABLE_MARGIN.standard,
            channel_preference: CHANNEL_PREFERENCE.usual(),
            turbulence_detour: TURBULENCE_DETOUR.usual(),
            traffic_rules: TRAFFIC_RULES_STANDARD,
            avoid_ship_channels: AVOID_SHIP_CHANNELS_STANDARD,
            avoid_schemes: AVOID_SCHEMES_STANDARD,
            scheme_distance: SCHEME_DISTANCE.usual(),
        };

        /// What a profile document is made of.
        pub const DOCUMENT: DocumentType = DocumentType {
            title: "routing profile",
            fields: &[
                NAME,
                CABLE_MARGIN.field(),
                CHANNEL_PREFERENCE.field(),
                TURBULENCE_DETOUR.field(),
                TRAFFIC_RULES,
                AVOID_SHIP_CHANNELS,
                AVOID_SCHEMES,
                SCHEME_DISTANCE.field(),
                SOLVE_TIME_LIMIT.field(),
                NIGHT_BEGINS,
                $($number.field()),+
            ],
            tables: &[sets::MINIMUM, sets::CLOSE_QUARTERS, TableField {
                name: NIGHT,
                fields: &[$($number.night_field()),+],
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
                    let stated = table.and_then(|t| t.number($number.name));
                    let night = stated.or($number.night);
                    night.map_or(day.$field, |night| safest($number.safer, day.$field, night))
                }),+
            }
        }

        /// The settings of a document that was read; Standard's where it states none.
        fn stated(record: &Record) -> ProfileSettings {
            ProfileSettings {
                $($field: record.number($number.name).unwrap_or($number.usual()),)+
                cable_margin: record.number(CABLE_MARGIN.name),
                channel_preference: record
                    .number(CHANNEL_PREFERENCE.name)
                    .unwrap_or(CHANNEL_PREFERENCE.usual()),
                turbulence_detour: record
                    .number(TURBULENCE_DETOUR.name)
                    .unwrap_or(TURBULENCE_DETOUR.usual()),
                traffic_rules: record
                    .yes(TRAFFIC_RULES.name)
                    .unwrap_or(TRAFFIC_RULES_STANDARD),
                avoid_ship_channels: record
                    .yes(AVOID_SHIP_CHANNELS.name)
                    .unwrap_or(AVOID_SHIP_CHANNELS_STANDARD),
                avoid_schemes: record
                    .yes(AVOID_SCHEMES.name)
                    .unwrap_or(AVOID_SCHEMES_STANDARD),
                scheme_distance: record
                    .number(SCHEME_DISTANCE.name)
                    .unwrap_or(SCHEME_DISTANCE.usual()),
            }
        }
    };
}

/// The table of the settings that differ at night.
const NIGHT: &str = "night";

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
    doc: Doc::new(
        "profile",
        "Shown for the profile, and needed. It changes nothing in a route.",
    ),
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
    doc: Doc::new(
        "night",
        "Decides when the settings of the night table and Standard's night values apply. A later twilight makes the night shorter.",
    ),
};

const TRAFFIC_RULES_STANDARD: bool = true;

/// Whether the traffic rules are heeded (ADR-0042). Not among the settings of the macro: it is no
/// number, and the night keeps the day's.
const TRAFFIC_RULES: Field = Field {
    name: "traffic_rules",
    kind: Kind::Bool,
    required: false,
    default: Some(Literal::Bool(TRAFFIC_RULES_STANDARD)),
    description: "Heed traffic lanes, separation zones and lines. Off, routes and checks say \
                  nothing of them.",
    doc: Doc::new(
        "traffic",
        "On, routes follow traffic lanes and keep out of separation zones, and checks note what breaks the rules. Off is less safe than Standard.",
    ),
};

const AVOID_SHIP_CHANNELS_STANDARD: bool = false;

/// A choice of where to go and no margin, so not among the settings of the macro; the night keeps
/// the day's, as for the next two.
const AVOID_SHIP_CHANNELS: Field = Field {
    name: "avoid_ship_channels",
    kind: Kind::Bool,
    required: false,
    default: Some(Literal::Bool(AVOID_SHIP_CHANNELS_STANDARD)),
    description: "Keep out of fairways where there is water enough outside them.",
    doc: Doc::new(
        "preferences",
        "On, a route stays out of fairways where the water outside is deep enough, to keep clear of ships.",
    ),
};

const AVOID_SCHEMES_STANDARD: bool = false;

const AVOID_SCHEMES: Field = Field {
    name: "avoid_schemes",
    kind: Kind::Bool,
    required: false,
    default: Some(Literal::Bool(AVOID_SCHEMES_STANDARD)),
    description: "Keep clear of traffic schemes where there is a way round.",
    doc: Doc::new(
        "traffic",
        "On, a route goes round traffic separation schemes where it can, at scheme_distance. A route check notes nearness to one only when traffic_rules is also on.",
    ),
};

margins! {
    under_keel: UNDER_KEEL;
    overhead: OVERHEAD;
    land: LAND;
    dangers: DANGERS;
    lit_marks: LIT_MARKS;
    unlit_marks: UNLIT_MARKS;
    structures: STRUCTURES;
    zone_margin: ZONE_MARGIN;
    course_mark: COURSE_MARK;
    lane_angle: LANE_ANGLE;
}

/// Whether `value` is less safe than `than`.
fn less(safer: Safer, value: f64, than: f64) -> bool {
    match safer {
        Safer::Larger => value < than,
        Safer::Smaller => value > than,
        Safer::Neither => false,
    }
}

/// The names of the settings that are less safe than those of Standard, by day and at night.
/// A setting that is the same day and night is named once.
fn less_safe(day: &ProfileSettings, night: &ProfileSettings) -> Vec<String> {
    let standard_night = at_night(&STANDARD, None);
    let each = || PARAMETERS.iter().zip(values(day)).zip(values(night));
    let by_day = each()
        .filter(|((p, day), _)| less(p.safer, *day, p.usual()))
        .map(|((p, _), _)| p.name.to_owned());
    let by_night = each()
        .zip(values(&standard_night))
        .filter(|(((p, day), night), usual)| {
            less(p.safer, *night, *usual) && !(night == day && less(p.safer, *day, p.usual()))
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
        SOLVE_TIME_LIMIT.usual(),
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
            .unwrap_or(SOLVE_TIME_LIMIT.usual()),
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
