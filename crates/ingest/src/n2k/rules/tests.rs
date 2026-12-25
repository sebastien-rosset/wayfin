use super::apply;
use crate::n2k::pgn::{Decoded, Refusal, Value, decode, definitions};

/// A payload of one definition of `pgn` with the given raw values, everything else zero.
fn payload(pgn: u32, values: &[(&str, u64)]) -> Vec<u8> {
    let definition = definitions(pgn)[0];
    let mut p = vec![0u8; 64];
    for f in definition.fields {
        let wanted = values.iter().find(|(id, _)| *id == f.id).map(|(_, v)| *v);
        let Some(value) = wanted.or(f.match_value.map(|m| m as u64)) else {
            continue;
        };
        for i in 0..usize::from(f.bit_length) {
            let at = usize::from(f.bit_offset) + i;
            p[at / 8] |= u8::from(value >> i & 1 == 1) << (at % 8);
        }
    }
    p
}

fn value<'a>(d: &Decoded<'a>, id: &str) -> Value<'a> {
    d.fields
        .iter()
        .find(|f| f.info.id == id)
        .unwrap()
        .value
        .clone()
}

fn judged(pgn: u32, p: &[u8]) -> Decoded<'_> {
    let mut d = decode(pgn, p).unwrap();
    apply(&mut d);
    d
}

/// 130313 has no hand-written slack to copy: the humidity steps by 0.004 %.
#[test]
fn a_quantity_outside_its_range_is_refused() {
    let p = payload(130313, &[("actualHumidity", 30_000)]);
    let d = judged(130313, &p);
    assert_eq!(value(&d, "actualHumidity"), Value::Refused(Refusal::Range));
    let p = payload(130313, &[("actualHumidity", 25_000)]);
    assert_eq!(
        value(&judged(130313, &p), "actualHumidity"),
        Value::Number(1.0)
    );
}

#[test]
fn a_refused_value_is_not_a_special_value() {
    let p = payload(130313, &[("actualHumidity", 0x7FFF)]);
    assert_eq!(value(&judged(130313, &p), "actualHumidity"), Value::Unknown);
}

#[test]
fn a_position_needs_both_halves() {
    // A latitude of 100 degrees with a good longitude.
    let p = payload(
        129025,
        &[("latitude", 1_000_000_000), ("longitude", 100_000_000)],
    );
    let d = judged(129025, &p);
    assert_eq!(value(&d, "latitude"), Value::Refused(Refusal::Range));
    assert_eq!(value(&d, "longitude"), Value::Refused(Refusal::Pair));
}

#[test]
fn a_direction_reference_of_error_voids_the_course_and_keeps_the_speed() {
    let p = payload(129026, &[("cogReference", 2), ("cog", 100), ("sog", 100)]);
    let d = judged(129026, &p);
    assert_eq!(value(&d, "cog"), Value::Refused(Refusal::Reference));
    assert_eq!(value(&d, "sog"), Value::Number(1.0));
}

#[test]
fn a_heading_reference_of_error_voids_deviation_and_variation() {
    let p = payload(
        127250,
        &[
            ("reference", 2),
            ("heading", 100),
            ("deviation", 100),
            ("variation", 100),
        ],
    );
    let d = judged(127250, &p);
    for id in ["heading", "deviation", "variation"] {
        assert_eq!(value(&d, id), Value::Refused(Refusal::Reference), "{id}");
    }
}

#[test]
fn a_wind_angle_without_a_known_reference_is_refused() {
    let p = payload(
        130306,
        &[("windAngle", 100), ("windSpeed", 100), ("reference", 7)],
    );
    let d = judged(130306, &p);
    assert_eq!(value(&d, "windAngle"), Value::Refused(Refusal::Reference));
    assert_eq!(value(&d, "windSpeed"), Value::Number(1.0));
}
