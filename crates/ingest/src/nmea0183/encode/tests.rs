//! Tests for SPEC-0022 criteria 1 to 10 (the encoders).
//!
//! Most inputs are made by decoding a golden sentence, so that the encoder is checked against the
//! decoder it has to agree with: `encode(decode(s)) == s`.

use proptest::prelude::*;

use super::*;
use crate::nmea0183::checksum;
use crate::nmea0183::parse::{
    Bearing, BearingReference, CrossTrack, PositionMode, Sentence, Steer, UtcTime, Validity,
    WaypointId, parse,
};
use geodesy::Position;

fn sentence(body: &str) -> String {
    format!("${body}*{:02X}", checksum(body))
}

fn decode(body: &str) -> Sentence {
    parse(&sentence(body)).unwrap_or_else(|e| panic!("{body}: {e:?}"))
}

const APB: &str = "ECAPB,A,A,0.100,R,N,V,V,11.0,M,DEST,12.3,T,13.0,M";
const RMB: &str = "ECRMB,A,0.100,R,ORIG,DEST,4800.0000,N,01130.0000,E,12.345,123.4,5.5,V,A";
const XTE: &str = "ECXTE,A,A,0.250,L,N,A";
const BWC: &str = "ECBWC,123519.00,4900.0000,N,12315.0000,W,123.4,T,130.0,M,7.250,N,DEST,A";
const BWR: &str = "ECBWR,123519.00,4900.0000,N,12315.0000,W,123.4,T,130.0,M,7.250,N,DEST,A";
const BOD: &str = "ECBOD,85.9,T,80.3,M,DEST,ORIG";
const WPL: &str = "ECWPL,4900.0000,N,12315.0000,W,DEST";

fn ec() -> Talker {
    Talker::ECDIS
}

/// Every golden sentence, with a function that encodes its decoded form.
fn encode_golden(body: &str) -> Result<String, EncodeError> {
    match decode(body) {
        Sentence::Apb(s) => apb(ec(), &s),
        Sentence::Rmb(s) => rmb(ec(), &s),
        Sentence::Xte(s) => xte(ec(), &s),
        Sentence::Bwc(s) => bwc(ec(), &s),
        Sentence::Bwr(s) => bwr(ec(), &s),
        Sentence::Bod(s) => bod(ec(), &s),
        Sentence::Wpl(s) => wpl(ec(), &s),
        other => panic!("not an output sentence: {other:?}"),
    }
}

// --- criterion 1: golden sentences ------------------------------------------------------------------

#[test]
fn every_sentence_is_written_as_the_decoder_reads_it() {
    for body in [APB, RMB, XTE, BWC, BWR, BOD, WPL] {
        assert_eq!(encode_golden(body).unwrap(), sentence(body), "{body}");
    }
}

#[test]
fn what_is_written_is_a_valid_sentence_with_the_talker_given() {
    for body in [APB, RMB, XTE, BWC, BWR, BOD, WPL] {
        let text = encode_golden(body).unwrap();
        assert!(crate::nmea0183::validate(&text).is_ok(), "{text}");
        assert!(text.starts_with("$EC"), "{text}");
    }
}

// --- criterion 2: absent fields ------------------------------------------------------------------------

