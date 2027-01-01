//! A line judged leg by leg against the set of margins that each names (SPEC-0203, criterion 9).

use engine_api::{
    ChartQueryError, CheckLimits, CheckPoint, CheckedLeg, CloseQuarters, Finding, LegSet, LegWater,
    Margins, NightBegins, RouteCheck, RouteTiming,
};
use geodesy::Position;

use crate::check::{Sea, Source, allowed, check_sea};
use crate::router::levels;
use crate::timing;
use crate::water::Tides;

/// How far past the length of close quarters a leg of them may reach: the piece that joins an end
/// to the water (criterion 8).
const JOIN_METRES: f64 = 50.0;

/// The margins of a profile for a boat.
#[derive(Debug, Clone, Copy)]
pub struct Margined {
    /// Wanted, by day.
    pub day: CheckLimits,
    /// Wanted, at night.
    pub night: CheckLimits,
    /// When night begins and ends.
    pub night_begins: NightBegins,
    /// Never passed on passage.
    pub minimum: Margins,
    /// Leaving and arriving.
    pub close: CloseQuarters,
}

/// What the chart says of a line.
#[derive(Debug, Clone)]
pub struct Judged {
    /// Each leg: when it is sailed and the set it was judged by.
    pub legs: Vec<CheckedLeg>,
    /// What is found at the margins of each leg's set.
    pub check: RouteCheck,
    /// What blocks at the wanted values on a leg that names a set.
    pub warnings: Vec<Finding>,
    /// The water of each leg; `None` where no tide station is near it (SPEC-0283).
    pub water: Vec<Option<LegWater>>,
}

/// Judges the line with charted depths.
///
/// # Errors
///
/// As [`judge_with_tides`].
pub fn judge(
    points: &[CheckPoint],
    margins: &Margined,
    timing: &RouteTiming,
    source: &dyn Source,
) -> Result<Judged, ChartQueryError> {
    judge_with_tides(points, margins, timing, source, None)
}

/// Judges the line, with the predicted water where `tides` has a station near (SPEC-0283).
///
/// # Errors
///
/// The line, the timing or the wanted margins are not allowed, or the source cannot be read.
pub fn judge_with_tides(
    points: &[CheckPoint],
    margins: &Margined,
    timing: &RouteTiming,
    source: &dyn Source,
    tides: Option<&dyn Tides>,
) -> Result<Judged, ChartQueryError> {
    let mut legs =
        timing::legs(points, timing, margins.night_begins).ok_or(ChartQueryError::BadRequest)?;
    let ends = [points.first(), points.last()].map(|point| point.map(|point| point.position));
    let reach = margins.close.length + JOIN_METRES;
    for (leg, pair) in legs.iter_mut().zip(points.windows(2)) {
        // Close quarters are only near an end, whatever a leg says.
        let near = |end: Position| {
            pair.iter()
                .all(|point| crate::router::length(end, point.position) <= reach)
        };
        if leg.set == Some(LegSet::CloseQuarters) && !ends.into_iter().flatten().any(near) {
            leg.set = Some(LegSet::Passage);
        }
    }
    let wanted = |leg: usize| {
        if legs.get(leg).is_none_or(|leg| leg.night) {
            margins.night
        } else {
            margins.day
        }
    };
    let named = |leg: usize| legs.get(leg).and_then(|leg| leg.set);
    let windows: Vec<_> = legs
        .iter()
        .map(|leg| leg.departs.zip(leg.arrives))
        .collect();
    let sea = || {
        tides.map(|tides| Sea {
            tides,
            windows: windows.clone(),
            told: vec![None; windows.len()],
        })
    };
    let told = |sea: Option<Sea<'_>>| match sea {
        Some(sea) => sea.told,
        None => vec![None; windows.len()],
    };
    // This also refuses wanted values that are not allowed.
    allowed(points, &wanted)?;
    let mut water = sea();
    let at_wanted = check_sea(points, &wanted, source, water.as_mut())?;
    if (0..legs.len()).all(|leg| named(leg).is_none()) {
        return Ok(Judged {
            legs,
            check: at_wanted,
            warnings: Vec::new(),
            water: told(water),
        });
    }
    let used = |leg: usize| {
        let level = match named(leg) {
            None => 0,
            Some(LegSet::Passage) => levels::MINIMUM,
            Some(LegSet::CloseQuarters) => levels::CLOSE,
            Some(LegSet::BelowMinimum) => levels::LOWEST_AT_SEA,
        };
        levels::lowered(wanted(leg), &margins.minimum, &margins.close.margins, level)
    };
    let mut water = sea();
    let check = check_sea(points, &used, source, water.as_mut())?;
    let mut warnings = at_wanted.findings;
    warnings.retain(|finding| finding.kind.blocks() && named(finding.leg).is_some());
    Ok(Judged {
        legs,
        check,
        warnings,
        water: told(water),
    })
}
