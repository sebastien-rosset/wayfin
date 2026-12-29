//! How far the margins are lowered where the wanted ones leave no way (SPEC-0203, criteria 3
//! and 4): in steps from wanted down to the minimum, then from the minimum towards nothing.

use engine_api::{CheckLimits, Margins};

/// The level of the minimum; wanted is level 0.
pub(super) const MINIMUM: u8 = 4;

/// The lowest level: nothing kept but the boat's own width and draft.
pub(super) const LOWEST: u8 = 7;

/// The part of the minimum that is left at each level below it.
const BELOW: [f64; (LOWEST - MINIMUM) as usize] = [0.5, 0.25, 0.0];

/// The wanted limits at a level.
pub(super) fn lowered(wanted: CheckLimits, minimum: &Margins, level: u8) -> CheckLimits {
    if level == 0 {
        return wanted;
    }
    let of = |wanted: f64, minimum: f64| {
        let least = minimum.min(wanted);
        if level <= MINIMUM {
            least + (wanted - least) * f64::from(MINIMUM - level) / f64::from(MINIMUM)
        } else {
            let at = usize::from(level - MINIMUM - 1);
            least * BELOW.get(at).copied().unwrap_or(0.0)
        }
    };
    CheckLimits {
        under_keel: of(wanted.under_keel, minimum.under_keel),
        land: of(wanted.land, minimum.land),
        dangers: of(wanted.dangers, minimum.dangers),
        lit_marks: of(wanted.lit_marks, minimum.lit_marks),
        unlit_marks: of(wanted.unlit_marks, minimum.unlit_marks),
        structures: of(wanted.structures, minimum.structures),
        zone_margin: of(wanted.zone_margin, minimum.zone_margin),
        ..wanted
    }
}