#[test]
fn an_absent_field_is_an_empty_field() {
    let apb_empty = format!("ECAPB,A,A,,,N{}", ",".repeat(9));
    let Sentence::Apb(a) = decode(&apb_empty) else {
        panic!()
    };
    assert_eq!(apb(ec(), &a).unwrap(), sentence(&apb_empty));

    // The mode is the last field and is left out when absent; the fixed letters stay.
    let rmb_empty = format!("ECRMB,A{}", ",".repeat(12));
    let Sentence::Rmb(r) = decode(&rmb_empty) else {
        panic!()
    };
    assert_eq!(rmb(ec(), &r).unwrap(), sentence(&rmb_empty));

    let bwc_empty = "ECBWC,,,,,,,T,,M,,N,,A";
    let Sentence::Bwc(b) = decode(bwc_empty) else {
        panic!()
    };
    assert_eq!(bwc(ec(), &b).unwrap(), sentence(bwc_empty));

    let bod_empty = "ECBOD,,T,,M,,";
    let Sentence::Bod(b) = decode(bod_empty) else {
        panic!()
    };
    assert_eq!(bod(ec(), &b).unwrap(), sentence(bod_empty));

    let wpl_empty = "ECWPL,,,,,";
    let Sentence::Wpl(w) = decode(wpl_empty) else {
        panic!()
    };
    assert_eq!(wpl(ec(), &w).unwrap(), sentence(wpl_empty));
}

#[test]
fn an_absent_mode_is_left_out_and_reads_back_as_absent() {
    let body = "ECXTE,A,A,0.250,L,N";
    let Sentence::Xte(x) = decode(body) else {
        panic!()
    };
    assert_eq!(xte(ec(), &x).unwrap(), sentence(body));
}

#[test]
fn a_cross_track_error_without_a_direction_is_not_written_unless_it_is_zero() {
    // A sender may leave the side out (it decodes); the engine never does: an autopilot may read a
    // missing side as a default one (SPEC-0022, criterion 24).
    let Sentence::Xte(x) = decode("ECXTE,A,A,0.250,,N,A") else {
        panic!()
    };
    assert_eq!(xte(ec(), &x), Err(EncodeError::NoDirection));
    let Sentence::Xte(zero) = decode("ECXTE,A,A,0.000,,N,A") else {
        panic!()
    };
    assert_eq!(xte(ec(), &zero).unwrap(), sentence("ECXTE,A,A,0.000,,N,A"));
    // Rounds to zero at the precision of the sentence: no side is needed either.
    let Sentence::Xte(tiny) = decode("ECXTE,A,A,0.0004,,N,A") else {
        panic!()
    };
    assert_eq!(xte(ec(), &tiny).unwrap(), sentence("ECXTE,A,A,0.000,,N,A"));
}

// --- criterion 25: numbers beyond what a sentence can hold -------------------------------------------------

#[test]
fn a_distance_or_speed_beyond_the_range_is_out_of_range_not_a_wrong_number() {
    let Sentence::Xte(mut x) = decode("ECXTE,A,A,0.250,L,N,A") else {
        panic!()
    };
    if let Validity::Valid(data) = &mut x.status {
        data.cross_track = Some(CrossTrack {
            distance: 1.0e30,
            steer: Some(Steer::Left),
        });
    }
    assert!(matches!(xte(ec(), &x), Err(EncodeError::OutOfRange(_))));
    let Sentence::Rmb(mut r) =
        decode("ECRMB,A,0.66,L,003,004,4917.24,N,12309.57,W,001.3,052.5,000.5,V,A")
    else {
        panic!()
    };
    if let Validity::Valid(data) = &mut r.status {
        data.closing_velocity = Some(1.0e30);
    }
    assert!(matches!(rmb(ec(), &r), Err(EncodeError::OutOfRange(_))));
}

// --- criteria 3 and 4: void and modes that are not live -----------------------------------------------------

#[test]
fn a_void_sentence_is_not_written() {
    let talker = ec();
    assert_eq!(
        apb(
            talker,
            &Apb {
                talker,
                status: Validity::Void
            }
        ),
        Err(EncodeError::Void)
    );
    assert_eq!(
        rmb(
            talker,
            &Rmb {
                talker,
                status: Validity::Void
            }
        ),
        Err(EncodeError::Void)
    );
    assert_eq!(
        xte(
            talker,
            &Xte {
                talker,
                status: Validity::Void
            }
        ),
        Err(EncodeError::Void)
    );
    assert_eq!(
        bwc(
            talker,
            &Bwc {
                talker,
                status: Validity::Void
            }
        ),
        Err(EncodeError::Void)
    );
    assert_eq!(
        bwr(
            talker,
            &Bwr {
                talker,
                status: Validity::Void
            }
        ),
        Err(EncodeError::Void)
    );
}

