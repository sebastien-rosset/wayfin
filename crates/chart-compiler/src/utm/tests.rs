//! SPEC-0240, criterion 3.

use super::*;

/// The values are PROJ's (pyproj, EPSG:326zz and 327zz from EPSG:4326).
#[test]
fn positions_match_proj() {
    let cases = [
        (10, false, 48.5, -123.0, 500_000.0, 5_371_875.576_8),
        (10, false, 47.0, -125.9, 279_532.297_2, 5_209_246.342_9),
        (
            17,
            false,
            43.642_566,
            -79.387_139,
            630_084.303,
            4_833_438.474_6,
        ),
        (56, true, -33.857, 151.215, 334_873.198_8, 6_252_266.091_8),
        (33, false, 69.0, 17.9, 615_946.454_3, 7_657_102.270_7),
        (1, false, 0.5, -179.0, 277_412.986_3, 55_298.949_1),
    ];
    for (number, south, latitude, longitude, easting, northing) in cases {
        let zone = Zone { number, south };
        let (x, y) = zone.forward(latitude, longitude);
        assert!(
            (x - easting).abs() < 0.01 && (y - northing).abs() < 0.01,
            "{x} {y}"
        );
        let (back_latitude, back_longitude) = zone.inverse(easting, northing);
        assert!((back_latitude - latitude).abs() < 1e-7, "{back_latitude}");
        assert!(
            (back_longitude - longitude).abs() < 1e-7,
            "{back_longitude}"
        );
    }
}
