//! How far the margins are lowered where the wanted ones leave no way (SPEC-0203): in steps from
//! wanted down to the minimum, then close quarters near the ends, then from the minimum towards
//! nothing.

use engine_api::CheckLimits;

use super::Problem;

/// The level of the minimum; wanted is level 0.
pub(super) const MINIMUM: u8 = 4;

/// The level of close quarters.
pub(super) const CLOSE: u8 = 5;

/// The lowest level: nothing kept but the boat's own width and draft.
pub(super) const LOWEST: u8 = 8;

/// The part of the minimum that is left at each level below it.
const BELOW: [f64; (LOWEST - CLOSE) as usize] = [0.5, 0.25, 0.0];

/// The wanted limits at a level.
pub(super) fn lowered(wanted: CheckLimits, problem: &Problem, level: u8) -> CheckLimits {
    let margins = match level {
        0 => return wanted,
        CLOSE => problem.close.margins,
        _ => problem.minimum,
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
