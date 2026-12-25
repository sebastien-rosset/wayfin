//! SPEC-0124: Loran-C, Omega, Decca and TRANSIT sentences.

use super::*;

#[test]
fn glc_gives_seconds_and_keeps_the_status_letters() {
    let Ok(Sentence::Glc(g)) = parse_body(GLC) else {
        panic!("expected a GLC");
    };
    assert_close(g.repetition_interval.expect("interval"), 0.0798, 1e-12, "s");
    assert_close(g.master_arrival.expect("arrival"), 0.011, 1e-12, "s");
    assert_eq!(g.master_status.as_deref(), Some("A"));
    let third = &g.differences[2];
    assert_close(
        third.time_difference.expect("third"),
        0.043_222_1,
        1e-12,
        "s",
    );
    assert_eq!(third.status.as_deref(), Some("B"));
}

#[test]
fn lcd_and_oln_numbers_are_as_sent() {
    let Ok(Sentence::Lcd(l)) = parse_body(LCD) else {
        panic!("expected an LCD");
    };
    assert_eq!(l.master_snr, Some(12.0));
    assert_eq!(l.master_ecd, Some(3.0));
    assert_eq!(l.stations[4], [Some(25.0), Some(8.0)]);
    let Ok(Sentence::Oln(o)) = parse_body(OLN) else {
        panic!("expected an OLN");
    };
    assert_eq!(o.pairs[1].pair.as_deref(), Some("AD"));
    assert_eq!(o.pairs[1].values, [Some(456.0), Some(46.0)]);
}

#[test]
fn dcn_reads_three_lines_of_position() {
    let Ok(Sentence::Dcn(d)) = parse_body(DCN) else {
        panic!("expected a DCN");
    };
    assert_eq!(d.chain.as_deref(), Some("05"));
    assert_eq!(d.green.zone.as_deref(), Some("C"));
    assert_eq!(d.green.position_line, Some(32.1));
    assert_eq!(d.purple.master_valid, Some(false));
    assert_eq!(d.purple.used, Some(false));
    assert_eq!(d.red.used, Some(true));
    assert_close(d.uncertainty.expect("uncertainty"), 370.4, 1e-9, "metres");
    assert_eq!(d.basis, Some(1));
    assert_eq!(
        parse_body(&DCN.replace(",V,0.2,N,1", ",V,0.2,N,4")),
        Err(ParseError::OutOfRange(Field::Mode))
    );
    assert_eq!(
        parse_body(&DCN.replace(",N,1", ",K,1")),
        Err(ParseError::InvalidUnit(Field::Distance))
    );
}

#[test]
fn gxa_reads_a_transit_position() {
    let Ok(Sentence::Gxa(g)) = parse_body(GXA) else {
        panic!("expected a GXA");
    };
    let position = g.position.expect("position");
    assert_close(position.latitude_degrees(), 48.117_333, 1e-5, "latitude");
    assert_eq!(g.waypoint.expect("waypoint").as_str(), "DEST");
    assert_eq!(g.satellite, Some(11));
}
