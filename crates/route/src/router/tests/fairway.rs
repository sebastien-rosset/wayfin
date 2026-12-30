//! SPEC-0205, criteria 7 and 10: fairways.

use super::*;

// Criterion 7: with water enough outside it, nothing draws a route into a fairway or holds it
// there.
#[test]
fn a_fairway_with_water_to_spare_beside_it_does_not_draw_the_route() {
    let beside = thing("B", Class::Fairway, square(-200.0, 150.0, 2200.0, 350.0));
    let (places, _) = route(&by_day(), &with([beside]));
    assert_eq!(places.len(), 2, "{places:?}");
    // The start is in the fairway and the straight way to the goal leaves it at once.
    let around = thing("B", Class::Fairway, square(-200.0, -100.0, 200.0, 900.0));
    let (places, _) = route(&by_day(), &with([around]));
    assert_eq!(places.len(), 2, "{places:?}");
}
