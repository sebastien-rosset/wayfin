//! Tests for SPEC-0070 criteria 1 to 7, group D: inland waterways and aids to navigation.

use super::super::tests::*;
use super::super::*;
use super::*;
use crate::nmea0183::ais::tests::W;

fn sample(carrier: Carrier, area: u16, function: u8, bits: W) -> Sample {
    Sample {
        carrier,
        area,
        function,
        bits,
    }
}

pub(in super::super) fn samples() -> Vec<Sample> {
    vec![
        sample(BROADCAST, 200, 10, ship_bits()),
        sample(ADDRESSED, 200, 21, arrival_bits()),
        sample(ADDRESSED, 200, 22, answer_bits()),
        sample(BROADCAST, 200, 23, warning_bits()),
        sample(BROADCAST, 200, 24, levels_bits()),
        sample(BROADCAST, 200, 40, signal_bits(123_456_707)),
        sample(ADDRESSED, 200, 55, persons_bits(12, 345, 6)),
        sample(ADDRESSED, 235, 10, aid_bits()),
        sample(BROADCAST, 235, 10, aid_bits()),
        sample(ADDRESSED, 250, 10, aid_bits()),
        sample(BROADCAST, 250, 10, aid_bits()),
    ]
}

fn inland_time(month: u8, day: u8, hour: u8, minute: u8) -> InlandTime {
    InlandTime {
        year: None,
        moment: month_day_time(month, day, hour, minute),
    }
}

// --- an inland ship -------------------------------------------------------------------------------

fn ship_bits() -> W {
    let mut w = W::default();
    w.t("02325678", 8).u(1100, 13).u(114, 10).u(8010, 14);
    w.u(1, 3).u(275, 11).u(2, 2).u(1, 1).u(0, 1).u(1, 1);
    w
}

fn ship(bits: W) -> InlandShip {
    match sample(BROADCAST, 200, 10, W::default()).with(bits) {
        Some(Application::InlandShip(ship)) => ship,
        other => panic!("not an inland ship: {other:?}"),
    }
}

#[test]
fn an_inland_ship_gives_every_field() {
    let expected = InlandShip {
        number: Some("02325678".into()),
        length: Some(110.0),
        beam: Some(11.4),
        ship_type: Some(8010),
        hazard: Some(1),
        draught: Some(2.75),
        loaded: Some(true),
        good_speed: true,
        good_course: false,
        good_heading: true,
    };
    assert_eq!(ship(ship_bits()), expected);
    sample(BROADCAST, 200, 10, ship_bits()).check_length(8);

    let mut w = W::default();
    w.t("", 8).u(0, 37).u(5, 3).u(0, 11).u(0, 2).u(0, 3);
    let nothing = InlandShip {
        number: None,
        length: None,
        beam: None,
        ship_type: None,
        hazard: None,
        draught: None,
        loaded: None,
        good_speed: false,
        good_course: false,
        good_heading: false,
    };
    assert_eq!(ship(w), nothing);
}

#[test]
fn the_limits_of_an_inland_ship() {
    let with = |start, len, value| ship(change(ship_bits(), start, len, value));
    assert_eq!(with(48, 13, 8000).length, Some(800.0));
    assert_eq!(with(48, 13, 8001).length, None);
    assert_eq!(with(61, 10, 1000).beam, Some(100.0));
    assert_eq!(with(61, 10, 1001).beam, None);
    assert_eq!(with(85, 3, 0).hazard, Some(0));
    assert_eq!(with(85, 3, 4).hazard, Some(4));
    assert_eq!(with(88, 11, 2000).draught, Some(20.0));
    assert_eq!(with(88, 11, 2001).draught, None);
    assert_eq!(with(99, 2, 1).loaded, Some(false));
    assert_eq!(with(99, 2, 3).loaded, None);
    let course = change(change(ship_bits(), 101, 1, 0), 102, 1, 1);
    let course = ship(course);
    assert!(!course.good_speed && course.good_course);
}

// --- arrivals -------------------------------------------------------------------------------------