#[test]
fn a_mode_that_is_not_a_live_fix_is_not_written() {
    for mode in [
        PositionMode::Estimated,
        PositionMode::Manual,
        PositionMode::Simulator,
        PositionMode::NotValid,
        PositionMode::Other('Q'),
    ] {
        let Sentence::Rmb(mut r) = decode(RMB) else {
            panic!()
        };
        let Validity::Valid(data) = &mut r.status else {
            panic!()
        };
        data.mode = Some(mode);
        assert_eq!(rmb(ec(), &r), Err(EncodeError::ModeNotLive), "{mode:?}");

        let Sentence::Xte(mut x) = decode(XTE) else {
            panic!()
        };
        let Validity::Valid(data) = &mut x.status else {
            panic!()
        };
        data.mode = Some(mode);
        assert_eq!(xte(ec(), &x), Err(EncodeError::ModeNotLive), "{mode:?}");

        let Sentence::Bwc(mut b) = decode(BWC) else {
            panic!()
        };
        let Validity::Valid(data) = &mut b.status else {
            panic!()
        };
        data.mode = Some(mode);
        assert_eq!(bwc(ec(), &b), Err(EncodeError::ModeNotLive), "{mode:?}");
    }
}

#[test]
fn every_live_mode_has_its_letter() {
    for (mode, letter) in [
        (PositionMode::Autonomous, 'A'),
        (PositionMode::Differential, 'D'),
        (PositionMode::RtkFloat, 'F'),
        (PositionMode::Precise, 'P'),
        (PositionMode::RtkInteger, 'R'),
    ] {
        let Sentence::Xte(mut x) = decode(XTE) else {
            panic!()
        };
        let Validity::Valid(data) = &mut x.status else {
            panic!()
        };
        data.mode = Some(mode);
        let body = format!("ECXTE,A,A,0.250,L,N,{letter}");
        assert_eq!(xte(ec(), &x).unwrap(), sentence(&body));
    }
}

// --- criterion 5: numbers that cannot be written ---------------------------------------------------------------

fn rmb_with(change: impl FnOnce(&mut crate::nmea0183::parse::RmbData)) -> Rmb {
    let Sentence::Rmb(mut r) = decode(RMB) else {
        panic!()
    };
    let Validity::Valid(data) = &mut r.status else {
        panic!()
    };
    change(data);
    r
}

#[test]
fn a_number_that_is_not_finite_or_a_negative_distance_is_not_written() {
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1.0] {
        let r = rmb_with(|d| d.range = Some(bad));
        assert!(
            matches!(rmb(ec(), &r), Err(EncodeError::InvalidNumber(_))),
            "{bad}"
        );
        let r = rmb_with(|d| {
            d.cross_track = Some(CrossTrack {
                distance: bad,
                steer: None,
            });
        });
        assert!(
            matches!(rmb(ec(), &r), Err(EncodeError::InvalidNumber(_))),
            "{bad}"
        );
    }
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let r = rmb_with(|d| d.closing_velocity = Some(bad));
        assert!(
            matches!(rmb(ec(), &r), Err(EncodeError::InvalidNumber(_))),
            "{bad}"
        );
        let r = rmb_with(|d| d.bearing = Some(geodesy::Angle::from_degrees(bad)));
        assert!(
            matches!(rmb(ec(), &r), Err(EncodeError::InvalidNumber(_))),
            "{bad}"
        );
    }
}

#[test]
fn a_closing_velocity_may_be_negative_and_never_writes_minus_zero() {
    let r = rmb_with(|d| d.closing_velocity = Some(-2.5 * 1852.0 / 3600.0));
    assert!(rmb(ec(), &r).unwrap().contains(",123.4,-2.5,V,A*"));
    let r = rmb_with(|d| d.closing_velocity = Some(-0.01));
    let text = rmb(ec(), &r).unwrap();
    assert!(text.contains(",123.4,0.0,V,A*"), "{text}");
}

