//! SPEC-0122: older navigation sentences.

use super::*;

#[test]
fn apa_reads_the_leg() {
    let data = |body: &str| match parse_body(body) {
        Ok(Sentence::Apa(x)) => x.status,
        other => panic!("expected an APA from {body}, got {other:?}"),
    };
    let Validity::Valid(d) = data(APA) else {
        panic!("valid");
    };
    let xte = d.cross_track.expect("cross-track");
    assert_close(xte.distance, 185.2, 1e-9, "metres");
    assert_eq!(xte.steer, Some(Steer::Right));
    assert_eq!(d.destination.expect("waypoint").as_str(), "DEST");
    let Validity::Valid(km) = data("GPAPA,A,A,1.5,L,K,,,,,") else {
        panic!("valid");
    };
    assert_close(km.cross_track.expect("km").distance, 1500.0, 1e-9, "metres");
    assert_eq!(data("GPAPA,V,A,0.10,R,N,V,V,011,M,DEST"), Validity::Void);
    assert_eq!(data("GPAPA,A,V,0.10,R,N,V,V,011,M,DEST"), Validity::Void);
}

#[test]
fn bec_xtr_and_zfo_are_read() {
    let Ok(Sentence::Bec(b)) = parse_body(BEC) else {
        panic!("expected a BEC");
    };
    let Validity::Valid(d) = b.status else {
        panic!("valid");
    };
    assert_close(d.distance.expect("distance"), 4.6 * 1852.0, 1e-9, "metres");
    assert_angle_deg(d.bearing_true, 213.8, "true");
    let Ok(Sentence::Xtr(x)) = parse_body(XTR) else {
        panic!("expected an XTR");
    };
    assert_eq!(x.cross_track.expect("error").steer, Some(Steer::Left));
    let Ok(Sentence::Zfo(z)) = parse_body(ZFO) else {
        panic!("expected a ZFO");
    };
    assert_eq!(z.elapsed, Some(4.0 * 3600.0 + 23.0 * 60.0 + 59.0));
    assert_eq!(z.origin.expect("waypoint").as_str(), "ORIG");
}

#[test]
fn gtd_and_rma_read_time_differences() {
    let Ok(Sentence::Gtd(g)) = parse_body(GTD) else {
        panic!("expected a GTD");
    };
    assert_close(
        g.time_differences[0].expect("first"),
        0.014_123_4,
        1e-12,
        "s",
    );
    let Ok(Sentence::Rma(r)) = parse_body(RMA) else {
        panic!("expected an RMA");
    };
    let Validity::Valid(d) = r.status else {
        panic!("valid");
    };
    assert_close(d.time_difference_b.expect("b"), 20.5e-6, 1e-15, "s");
    assert_close(d.speed_over_ground.expect("speed"), 5.5 * KNOT, 1e-9, "m/s");
    assert_angle_deg(d.magnetic_variation, 20.3, "east");
    for body in [RMA.replacen("RMA,A,", "RMA,V,", 1), format!("{RMA},N")] {
        let Ok(Sentence::Rma(r)) = parse_body(&body) else {
            panic!("expected an RMA from {body}");
        };
        assert_eq!(r.status, Validity::Void, "{body}");
    }
}

#[test]
fn trf_reads_a_transit_fix() {
    let Ok(Sentence::Trf(t)) = parse_body(TRF) else {
        panic!("expected a TRF");
    };
    let Validity::Valid(d) = t.status else {
        panic!("valid");
    };
    assert_eq!(d.date.map(|date| date.year), Some(1994));
    assert_eq!(d.iterations, Some(3));
    assert_close(d.update_distance.expect("distance"), 926.0, 1e-9, "metres");
    assert_eq!(d.satellite, Some(11));
    let Ok(Sentence::Trf(void)) = parse_body(&TRF.replace(",11,A", ",11,V")) else {
        panic!("expected a TRF");
    };
    assert_eq!(void.status, Validity::Void);
}
