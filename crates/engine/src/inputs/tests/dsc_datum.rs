//! SPEC-0109, criteria 12 and 13: a call's position that is not in WGS 84 says so.

use engine_api::{Call, OtherDatum};

use super::*;

const CALL: &str = "CDDSC,12,3380400790,12,06,00,1423108312,2019,,,S,E";

fn call(p: &Pipeline) -> Call {
    let list = p.alerts().load();
    let found = list.iter().find_map(|a| a.details.call.as_deref());
    found.expect("a call").clone()
}

/// The call, then its expansion with these data sets.
fn expanded(sets: &str) -> Pipeline {
    let mut p = pipeline(&["vhf"]);
    line(&mut p, 0, 1000, sentence(CALL));
    let extra = format!("CDDSE,1,1,A,3380400790,{sets}");
    line(&mut p, 0, 2000, sentence(&extra));
    p.tick(ms(2000));
    p
}

#[test]
fn a_datum_other_than_wgs84_is_said_and_a_repeat_keeps_it() {
    let mut p = expanded("00,45894494,01,020901");
    assert_eq!(call(&p).datum, Some(OtherDatum::Wgs72));
    line(&mut p, 0, 3000, sentence(CALL));
    p.tick(ms(3000));
    assert_eq!(call(&p).datum, Some(OtherDatum::Wgs72));
}

#[test]
fn any_other_datum_is_said_also_with_no_finer_position() {
    assert_eq!(call(&expanded("01,020902")).datum, Some(OtherDatum::Other));
    assert_eq!(call(&expanded("01,020977")).datum, Some(OtherDatum::Other));
}

#[test]
fn wgs84_or_no_datum_is_not_marked() {
    assert_eq!(call(&expanded("00,45894494,01,020900")).datum, None);
    assert_eq!(call(&expanded("00,45894494")).datum, None);
}
