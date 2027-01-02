use super::*;

/// SPEC-0319, criteria 1 to 3.
#[test]
fn the_controls_are_there_at_start_and_a_tap_or_rest_takes_them_away() {
    let mut controls = Controls::default();
    assert!(controls.shown());
    controls.tap();
    assert!(!controls.shown());
    // What is hidden stays hidden, whatever is still open.
    controls.rest(true);
    assert!(!controls.shown());
    controls.tap();
    assert!(controls.shown());
    controls.rest(true);
    assert!(controls.shown());
    controls.rest(false);
    assert!(!controls.shown());
    controls.show();
    assert!(controls.shown());
}
