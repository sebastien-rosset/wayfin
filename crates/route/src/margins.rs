//! The margins kept with a leg (SPEC-0203, criterion 14), as text in a store and in a GPX file.

use std::fmt::Write as _;

#[cfg(test)]
use engine_api::MAX_FINDINGS;
use engine_api::{FindingKind, LegMargins, LegSet, LegWarning};
use geodesy::{Distance, Position};

/// The name of a set.
#[must_use]
pub const fn set_name(set: LegSet) -> &'static str {
    match set {
        LegSet::Passage => "passage",
        LegSet::BelowMinimum => "below-minimum",
        LegSet::CloseQuarters => "close-quarters",
    }
}

/// The set of a name.
#[must_use]
pub fn set_named(name: &str) -> Option<LegSet> {
    [LegSet::Passage, LegSet::BelowMinimum, LegSet::CloseQuarters]
        .into_iter()
        .find(|&set| set_name(set) == name)
}

/// The name of a kind that a warning may be of, and its depth or clearance; none for a kind that
/// does not block.
#[must_use]
pub const fn kind_name(kind: &FindingKind) -> Option<(&'static str, Option<f64>)> {
    Some(match *kind {
        FindingKind::Land => ("land", None),
        FindingKind::Shallow { depth } => ("shallow", Some(depth)),
        FindingKind::UnknownDepth => ("unknown-depth", None),
        FindingKind::Unsurveyed => ("unsurveyed", None),
        FindingKind::Structure => ("structure", None),
        FindingKind::Mark => ("mark", None),
        FindingKind::OverheadTooLow { clearance } => ("overhead", clearance),
        FindingKind::EntryProhibited => ("entry-prohibited", None),
        FindingKind::AgainstLane => ("against-lane", None),
        FindingKind::NoCoverage => ("no-coverage", None),
        FindingKind::CoarseChart => ("coarse-chart", None),
        _ => return None,
    })
}

/// The kind of a name and value; none where they are not one that [`kind_name`] gives.
#[must_use]
pub fn kind_named(name: &str, value: Option<f64>) -> Option<FindingKind> {
    if value.is_some_and(|value| !value.is_finite()) {
        return None;
    }
    let kind = match name {
        "land" => FindingKind::Land,
        "shallow" => FindingKind::Shallow { depth: value? },
        "unknown-depth" => FindingKind::UnknownDepth,
        "unsurveyed" => FindingKind::Unsurveyed,
        "structure" => FindingKind::Structure,
        "mark" => FindingKind::Mark,
        "overhead" => FindingKind::OverheadTooLow { clearance: value },
        "entry-prohibited" => FindingKind::EntryProhibited,
        "against-lane" => FindingKind::AgainstLane,
        "no-coverage" => FindingKind::NoCoverage,
        "coarse-chart" => FindingKind::CoarseChart,
        _ => return None,
    };
    // A value where the kind has none is not one of them.
    (kind_name(&kind)?.1 == value).then_some(kind)
}

/// A warning from its parts, when each can be read.
#[must_use]
pub fn warning(
    kind: &str,
    value: Option<&str>,
    latitude: &str,
    longitude: &str,
    distance: &str,
) -> Option<LegWarning> {
    let number = |text: &str| text.parse::<f64>().ok().filter(|n| n.is_finite());
    let value = match value {
        Some(text) => Some(number(text)?),
        None => None,
    };
    let (latitude, longitude) = (number(latitude)?, number(longitude)?);
    if longitude.abs() > 180.0 {
        return None;
    }
    let distance = number(distance).filter(|&metres| metres >= 0.0)?;
    Some(LegWarning {
        kind: kind_named(kind, value)?,
        position: Position::from_degrees(latitude, longitude).ok()?,
        distance: Distance::from_metres(distance),
    })
}

/// The text of a leg's margins: the set, then each warning after a semicolon.
#[must_use]
pub fn encode(margins: &LegMargins) -> String {
    let mut out = set_name(margins.set).to_owned();
    for found in &margins.warnings {
        let Some((kind, value)) = kind_name(&found.kind) else {
            continue;
        };
        let value = value.map(|value| value.to_string()).unwrap_or_default();
        let _ = write!(
            out,
            ";{kind},{value},{},{},{}",
            found.position.latitude_degrees(),
            found.position.longitude_degrees(),
            found.distance.metres()
        );
    }
    out
}

/// What [`encode`] wrote; none for any other text.
#[must_use]
pub fn decode(text: &str) -> Option<LegMargins> {
    let mut parts = text.split(';');
    let set = set_named(parts.next()?)?;
    let warnings = parts
        .map(|part| {
            let mut fields = part.split(',');
            let (kind, value) = (fields.next()?, fields.next()?);
            let (latitude, longitude) = (fields.next()?, fields.next()?);
            let distance = fields.next()?;
            let value = (!value.is_empty()).then_some(value);
            fields
                .next()
                .is_none()
                .then(|| warning(kind, value, latitude, longitude, distance))?
        })
        .collect::<Option<_>>()?;
    Some(LegMargins { set, warnings })
}

#[cfg(test)]
mod tests;
