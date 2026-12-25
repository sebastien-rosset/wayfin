//! SPEC-0125: vendor sentences that carry what a boat measures.

use super::*;

#[test]
fn pgrmm_names_the_datum() {
    let Ok(Sentence::Pgrmm(x)) = parse_body(PGRMM) else {
        panic!("expected a PGRMM");
    };
    assert_eq!(x.datum.as_deref(), Some("WGS 84"));
}

#[test]
fn pnkep_gives_performance_targets() {
    let Ok(Sentence::Pnkep01(a)) = parse_body(PNKEP01) else {
        panic!("expected a PNKEP,01");
    };
    assert_close(a.target_speed.expect("speed"), 8.3 * KNOT, 1e-9, "m/s");
    let Ok(Sentence::Pnkep01(kmh)) = parse_body("PNKEP,01,,,18,K") else {
        panic!("expected a PNKEP,01");
    };
    assert_close(kmh.target_speed.expect("speed"), 5.0, 1e-9, "m/s");
    let Ok(Sentence::Pnkep02(b)) = parse_body(PNKEP02) else {
        panic!("expected a PNKEP,02");
    };
    assert_angle_deg(b.next_tack_course, 344.4, "course");
    let Ok(Sentence::Pnkep03(c)) = parse_body(PNKEP03) else {
        panic!("expected a PNKEP,03");
    };
    assert_angle_deg(c.optimum_angle, 152.0, "angle");
    assert_close(c.upwind_performance.expect("up"), 0.552, 1e-12, "ratio");
    assert_close(c.downwind_performance.expect("down"), 0.671, 1e-12, "ratio");
    let Ok(Sentence::Unsupported(other)) = parse_body("PNKEP,05,1") else {
        panic!("a message of the same maker that is not read");
    };
    assert_eq!(
        (other.talker.as_str(), other.sentence_type.as_str()),
        ("P", "NKEP")
    );
}

#[test]
fn attitude_sentences_give_signed_angles() {
    let Ok(Sentence::Prdid(r)) = parse_body(PRDID) else {
        panic!("expected a PRDID");
    };
    assert_close(r.pitch.expect("pitch").degrees(), -10.37, 1e-9, "pitch");
    assert_close(r.roll.expect("roll").degrees(), 2.34, 1e-9, "roll");
    assert_angle_deg(r.heading, 230.34, "heading");
    let Ok(Sentence::Phtro(h)) = parse_body(PHTRO) else {
        panic!("expected a PHTRO");
    };
    assert_close(h.pitch.expect("pitch").degrees(), -10.37, 1e-9, "bow down");
    assert_close(h.roll.expect("roll").degrees(), 2.5, 1e-9, "port up");
    let Ok(Sentence::Phtro(other)) = parse_body("PHTRO,1,M,2,B") else {
        panic!("expected a PHTRO");
    };
    assert_close(other.pitch.expect("pitch").degrees(), 1.0, 1e-9, "bow up");
    assert_close(other.roll.expect("roll").degrees(), -2.0, 1e-9, "port down");
    let Ok(Sentence::Psxn23(s)) = parse_body(PSXN23) else {
        panic!("expected a PSXN,23");
    };
    assert_close(s.heave.expect("heave"), 0.13, 1e-12, "m");
    assert_angle_deg(s.heading, 298.57, "heading");
    assert_close(s.roll.expect("roll").degrees(), 0.30, 1e-9, "roll");
    assert_close(s.pitch.expect("pitch").degrees(), -0.97, 1e-9, "pitch");
    let Ok(Sentence::Ptnlavr(t)) = parse_body(PTNLAVR) else {
        panic!("expected a PTNL,AVR");
    };
    assert_close(t.yaw.expect("yaw").degrees(), 52.1531, 1e-9, "yaw");
    assert_close(t.tilt.expect("tilt").degrees(), -0.0806, 1e-9, "tilt");
    assert_close(t.baseline.expect("range"), 12.575, 1e-12, "m");
    assert_eq!(t.satellites, Some(16));
    let Ok(Sentence::Pfecatt(f)) = parse_body(PFECATT) else {
        panic!("expected a PFEC,GPatt");
    };
    assert_angle_deg(f.heading, 298.5, "heading");
    assert_close(f.pitch.expect("pitch").degrees(), 1.2, 1e-9, "pitch");
    assert_close(f.roll.expect("roll").degrees(), -3.4, 1e-9, "roll");
}

#[test]
fn a_heave_that_is_not_valid_is_void() {
    let Ok(Sentence::Pfechve(valid)) = parse_body(PFECHVE) else {
        panic!("expected a PFEC,GPhve");
    };
    assert_eq!(valid.heave, Validity::Valid(Some(0.125)));
    let Ok(Sentence::Pfechve(void)) = parse_body("PFEC,GPhve,00.125,V") else {
        panic!("expected a PFEC,GPhve");
    };
    assert_eq!(void.heave, Validity::Void);
}

#[test]
fn depth_and_quality_are_read() {
    let Ok(Sentence::Pskpdpt(d)) = parse_body(PSKPDPT) else {
        panic!("expected a PSKPDPT");
    };
    assert_close(d.depth.expect("depth"), 2.5, 1e-12, "m");
    assert_eq!(d.offset, Some(0.0));
    assert_close(d.range.expect("range"), 10.0, 1e-12, "m");
    assert_eq!(d.echo_strength, Some(9));
    assert_eq!(d.channel, Some(3));
    assert_eq!(d.location.as_deref(), Some("FWD"));
    let Ok(Sentence::Psxn20(q)) = parse_body(PSXN20) else {
        panic!("expected a PSXN,20");
    };
    assert_eq!(q.heading_quality, Some(2));
}
