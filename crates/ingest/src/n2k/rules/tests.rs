use super::apply;
use crate::n2k::pgn::{Decoded, Refusal, Value, decode, definitions};
use crate::n2k::typed::messages::Message;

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

/// 129285 puts its waypoints after the route's name, so the differential test cannot set them.
#[test]
fn a_waypoint_keeps_both_halves_or_neither() {
    let p = [
        0, 0, 1, 0, 0, 0, 0, 0, 0, 2, 1, 0xff, // header with an empty name
        7, 0, 2, 1, // waypoint 7 with an empty name
        0x00, 0xf4, 0x3e, 0x3c, // latitude of 101 degrees
        0x00, 0xe1, 0xf5, 0x05, // longitude of 10 degrees
    ];
    let d = judged(129285, &p);
    assert_eq!(value(&d, "wpLatitude"), Value::Refused(Refusal::Range));
    assert_eq!(value(&d, "wpLongitude"), Value::Refused(Refusal::Pair));
}

#[test]
fn a_message_has_no_value_for_what_a_rule_refuses() {
    let p = payload(130313, &[("actualHumidity", 30_000), ("setHumidity", 100)]);
    let Some(Message::Humidity(m)) = crate::n2k::typed::messages::decode(130313, &p) else {
        panic!("not a humidity message")
    };
    assert_eq!(m.actual_humidity, None);
    assert!(m.set_humidity.is_some());
}

#[test]
fn an_ais_text_is_cut_and_trimmed() {
    let mut p = payload(129809, &[("userId", 1)]);
    let at = definitions(129809)[0]
        .fields
        .iter()
        .find(|f| f.id == "name")
        .unwrap()
        .bit_offset;
    let at = usize::from(at) / 8;
    p[at..at + 8].copy_from_slice(b"ARGO  @x");
    assert_eq!(
        value(&judged(129809, &p), "name"),
        Value::Text("ARGO".to_owned())
    );
}

#[test]
fn an_altitude_past_100_km_is_refused() {
    let p = payload(129029, &[("altitude", i64::MAX as u64)]);
    assert_eq!(
        value(&judged(129029, &p), "altitude"),
        Value::Refused(Refusal::Range)
    );
}

/// Numbers without a hand-written decoder, or whose pair has other names.
#[test]
fn every_pair_of_coordinates_is_one_position() {
    for (pgn, latitude, longitude) in [
        (
            129806,
            "northEastLatitudeCorner1",
            "northEastLongitudeCorner1",
        ),
        (
            129807,
            "southWestLatitudeCorner2",
            "southWestLongitudeCorner2",
        ),
        (130320, "stationLatitude", "stationLongitude"),
    ] {
        let p = payload(pgn, &[(latitude, 0x7FFF_FFFF), (longitude, 100)]);
        let d = judged(pgn, &p);
        assert_eq!(value(&d, longitude), Value::Refused(Refusal::Pair), "{pgn}");
    }
}

#[test]
fn a_tracked_target_has_no_bearing_from_a_reference_in_error() {
    let p = payload(
        128520,
        &[("bearingReference", 2), ("bearing", 100), ("course", 100)],
    );
    let d = judged(128520, &p);
    for id in ["bearing", "course"] {
        assert_eq!(value(&d, id), Value::Refused(Refusal::Reference), "{id}");
    }
}
