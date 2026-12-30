//! How far the margins are lowered where the wanted ones leave no way (SPEC-0203): in steps from
//! wanted down to the minimum, then close quarters near the ends, then from the minimum towards
//! nothing.

use engine_api::{CheckLimits, LegSet, Margins};

/// The level of the minimum; wanted is level 0.
pub(crate) const MINIMUM: u8 = 4;

/// The level of close quarters.
pub(crate) const CLOSE: u8 = 5;

/// The lowest level at sea: nothing kept but the boat's own width and draft.
pub(crate) const LOWEST_AT_SEA: u8 = 12;

/// The first level of a berth: near an end, a charted depth of an area may be less than the draft.
pub(super) const BERTH: u8 = 13;

/// The lowest level.
pub(super) const LOWEST: u8 = 16;

/// The part of the draft that the charted depth of an area has at least, at each level of a berth;
/// at the last any depth, drying, unknown or unsurveyed.
const FLOORS: [f64; (LOWEST - BERTH) as usize] = [0.75, 0.5, 0.25];

/// The part of the minimum that is left at each level below it. The steps are fine so that the
/// highest one with a way leaves little room to stray from the middle of a narrow pass, also where
/// a zone's margin of position is added to a clearance (#852).
const BELOW: [f64; (LOWEST_AT_SEA - CLOSE) as usize] =
    [0.5, 0.375, 0.25, 0.1875, 0.125, 0.0625, 0.0];

/// The least charted depth of an area at a level of a berth, in metres; none above those levels,
/// where the boat's draft and margins say.
pub(super) fn floor(draft: f64, level: u8) -> Option<f64> {
    let at = usize::from(level.checked_sub(BERTH)?);
    Some(
        FLOORS
            .get(at)
            .map_or(f64::NEG_INFINITY, |part| part * draft),
    )
}

/// The set that a leg of a level is judged by.
pub(super) const fn set(level: u8) -> LegSet {
    match level {
        0..=MINIMUM => LegSet::Passage,
        CLOSE | BERTH.. => LegSet::CloseQuarters,
        _ => LegSet::BelowMinimum,
    }
}

/// The wanted limits at a level.
pub(crate) fn lowered(
    wanted: CheckLimits,
    minimum: &Margins,
    close: &Margins,
    level: u8,
) -> CheckLimits {
    let margins = match level {
        0 => return wanted,
        CLOSE => close,
        _ => minimum,
    };
    let of = |wanted: f64, margin: f64| {
        let least = margin.min(wanted);
        match level {
            CLOSE => margin,
            1..=MINIMUM => {
                least + (wanted - least) * f64::from(MINIMUM - level) / f64::from(MINIMUM)
            }
            _ => {
                let at = usize::from(level.saturating_sub(CLOSE + 1));
                least * BELOW.get(at).copied().unwrap_or(0.0)
            }
        }
    };
    CheckLimits {
        under_keel: of(wanted.under_keel, margins.under_keel),
        land: of(wanted.land, margins.land),
        dangers: of(wanted.dangers, margins.dangers),
        lit_marks: of(wanted.lit_marks, margins.lit_marks),
        unlit_marks: of(wanted.unlit_marks, margins.unlit_marks),
        structures: of(wanted.structures, margins.structures),
        zone_margin: of(wanted.zone_margin, margins.zone_margin),
        ..wanted
    }
}