fn place_bits() -> W {
    let mut w = W::default();
    w.t("NL", 2)
        .t("RTM", 3)
        .t("12345", 5)
        .t("TERM1", 5)
        .t("00678", 5);
    w.u(7, 4).u(17, 5).u(13, 5).u(42, 6);
    w
}

fn arrival_bits() -> W {
    let mut w = place_bits();
    w.u(2, 3).u(1234, 12);
    w
}

fn answer_bits() -> W {
    let mut w = place_bits();
    w.u(1, 2);
    w
}

fn no_place_bits() -> W {
    let mut w = W::default();
    w.t("", 20).u(0, 9).u(24, 5).u(60, 6);
    w
}

fn inland_place() -> InlandPlace {
    InlandPlace {
        country: Some("NL".into()),
        location: Some("RTM".into()),
        section: Some("12345".into()),
        terminal: Some("TERM1".into()),
        hectometre: Some("00678".into()),
    }
}

const NO_PLACE: InlandPlace = InlandPlace {
    country: None,
    location: None,
    section: None,
    terminal: None,
    hectometre: None,
};

#[test]
fn an_arrival_gives_every_field() {
    let message = sample(ADDRESSED, 200, 21, arrival_bits());
    let arrival = |bits| match message.with(bits) {
        Some(Application::Arrival(arrival)) => *arrival,
        other => panic!("not an arrival: {other:?}"),
    };
    let expected = Arrival {
        place: inland_place(),
        time: inland_time(7, 17, 13, 42),
        tugs: Some(2),
        air_draught: Some(12.34),
    };
    assert_eq!(arrival(arrival_bits()), expected);
    message.check_length(5);

    let mut w = no_place_bits();
    w.u(7, 3).u(0, 12);
    let nothing = Arrival {
        place: NO_PLACE,
        time: InlandTime::default(),
        tugs: None,
        air_draught: None,
    };
    assert_eq!(arrival(w), nothing);
    let draught = |raw| arrival(change(arrival_bits(), 143, 12, raw)).air_draught;
    assert_eq!(draught(4000), Some(40.0));
    assert_eq!(draught(4001), None);
}

#[test]
fn the_answer_to_an_arrival_gives_every_field() {
    let message = sample(ADDRESSED, 200, 22, answer_bits());
    let expected = ArrivalAnswer {
        place: inland_place(),
        time: inland_time(7, 17, 13, 42),
        state: Some(1),
    };
    let expected = Application::ArrivalAnswer(Box::new(expected));
    assert_eq!(message.read(), Some(expected));
    message.check_length(2);

    let mut w = no_place_bits();
    w.u(3, 2);
    let nothing = ArrivalAnswer {
        place: NO_PLACE,
        time: InlandTime::default(),
        state: None,
    };
    let nothing = Application::ArrivalAnswer(Box::new(nothing));
    assert_eq!(message.with(w), Some(nothing));
}

// --- a warning ------------------------------------------------------------------------------------

fn warning_bits() -> W {
    let mut w = W::default();
    w.u(26, 8).u(7, 4).u(17, 5);
    w.u(27, 8).u(8, 4).u(18, 5);
    w.u(13, 5).u(42, 6).u(14, 5).u(43, 6);
    w.i(-15_000_003, 28).i(20_000_001, 27);
    w.i(-15_000_004, 28).i(20_000_002, 27);
    w.u(1, 4)
        .u(0b1_0000_0111, 9)
        .u(0b0_1111_1101, 9)
        .u(3, 2)
        .u(3, 4);
    w
}

fn warning(bits: W) -> InlandWarning {
    match sample(BROADCAST, 200, 23, W::default()).with(bits) {
        Some(Application::InlandWarning(warning)) => *warning,
        other => panic!("not a warning: {other:?}"),
    }
}

