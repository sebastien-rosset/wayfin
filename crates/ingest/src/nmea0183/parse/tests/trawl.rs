//! SPEC-0123: trawl sentences.

use super::*;

#[test]
fn net_distances_and_catch_sensors() {
    let Ok(Sentence::Hfb(h)) = parse_body(HFB) else {
        panic!("expected an HFB");
    };
    assert_eq!((h.footrope, h.bottom), (Some(4.5), Some(12.0)));
    let Ok(Sentence::Its(i)) = parse_body(ITS) else {
        panic!("expected an ITS");
    };
    assert_eq!(i.distance, Some(45.5));
    let Ok(Sentence::Tds(d)) = parse_body(TDS) else {
        panic!("expected a TDS");
    };
    assert_eq!(d.distance, Some(80.0));
    let Ok(Sentence::Tfi(t)) = parse_body(TFI) else {
        panic!("expected a TFI");
    };
    assert_eq!(t.first, Some(CatchSensor::On));
    assert_eq!(t.second, Some(CatchSensor::Off));
    assert_eq!(t.third, Some(CatchSensor::NoAnswer));
}

#[test]
fn trawl_positions() {
    let Ok(Sentence::Tpc(c)) = parse_body(TPC) else {
        panic!("expected a TPC");
    };
    assert_eq!(
        (c.across, c.along, c.depth),
        (Some(-10.0), Some(250.0), Some(60.5))
    );
    let Ok(Sentence::Tpr(r)) = parse_body(TPR) else {
        panic!("expected a TPR");
    };
    assert_eq!((r.range, r.depth), (Some(300.0), Some(60.5)));
    assert_angle_deg(r.bearing, 185.0, "relative");
    let Ok(Sentence::Tpt(t)) = parse_body(TPT) else {
        panic!("expected a TPT");
    };
    assert_angle_deg(t.bearing, 185.0, "true");
    assert_eq!(
        parse_body("IITPT,-1,M,185,P,60.5,M"),
        Err(ParseError::OutOfRange(Field::Distance))
    );
}

#[test]
fn tpc_takes_p_or_m_after_the_distance_along() {
    let Ok(Sentence::Tpc(c)) = parse_body("IITPC,-10,M,250,P,60.5,M") else {
        panic!("expected a TPC");
    };
    assert_eq!(c.along, Some(250.0));
    assert_eq!(
        parse_body("IITPC,-10,M,250,F,60.5,M"),
        Err(ParseError::InvalidUnit(Field::Distance))
    );
}