#[test]
fn a_time_that_cannot_be_written_is_not_written() {
    for second in [f64::NAN, f64::INFINITY, -1.0, 60.0, 61.0] {
        let b = bwc_with(|d| {
            d.time = Some(UtcTime {
                hour: 12,
                minute: 35,
                second,
            });
        });
        assert!(
            matches!(
                bwc(ec(), &b),
                Err(EncodeError::InvalidNumber(_) | EncodeError::OutOfRange(_))
            ),
            "{second}"
        );
    }
    for (hour, minute) in [(24, 0), (0, 60)] {
        let b = bwc_with(|d| {
            d.time = Some(UtcTime {
                hour,
                minute,
                second: 0.0,
            });
        });
        assert!(
            matches!(bwc(ec(), &b), Err(EncodeError::OutOfRange(_))),
            "{hour}:{minute}"
        );
    }
}

// --- criterion 6: names -----------------------------------------------------------------------------------------

#[test]
fn a_name_is_one_to_eight_printable_characters_without_the_reserved_ones() {
    for good in ["A", "DEST", "A B", "12345678", "wp-1", "N.1"] {
        assert_eq!(
            WaypointId::for_output(good).map(|n| n.as_str().to_string()),
            Ok(good.to_string()),
            "{good}"
        );
    }
    for bad in [
        "",
        "123456789",
        "A,B",
        "A*B",
        "A$B",
        "A!B",
        "A\\B",
        "A^B",
        "A~B",
        "A\u{7f}",
        "A\tB",
        "A\nB",
        "é",
        "名前",
    ] {
        assert_eq!(
            WaypointId::for_output(bad).map(|n| n.as_str().to_string()),
            Err(EncodeError::InvalidName),
            "{bad:?}"
        );
    }
}

#[test]
fn a_name_the_decoder_read_but_may_not_be_written_is_not_written() {
    // The decoder keeps any name without a control character; the encoder is stricter.
    let body = "ECWPL,4900.0000,N,12315.0000,W,TOOLONGNAME";
    let Sentence::Wpl(w) = decode(body) else {
        panic!()
    };
    assert_eq!(wpl(ec(), &w), Err(EncodeError::InvalidName));
    let body = "ECBOD,85.9,T,80.3,M,DE~T,ORIG";
    let Sentence::Bod(b) = decode(body) else {
        panic!()
    };
    assert_eq!(bod(ec(), &b), Err(EncodeError::InvalidName));
}

// --- criterion 7: the length ----------------------------------------------------------------------------------------

#[test]
fn a_sentence_is_at_most_80_characters() {
    // 80 characters exactly.
    let eighty = "ECRMB,A,0.100,R,ORIGIN,DESTIN,4800.0000,N,01130.0000,E,12.345,123.4,55.5,V,A";
    assert_eq!(sentence(eighty).len(), 80);
    assert_eq!(encode_golden(eighty).unwrap(), sentence(eighty));
    // 81 and more.
    let longer = "ECRMB,A,0.100,R,ORIGIN1,DESTIN,4800.0000,N,01130.0000,E,12.345,123.4,55.5,V,A";
    assert_eq!(sentence(longer).len(), 81);
    assert_eq!(encode_golden(longer), Err(EncodeError::TooLong));
    let both = "ECRMB,A,0.100,R,ORIGIN12,DESTINAT,4800.0000,N,01130.0000,E,12.345,123.4,55.5,V,A";
    assert_eq!(encode_golden(both), Err(EncodeError::TooLong));
    assert_eq!(MAX_OUTPUT_LEN, 80);
}

// --- criterion 8: the talker ------------------------------------------------------------------------------------------

