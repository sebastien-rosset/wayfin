//! SPEC-0120: heading to steer, speed parallel to wind, radar data.

use super::*;

#[test]
fn hsc_reads_both_headings() {
    let Ok(Sentence::Hsc(x)) = parse_body(HSC) else {
        panic!("expected an HSC");
    };
    assert_angle_deg(x.heading_true, 40.1, "true");
    assert_angle_deg(x.heading_magnetic, 39.0, "magnetic");
}

#[test]
fn vpw_is_signed_metres_per_second() {
    let speed = |body: &str| match parse_body(body) {
        Ok(Sentence::Vpw(x)) => x.speed,
        other => panic!("expected a VPW from {body}, got {other:?}"),
    };
    assert_close(
        speed("IIVPW,-4.0,N,,").expect("knots"),
        -4.0 * KNOT,
        1e-9,
        "knots",
    );
    assert_close(speed("IIVPW,,,-2.0,M").expect("m/s"), -2.0, 1e-9, "m/s");
    assert_close(speed(VPW).expect("both"), 4.5 * KNOT, 1e-9, "first");
    assert_eq!(
        parse_body("IIVPW,4.0,N,-2.1,M"),
        Err(ParseError::InconsistentSpeed)
    );
    assert_eq!(
        parse_body("IIVPW,4.0,K,,"),
        Err(ParseError::InvalidUnit(Field::Speed))
    );
}

#[test]
fn rsd_reads_markers_and_cursor() {
    let Ok(Sentence::Rsd(x)) = parse_body(RSD) else {
        panic!("expected an RSD");
    };
    assert_close(
        x.origins[0].range.expect("range"),
        1.5 * 1852.0,
        1e-9,
        "range",
    );
    assert_angle_deg(x.origins[0].bearing, 10.0, "bearing");
    assert_close(
        x.origins[1].marker_range.expect("vrm"),
        4.5 * 1852.0,
        1e-9,
        "vrm",
    );
    assert_angle_deg(x.origins[1].marker_bearing, 40.0, "ebl");
    assert_close(
        x.cursor_range.expect("cursor"),
        3.5 * 1852.0,
        1e-9,
        "cursor",
    );
    assert_angle_deg(x.cursor_bearing, 50.0, "cursor");
    assert_close(x.range_scale.expect("scale"), 6.0 * 1852.0, 1e-9, "scale");
    assert_eq!(x.orientation, Some(RadarOrientation::HeadUp));
    let Ok(Sentence::Rsd(no_unit)) = parse_body("RARSD,1,2,3,4,5,6,7,8,9,10,11,,N") else {
        panic!("expected an RSD");
    };
    assert_eq!(no_unit.range_scale, None);
    assert_eq!(no_unit.origins[0].range, None);
    assert_eq!(no_unit.orientation, Some(RadarOrientation::NorthUp));
    assert_eq!(
        parse_body("RARSD,-1,,,,,,,,,,,N,C"),
        Err(ParseError::OutOfRange(Field::Distance))
    );
    assert_eq!(
        parse_body("RARSD,,361,,,,,,,,,,N,C"),
        Err(ParseError::OutOfRange(Field::Bearing))
    );
}

#[test]
fn rsd_converts_kilometres_and_statute_miles() {
    for (unit, metres) in [("K", 1000.0), ("S", 1609.344)] {
        let body = format!("RARSD,,,,,,,,,,,2,{unit},N");
        let Ok(Sentence::Rsd(x)) = parse_body(&body) else {
            panic!("expected an RSD from {body}");
        };
        assert_close(x.range_scale.expect("scale"), 2.0 * metres, 1e-9, unit);
    }
}

#[test]
fn vpw_has_no_negative_zero() {
    let Ok(Sentence::Vpw(x)) = parse_body("IIVPW,-0.0,N,,") else {
        panic!("expected a VPW");
    };
    assert!(x.speed.expect("speed").is_sign_positive());
}
