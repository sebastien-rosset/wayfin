//! The sets of margins other than the wanted passage one (ADR-0020, SPEC-0203): the minimum on
//! passage and close quarters.

use config::Kind;
use config::Literal;
use config::document::{Field, Record, TableField};
use engine_api::{CloseQuarters, Margins, ProfileSettings};

use super::FURTHEST;

/// What Standard never passes on passage.
pub(super) const STANDARD_MINIMUM: Margins = Margins {
    under_keel: 0.3,
    land: 25.0,
    dangers: 25.0,
    lit_marks: 10.0,
    unlit_marks: 15.0,
    structures: 10.0,
    zone_margin: 50.0,
};

/// What Standard leaves and arrives with.
pub(super) const STANDARD_CLOSE_QUARTERS: CloseQuarters = CloseQuarters {
    margins: Margins {
        under_keel: 0.2,
        land: 0.5,
        dangers: 0.5,
        lit_marks: 0.5,
        unlit_marks: 0.5,
        structures: 0.5,
        zone_margin: 0.0,
    },
    length: 1_000.0,
};

/// A number of metres that a table may state.
const fn metres(name: &'static str, min: f64, max: f64, description: &'static str) -> Field {
    Field {
        name,
        kind: Kind::Number {
            unit: "m",
            min,
            max,
        },
        required: false,
        default: None::<Literal>,
        description,
    }
}

const UNDER_KEEL: &str = "The clearance under the keel.";
const LAND: &str = "The clearance from land and coastline.";
const DANGERS: &str = "The clearance from shoals, dangers and unsurveyed water.";
const LIT_MARKS: &str = "The clearance from marks with a light.";
const UNLIT_MARKS: &str = "The clearance from marks without a light.";
const STRUCTURES: &str = "The clearance from structures in the water.";
const ZONE_MARGIN: &str = "The margin of position of zones of confidence C, D and U.";

/// The table of what is never passed on passage.
pub(super) const MINIMUM: TableField = TableField {
    name: "minimum",
    fields: &[
        metres("under_keel", 0.1, 50.0, UNDER_KEEL),
        metres("land", 1.0, FURTHEST, LAND),
        metres("dangers", 1.0, FURTHEST, DANGERS),
        metres("lit_marks", 1.0, FURTHEST, LIT_MARKS),
        metres("unlit_marks", 1.0, FURTHEST, UNLIT_MARKS),
        metres("structures", 1.0, FURTHEST, STRUCTURES),
        metres("zone_margin", 50.0, 500.0, ZONE_MARGIN),
    ],
    max: 1,
    single: true,
    description: "On passage, what is never passed; the settings above are what is wanted.",
};

/// The table of close quarters.
pub(super) const CLOSE_QUARTERS: TableField = TableField {
    name: "close_quarters",
    fields: &[
        metres("under_keel", 0.1, 50.0, UNDER_KEEL),
        metres("land", 0.0, FURTHEST, LAND),
        metres("dangers", 0.0, FURTHEST, DANGERS),
        metres("lit_marks", 0.0, FURTHEST, LIT_MARKS),
        metres("unlit_marks", 0.0, FURTHEST, UNLIT_MARKS),
        metres("structures", 0.0, FURTHEST, STRUCTURES),
        metres("zone_margin", 0.0, 500.0, ZONE_MARGIN),
        metres(
            "length",
            50.0,
            5_000.0,
            "The longest way out of a berth or into one.",
        ),
    ],
    max: 1,
    single: true,
    description: "What applies when leaving and arriving.",
};

/// The margins by name, in the order of the tables.
fn values(margins: &Margins) -> [(&'static str, f64); 7] {
    // Every margin is named, so that a new one cannot be left out.
    let Margins {
        under_keel,
        land,
        dangers,
        lit_marks,
        unlit_marks,
        structures,
        zone_margin,
    } = *margins;
    [
        ("under_keel", under_keel),
        ("land", land),
        ("dangers", dangers),
        ("lit_marks", lit_marks),
        ("unlit_marks", unlit_marks),
        ("structures", structures),
        ("zone_margin", zone_margin),
    ]
}

/// What the table states, and `otherwise` gives the rest by name.
fn stated(table: Option<&Record>, otherwise: impl Fn(&str) -> f64) -> Margins {
    let of = |name| {
        table
            .and_then(|t| t.number(name))
            .unwrap_or_else(|| otherwise(name))
    };
    Margins {
        under_keel: of("under_keel"),
        land: of("land"),
        dangers: of("dangers"),
        lit_marks: of("lit_marks"),
        unlit_marks: of("unlit_marks"),
        structures: of("structures"),
        zone_margin: of("zone_margin"),
    }
}

/// The value of a name; every name asked for is one of [`values`].
fn named(margins: &Margins, name: &str) -> f64 {
    values(margins)
        .into_iter()
        .find_map(|(n, value)| (n == name).then_some(value))
        .unwrap_or_default()
}

/// The minima of a profile of these wanted values: what the table states, and otherwise
/// Standard's, no more than wanted.
///
/// # Errors
///
/// Each minimum above its wanted value.
pub(super) fn minimum(
    wanted: &ProfileSettings,
    table: Option<&Record>,
) -> Result<Margins, Vec<String>> {
    let wanted = Margins {
        under_keel: wanted.under_keel,
        land: wanted.land,
        dangers: wanted.dangers,
        lit_marks: wanted.lit_marks,
        unlit_marks: wanted.unlit_marks,
        structures: wanted.structures,
        zone_margin: wanted.zone_margin,
    };
    let minimum = stated(table, |name| {
        named(&STANDARD_MINIMUM, name).min(named(&wanted, name))
    });
    let above: Vec<String> = values(&minimum)
        .into_iter()
        .zip(values(&wanted))
        .filter(|((_, least), (_, wanted))| least > wanted)
        .map(|((name, _), (_, wanted))| {
            format!(
                "{}.{name}: above the wanted value, {wanted} m",
                MINIMUM.name
            )
        })
        .collect();
    if above.is_empty() {
        Ok(minimum)
    } else {
        Err(above)
    }
}

/// The close quarters that the table states; Standard's where it says nothing.
pub(super) fn close_quarters(table: Option<&Record>) -> CloseQuarters {
    let usual = STANDARD_CLOSE_QUARTERS;
    CloseQuarters {
        margins: stated(table, |name| named(&usual.margins, name)),
        length: table
            .and_then(|t| t.number("length"))
            .unwrap_or(usual.length),
    }
}

/// The names of what is less safe than in Standard, each with its set.
pub(super) fn less_safe(minimum: &Margins, close: &CloseQuarters) -> Vec<String> {
    let below = |set: &'static str, margins: &Margins, usual: &Margins| {
        values(margins)
            .into_iter()
            .zip(values(usual))
            .filter(|((_, value), (_, usual))| value < usual)
            .map(move |((name, _), _)| format!("{set}.{name}"))
            .collect::<Vec<_>>()
    };
    let mut names = below(MINIMUM.name, minimum, &STANDARD_MINIMUM);
    let usual = STANDARD_CLOSE_QUARTERS;
    names.extend(below(CLOSE_QUARTERS.name, &close.margins, &usual.margins));
    // A shorter way under tight margins is the safer one.
    if close.length > usual.length {
        names.push(format!("{}.length", CLOSE_QUARTERS.name));
    }
    names
}