#[test]
fn a_warning_gives_every_field() {
    let expected = InlandWarning {
        start: InlandTime {
            year: Some(2026),
            ..inland_time(7, 17, 13, 42)
        },
        end: InlandTime {
            year: Some(2027),
            ..inland_time(8, 18, 14, 43)
        },
        area: [
            place(20_000_001.0 / 600_000.0, -15_000_003.0 / 600_000.0),
            place(20_000_002.0 / 600_000.0, -15_000_004.0 / 600_000.0),
        ],
        kind: Some(1),
        // A sign and a size, with no sign given to either.
        lowest_as_sent: Some(0x107),
        highest_as_sent: Some(0xFD),
        strength: Some(3),
        wind_direction: degrees(90.0),
    };
    assert_eq!(warning(warning_bits()), expected);
    sample(BROADCAST, 200, 23, warning_bits()).check_length(6);

    let mut w = W::default();
    w.u(0, 34).u(24, 5).u(60, 6).u(24, 5).u(60, 6);
    for _ in 0..2 {
        w.i(181 * 600_000, 28).i(91 * 600_000, 27);
    }
    w.u(0, 4).u(511, 9).u(255, 9).u(0, 2).u(0, 4);
    let nothing = InlandWarning {
        start: InlandTime::default(),
        end: InlandTime::default(),
        area: [None; 2],
        kind: None,
        lowest_as_sent: None,
        highest_as_sent: None,
        strength: None,
        wind_direction: None,
    };
    assert_eq!(warning(w), nothing);
    // Beyond 253, with either sign, is a value.
    for raw in [254, 510] {
        let beyond = warning(change(warning_bits(), 170, 9, raw)).lowest_as_sent;
        assert_eq!(beyond, Some(raw as u16));
    }
}

#[test]
fn the_winds_of_a_warning() {
    let wind = |raw| warning(change(warning_bits(), 190, 4, raw)).wind_direction;
    assert_eq!(wind(1), degrees(0.0));
    assert_eq!(wind(8), degrees(315.0));
    assert_eq!(wind(9), None);
    let message = sample(BROADCAST, 200, 23, W::default());
    for (start, len, value) in [(0, 8, 56), (17, 8, 255), (8, 4, 13), (34, 5, 25)] {
        assert_eq!(
            message.with(change(warning_bits(), start, len, value)),
            None
        );
    }
    assert_eq!(
        warning(change(warning_bits(), 0, 8, 55)).start.year,
        Some(2055)
    );
}

// --- water levels ---------------------------------------------------------------------------------

fn gauge(number: u64, level: u64) -> W {
    let mut w = W::default();
    w.u(number, 11).u(level, 14);
    w
}

fn levels_bits() -> W {
    let mut w = W::default();
    w.t("DE", 2);
    for gauge in [
        gauge(123, 0x22D7),
        gauge(0, 0),
        gauge(124, 727),
        gauge(125, 0),
    ] {
        w.0.extend(&gauge.0);
    }
    w
}

#[test]
fn water_levels_give_every_field() {
    let number = |number, level_as_sent| Gauge {
        number,
        level_as_sent,
    };
    let expected = InlandLevels {
        country: Some("DE".into()),
        gauges: vec![
            // +727 cm by one reference and -727 cm by the other.
            number(Some(123), Some(0x22D7)),
            number(None, None),
            number(Some(124), Some(727)),
            number(Some(125), None),
        ],
    };
    let message = sample(BROADCAST, 200, 24, levels_bits());
    assert_eq!(message.read(), Some(Application::InlandLevels(expected)));

    let mut country = W::default();
    country.t("", 2);
    let count = |application: &Application| match application {
        Application::InlandLevels(levels) => {
            assert_eq!(levels.country, None);
            levels.gauges.len()
        }
        other => panic!("not water levels: {other:?}"),
    };
    sample(BROADCAST, 200, 24, country).check_parts(&gauge(123, 727), 4, count);
}

// --- a signal -------------------------------------------------------------------------------------

fn signal_bits(lights: u64) -> W {
    let mut w = W::default();
    w.i(-15_000_003, 28).i(20_000_001, 27);
    w.u(3, 4).u(35, 9).u(2, 3).u(lights, 30);
    w
}

fn signal(bits: W) -> InlandSignal {
    match sample(BROADCAST, 200, 40, W::default()).with(bits) {
        Some(Application::InlandSignal(signal)) => signal,
        other => panic!("not a signal: {other:?}"),
    }
}