#[test]
fn the_talker_is_the_one_passed_not_the_one_of_the_value() {
    let gp = "GPAPB,A,A,0.100,R,N,V,V,11.0,M,DEST,12.3,T,13.0,M";
    let Sentence::Apb(a) = decode(gp) else {
        panic!()
    };
    assert_eq!(a.talker.as_str(), "GP");
    let text = apb(ec(), &a).unwrap();
    assert_eq!(text, sentence(APB));
    let ii = Talker::new("II").unwrap();
    assert!(apb(ii, &a).unwrap().starts_with("$IIAPB,"));
}

#[test]
fn a_talker_is_two_upper_case_letters_or_digits() {
    assert!(Talker::new("EC").is_some());
    assert!(Talker::new("e1").is_none());
    assert!(Talker::new("E").is_none());
    assert!(Talker::new("ECC").is_none());
    assert_eq!(Talker::ECDIS.as_str(), "EC");
}

// --- criterion 9: carrying over ------------------------------------------------------------------------------------------

fn bwc_with(change: impl FnOnce(&mut crate::nmea0183::parse::WaypointBearingData)) -> Bwc {
    let Sentence::Bwc(mut b) = decode(BWC) else {
        panic!()
    };
    let Validity::Valid(data) = &mut b.status else {
        panic!()
    };
    change(data);
    b
}

#[test]
fn a_position_that_rounds_up_carries_into_the_degree() {
    let b = bwc_with(|d| {
        d.position = Some(Position::from_degrees(0.999_999_9, -0.999_999_9).unwrap());
    });
    let text = bwc(ec(), &b).unwrap();
    assert!(text.contains(",0100.0000,N,00100.0000,W,"), "{text}");
    let b = bwc_with(|d| {
        d.position = Some(Position::from_degrees(-89.999_999_9, 179.999_999_9).unwrap());
    });
    let text = bwc(ec(), &b).unwrap();
    assert!(text.contains(",9000.0000,S,18000.0000,E,"), "{text}");
}

#[test]
fn the_equator_and_the_meridian_are_north_and_east() {
    let b = bwc_with(|d| d.position = Some(Position::from_degrees(0.0, 0.0).unwrap()));
    assert!(
        bwc(ec(), &b)
            .unwrap()
            .contains(",0000.0000,N,00000.0000,E,")
    );
    let b = bwc_with(|d| d.position = Some(Position::from_degrees(-0.0, -0.0).unwrap()));
    assert!(
        bwc(ec(), &b)
            .unwrap()
            .contains(",0000.0000,N,00000.0000,E,")
    );
    let b = bwc_with(|d| {
        d.position = Some(Position::from_degrees(-0.000_000_1, -0.000_000_1).unwrap())
    });
    assert!(
        bwc(ec(), &b)
            .unwrap()
            .contains(",0000.0000,N,00000.0000,E,")
    );
}

#[test]
fn a_time_that_rounds_up_carries_into_the_minute_the_hour_and_the_day() {
    let at = |hour, minute, second| {
        let b = bwc_with(|d| {
            d.time = Some(UtcTime {
                hour,
                minute,
                second,
            });
        });
        bwc(ec(), &b).unwrap()
    };
    assert!(at(12, 34, 59.999).contains(",123500.00,"));
    assert!(at(12, 59, 59.999).contains(",130000.00,"));
    assert!(at(23, 59, 59.999).contains(",000000.00,"));
    assert!(at(0, 0, 0.0).contains(",000000.00,"));
    assert!(at(1, 2, 3.456).contains(",010203.46,"));
}

#[test]
fn a_bearing_that_rounds_up_to_360_is_zero() {
    let r = rmb_with(|d| d.bearing = Some(geodesy::Angle::from_degrees(359.96)));
    assert!(rmb(ec(), &r).unwrap().contains(",0.0,5.5,V,A*"));
    let r = rmb_with(|d| d.bearing = Some(geodesy::Angle::from_degrees(359.94)));
    assert!(rmb(ec(), &r).unwrap().contains(",359.9,5.5,V,A*"));
    let r = rmb_with(|d| d.bearing = Some(geodesy::Angle::from_degrees(-0.04)));
    assert!(rmb(ec(), &r).unwrap().contains(",0.0,5.5,V,A*"));
    let r = rmb_with(|d| d.bearing = Some(geodesy::Angle::from_degrees(725.0)));
    assert!(rmb(ec(), &r).unwrap().contains(",5.0,5.5,V,A*"));
}

