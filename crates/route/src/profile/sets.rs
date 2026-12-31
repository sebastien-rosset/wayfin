//! The sets of margins other than the wanted passage one (ADR-0020, SPEC-0203): the minimum on
//! passage and close quarters.

use config::document::{Record, TableField};
use engine_api::{CloseQuarters, Margins, ProfileSettings};

use crate::settings::{
    CLOSE_QUARTERS_LENGTH, DANGERS, LAND, LIT_MARKS, STRUCTURES, UNDER_KEEL, UNLIT_MARKS,
    ZONE_MARGIN,
};

/// What Standard never passes on passage.
pub(super) const STANDARD_MINIMUM: Margins = Margins {
    under_keel: UNDER_KEEL.least(),
    land: LAND.least(),
    dangers: DANGERS.least(),
    lit_marks: LIT_MARKS.least(),
    unlit_marks: UNLIT_MARKS.least(),
    structures: STRUCTURES.least(),
    zone_margin: ZONE_MARGIN.least(),
};

/// What Standard leaves and arrives with.
pub(super) const STANDARD_CLOSE_QUARTERS: CloseQuarters = CloseQuarters {
    margins: Margins {
        under_keel: UNDER_KEEL.close(),
        land: LAND.close(),
        dangers: DANGERS.close(),
        lit_marks: LIT_MARKS.close(),
        unlit_marks: UNLIT_MARKS.close(),
        structures: STRUCTURES.close(),
        zone_margin: ZONE_MARGIN.close(),
    },
    length: CLOSE_QUARTERS_LENGTH.usual(),
};

/// The table of what is never passed on passage.
pub(super) const MINIMUM: TableField = TableField {
    name: "minimum",
    fields: &[
        UNDER_KEEL.minimum_field(),
        LAND.minimum_field(),
        DANGERS.minimum_field(),
        LIT_MARKS.minimum_field(),
        UNLIT_MARKS.minimum_field(),
        STRUCTURES.minimum_field(),
        ZONE_MARGIN.minimum_field(),
    ],
    max: 1,
    single: true,
    description: "On passage, what is never passed; the settings above are what is wanted.",
};

/// The table of close quarters.
pub(super) const CLOSE_QUARTERS: TableField = TableField {
    name: "close_quarters",
    fields: &[
        UNDER_KEEL.close_field(),
        LAND.close_field(),
        DANGERS.close_field(),
        LIT_MARKS.close_field(),
        UNLIT_MARKS.close_field(),
        STRUCTURES.close_field(),
        ZONE_MARGIN.close_field(),
        CLOSE_QUARTERS_LENGTH.close_field(),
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