#[test]
fn an_inland_signal_gives_every_field() {
    let expected = InlandSignal {
        position: place(20_000_001.0 / 600_000.0, -15_000_003.0 / 600_000.0),
        form: Some(3),
        orientation: degrees(35.0),
        direction: Some(2),
        lights: [1, 2, 3, 4, 5, 6, 7, 0, 7],
    };
    assert_eq!(signal(signal_bits(123_456_707)), expected);
    sample(BROADCAST, 200, 40, signal_bits(123_456_707)).check_length(11);

    let mut w = W::default();
    w.i(181 * 600_000, 28).i(91 * 600_000, 27);
    w.u(0, 4).u(511, 9).u(0, 3).u(0, 30);
    let nothing = InlandSignal {
        position: None,
        form: None,
        orientation: None,
        direction: None,
        lights: [0; 9],
    };
    assert_eq!(signal(w), nothing);
    assert_eq!(signal(change(signal_bits(0), 55, 4, 15)).form, None);
}

#[test]
fn the_lights_of_a_signal_are_nine_digits() {
    assert_eq!(signal(signal_bits(5)).lights, [0, 0, 0, 0, 0, 0, 0, 0, 5]);
    assert_eq!(signal(signal_bits(999_999_999)).lights, [9; 9]);
    let message = sample(BROADCAST, 200, 40, W::default());
    assert_eq!(message.with(signal_bits(1_000_000_000)), None);
}

// --- persons and aids -----------------------------------------------------------------------------

fn persons_bits(crew: u64, passengers: u64, personnel: u64) -> W {
    let mut w = W::default();
    w.u(crew, 8).u(passengers, 13).u(personnel, 8);
    w
}

#[test]
fn persons_on_an_inland_ship() {
    let message = sample(ADDRESSED, 200, 55, persons_bits(12, 345, 6));
    message.check_length(51);
    let persons = |bits| match message.with(bits) {
        Some(Application::InlandPersons(persons)) => persons,
        other => panic!("not persons: {other:?}"),
    };
    let expected = |crew, passengers, personnel| InlandPersons {
        crew,
        passengers,
        personnel,
    };
    let some = expected(Some(12), Some(345), Some(6));
    assert_eq!(persons(persons_bits(12, 345, 6)), some);
    let none = expected(None, None, None);
    assert_eq!(persons(persons_bits(255, 8191, 255)), none);
    let most = expected(Some(254), Some(8190), Some(254));
    assert_eq!(persons(persons_bits(254, 8190, 254)), most);
    let nobody = expected(Some(0), Some(0), Some(0));
    assert_eq!(persons(persons_bits(0, 0, 0)), nobody);
}

fn aid_bits() -> W {
    let mut w = W::default();
    w.u(251, 10).u(100, 10).u(720, 10);
    w.u(2, 2).u(1, 2).u(1, 1).u(0b1000_0101, 8).u(0, 1);
    w
}

#[test]
fn the_state_of_an_aid() {
    for area in [235, 250] {
        for carrier in [ADDRESSED, BROADCAST] {
            let message = sample(carrier, area, 10, aid_bits());
            let aid = |bits| match message.with(bits) {
                Some(Application::AidState(state)) => state,
                other => panic!("not the state of an aid: {other:?}"),
            };
            let expected = AidState {
                supply: Some(12.55),
                other_voltages: [Some(5.0), Some(36.0)],
                racon: 2,
                light: 1,
                alarm: true,
                inputs: 0b1000_0101,
                off_position: false,
            };
            assert_eq!(aid(aid_bits()), expected);
            message.check_length(4);

            let mut w = W::default();
            w.u(0, 10).u(0, 10).u(721, 10).u(0, 13).u(1, 1);
            let nothing = AidState {
                supply: None,
                other_voltages: [None; 2],
                racon: 0,
                light: 0,
                alarm: false,
                inputs: 0,
                off_position: true,
            };
            assert_eq!(aid(w), nothing);
        }
    }
}