#[test]
fn a_distance_is_in_nautical_miles_to_a_thousandth() {
    let r = rmb_with(|d| d.range = Some(1852.0 * 0.123_4));
    assert!(rmb(ec(), &r).unwrap().contains(",0.123,123.4,"));
    let r = rmb_with(|d| d.range = Some(0.0));
    assert!(rmb(ec(), &r).unwrap().contains(",0.000,123.4,"));
}

#[test]
fn a_bearing_has_its_reference_letter() {
    let Sentence::Apb(mut a) = decode(APB) else {
        panic!()
    };
    let Validity::Valid(data) = &mut a.status else {
        panic!()
    };
    data.heading_to_steer = Some(Bearing {
        angle: geodesy::Angle::from_degrees(270.0),
        reference: BearingReference::True,
    });
    data.cross_track = Some(CrossTrack {
        distance: 1852.0 * 2.0,
        steer: Some(Steer::Left),
    });
    let text = apb(ec(), &a).unwrap();
    assert!(text.contains(",2.000,L,N,"), "{text}");
    assert!(text.contains(",270.0,T*"), "{text}");
}

// --- criterion 10: round trip -----------------------------------------------------------------------------------------------

proptest! {
    #[test]
    fn an_apb_survives_a_trip_through_the_encoder(
        xte in 0.0f64..500.0,
        left in any::<bool>(),
        arrival in prop::option::of(any::<bool>()),
        bearings in prop::array::uniform3(0.0f64..359.99),
        magnetic in prop::array::uniform3(any::<bool>()),
    ) {
        let letter = |m: bool| if m { "M" } else { "T" };
        let flag = |f: Option<bool>| match f { Some(true) => "A", Some(false) => "V", None => "" };
        let body = format!(
            "GPAPB,A,A,{xte:.4},{},N,{},{},{:.2},{},DEST,{:.2},{},{:.2},{}",
            if left { "L" } else { "R" },
            flag(arrival),
            flag(arrival.map(|a| !a)),
            bearings[0], letter(magnetic[0]),
            bearings[1], letter(magnetic[1]),
            bearings[2], letter(magnetic[2]),
        );
        let Sentence::Apb(first) = decode(&body) else { panic!() };
        let text = apb(Talker::ECDIS, &first).unwrap();
        let Sentence::Apb(second) = parse(&text).unwrap() else { panic!() };
        let (Validity::Valid(a), Validity::Valid(b)) = (&first.status, &second.status) else { panic!() };
        let (ca, cb) = (a.cross_track.unwrap(), b.cross_track.unwrap());
        prop_assert!((ca.distance - cb.distance).abs() <= 1852.0 * 0.0005 + 1e-9);
        prop_assert_eq!(ca.steer, cb.steer);
        prop_assert_eq!(a.arrival_circle_entered, b.arrival_circle_entered);
        prop_assert_eq!(a.perpendicular_passed, b.perpendicular_passed);
        for (x, y) in [
            (a.bearing_origin_to_destination, b.bearing_origin_to_destination),
            (a.bearing_to_destination, b.bearing_to_destination),
            (a.heading_to_steer, b.heading_to_steer),
        ] {
            let (x, y) = (x.unwrap(), y.unwrap());
            prop_assert_eq!(x.reference, y.reference);
            let diff = (x.angle.degrees() - y.angle.degrees()).abs();
            prop_assert!(diff <= 0.0501 || (360.0 - diff) <= 0.0501, "{diff}");
        }
        // And writing it again changes nothing.
        let Sentence::Apb(again) = parse(&text).unwrap() else { panic!() };
        prop_assert_eq!(apb(Talker::ECDIS, &again).unwrap(), text);
    }

    #[test]
    fn a_bwc_survives_a_trip_through_the_encoder(
        lat in -89.99f64..89.99,
        lon in -179.99f64..179.99,
        hour in 0u8..24,
        minute in 0u8..60,
        second in 0.0f64..59.99,
        distance in 0.0f64..5000.0,
    ) {
        let b = bwc_with(|d| {
            d.position = Some(Position::from_degrees(lat, lon).unwrap());
            d.time = Some(UtcTime { hour, minute, second });
            d.distance = Some(distance * 1852.0);
        });
        let text = bwc(Talker::ECDIS, &b).unwrap();
        let Sentence::Bwc(back) = parse(&text).unwrap() else { panic!() };
        let Validity::Valid(data) = back.status else { panic!() };
        let position = data.position.unwrap();
        // 0.0001 minute is 1.7e-6 degrees.
        prop_assert!((position.latitude_degrees() - lat).abs() < 2e-6);
        prop_assert!((position.longitude_degrees() - lon).abs() < 2e-6);
        let time = data.time.unwrap();
        prop_assert_eq!((time.hour, time.minute), (hour, minute));
        prop_assert!((time.second - second).abs() <= 0.0051);
        prop_assert!((data.distance.unwrap() - distance * 1852.0).abs() <= 1852.0 * 0.0005 + 1e-6);
        let Sentence::Bwc(again) = parse(&text).unwrap() else { panic!() };
        prop_assert_eq!(bwc(Talker::ECDIS, &again).unwrap(), text);
    }
}

