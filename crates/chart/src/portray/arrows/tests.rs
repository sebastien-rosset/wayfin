//! SPEC-0277, criterion 1.

#![allow(clippy::unwrap_used)]

use super::{band, places};

/// SPEC-0277, criterion 1: metres a second in, the symbol and size of the table out.
#[test]
fn a_speed_has_its_symbol_and_size() {
    let knot = 1852.0 / 3600.0;
    for (knots, symbol, scale) in [
        (0.0, "SCAROW01", 0.4),
        (0.49, "SCAROW01", 0.4),
        (0.5, "SCAROW02", 0.4),
        (1.5, "SCAROW03", 0.4),
        (2.5, "SCAROW04", 0.5),
        (4.0, "SCAROW05", 0.8),
        (6.0, "SCAROW06", 1.2),
        (8.0, "SCAROW07", 1.6),
        (11.0, "SCAROW08", 2.2),
        (20.0, "SCAROW09", 2.6),
    ] {
        let (name, size) = band(knots * knot);
        assert_eq!(name, symbol, "{knots}");
        assert!((size - scale).abs() < 1e-9, "{knots}: {size}");
    }
}

/// SPEC-0277: an arrow every 80 pixels, from 40.
#[test]
fn arrows_are_asked_for_every_eighty_pixels() {
    assert_eq!(places(170, 100), [(40.0, 40.0), (120.0, 40.0)],);
    assert_eq!(places(130, 210).len(), 6);
    assert!(places(30, 300).is_empty());
}