proptest! {
    /// What the fuzz target does, over mutations of the golden sentences: whatever decodes and is
    /// written is written as a valid sentence of the same kind.
    #[test]
    fn whatever_decodes_is_written_as_a_valid_sentence_of_the_same_kind(
        which in 0usize..7,
        field in 0usize..16,
        garbage in "[ -~]{0,12}",
    ) {
        let body = [APB, RMB, XTE, BWC, BWR, BOD, WPL][which];
        let mut fields: Vec<String> = body.split(',').map(str::to_string).collect();
        let index = 1 + field % (fields.len() - 1);
        fields[index] = garbage.replace(['*', '$', '!', '\\'], "");
        let mutated = fields.join(",");
        let Ok(decoded) = parse(&sentence(&mutated)) else { return Ok(()); };
        let written = match &decoded {
            Sentence::Apb(s) => apb(ec(), s),
            Sentence::Rmb(s) => rmb(ec(), s),
            Sentence::Xte(s) => xte(ec(), s),
            Sentence::Bwc(s) => bwc(ec(), s),
            Sentence::Bwr(s) => bwr(ec(), s),
            Sentence::Bod(s) => bod(ec(), s),
            Sentence::Wpl(s) => wpl(ec(), s),
            _ => return Ok(()),
        };
        let Ok(written) = written else { return Ok(()); };
        prop_assert!(written.len() <= MAX_OUTPUT_LEN);
        prop_assert!(crate::nmea0183::validate(&written).is_ok());
        let again = parse(&written).unwrap();
        prop_assert_eq!(std::mem::discriminant(&again), std::mem::discriminant(&decoded));
    }
}

// SPEC-0022: an APB with a mode is written with it; one without keeps its 14 fields.
#[test]
fn apb_writes_the_mode_it_has() {
    for (body, mode) in [
        ("ECAPB,A,A,,,N,,,,,,,,,", false),
        ("ECAPB,A,A,,,N,,,,,,,,,,D", true),
    ] {
        let Sentence::Apb(a) = decode(body) else {
            panic!("an APB from {body}");
        };
        let text = apb(ec(), &a).unwrap();
        assert_eq!(text, sentence(body), "mode {mode}");
    }
}
