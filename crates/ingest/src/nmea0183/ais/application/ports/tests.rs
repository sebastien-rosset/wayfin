//! Tests for SPEC-0070 criteria 1 to 7, group C: ports and ships.

use super::super::tests::*;
use super::super::*;
use super::*;
use crate::nmea0183::ais::tests::W;

fn sample(carrier: Carrier, function: u8, bits: W) -> Sample {
    Sample {
        carrier,
        area: 1,
        function,
        bits,
    }
}

pub(in super::super) fn samples() -> Vec<Sample> {
    vec![
        sample(ADDRESSED, 12, cargo_and_ports_bits()),
        sample(ADDRESSED, 14, join(date(), older_place())),
        sample(BROADCAST, 15, number(123, 11)),
        sample(ADDRESSED, 16, number(1234, 13)),
        sample(BROADCAST, 16, number(1234, 13)),
        sample(BROADCAST, 17, target(0, 244_123_456)),
        sample(ADDRESSED, 18, entry_bits()),
        sample(ADDRESSED, 20, berth_bits(1)),
        sample(BROADCAST, 24, details_bits()),
        sample(ADDRESSED, 25, join(amount(), item(1, 1234))),
        sample(ADDRESSED, 32, join(date(), newer_place())),
        sample(ADDRESSED, 40, number(1234, 13)),
    ]
}

fn number(value: u64, len: usize) -> W {
    let mut w = W::default();
    w.u(value, len);
    w
}

fn join(mut first: W, second: W) -> W {
    first.0.extend(&second.0);
    first
}

fn time(hour: u8, minute: u8) -> Moment {
    Moment {
        hour: Some(hour),
        minute: Some(minute),
        ..Moment::default()
    }
}

// --- dangerous cargo ------------------------------------------------------------------------------

fn cargo_and_ports_bits() -> W {
    let mut w = W::default();
    w.t("NLRTM", 5).u(7, 4).u(17, 5).u(13, 5).u(42, 6);
    w.t("BEANR", 5).u(8, 4).u(18, 5).u(14, 5).u(43, 6);
    w.t("METHANOL", 20)
        .t("3.2", 4)
        .u(1230, 13)
        .u(500, 10)
        .u(2, 2);
    w
}

#[test]
fn cargo_and_ports_gives_every_field() {
    let message = sample(ADDRESSED, 12, cargo_and_ports_bits());
    let expected = CargoAndPorts {
        last_port: Some("NLRTM".into()),
        last_time: month_day_time(7, 17, 13, 42),
        next_port: Some("BEANR".into()),
        next_time: month_day_time(8, 18, 14, 43),
        main_good: Some("METHANOL".into()),
        category: Some("3.2".into()),
        un_number: Some(1230),
        amount: Some(500_000.0),
    };
    let expected = Application::CargoAndPorts(Box::new(expected));
    assert_eq!(message.read(), Some(expected));
    message.check_length(3);

    let mut w = W::default();
    for _ in 0..2 {
        w.t("", 5).u(0, 4).u(0, 5).u(24, 5).u(60, 6);
    }
    w.t("", 24).u(0, 13).u(500, 10).u(0, 2);
    let nothing = CargoAndPorts {
        last_port: None,
        last_time: Moment::default(),
        next_port: None,
        next_time: Moment::default(),
        main_good: None,
        category: None,
        un_number: None,
        amount: None,
    };
    let nothing = Application::CargoAndPorts(Box::new(nothing));
    assert_eq!(message.with(w), Some(nothing));
}

fn amount() -> W {
    let mut w = W::default();
    w.u(3, 2).u(5, 10);
    w
}

fn item(rules: u64, detail: u64) -> W {
    let mut w = W::default();
    w.u(rules, 4).u(detail, 13);
    w
}

fn cargo(bits: W) -> Cargo {
    match sample(ADDRESSED, 25, W::default()).with(bits) {
        Some(Application::Cargo(cargo)) => cargo,
        other => panic!("not cargo: {other:?}"),
    }
}

#[test]
fn cargo_gives_every_field() {
    let expected = Cargo {
        amount: Some(5_000_000.0),
        items: vec![
            CargoItem {
                rules: Some(1),
                detail: Some(1234),
            },
            CargoItem {
                rules: None,
                detail: None,
            },
            CargoItem {
                rules: Some(15),
                detail: None,
            },
        ],
    };
    let items = join(join(item(1, 1234), item(0, 0)), item(15, 0));
    assert_eq!(cargo(join(amount(), items)), expected);
    let amount_of = |unit: u64, amount: u64| {
        let mut w = W::default();
        w.u(unit, 2).u(amount, 10);
        cargo(join(w, item(1, 1))).amount
    };
    assert_eq!(amount_of(1, 1023), Some(1023.0));
    assert_eq!(amount_of(2, 7), Some(7000.0));
    assert_eq!(amount_of(0, 7), None);
    assert_eq!(amount_of(2, 0), None);
}

#[test]
fn a_message_has_up_to_28_cargoes() {
    let message = sample(ADDRESSED, 25, amount());
    message.check_parts(&item(1, 1234), 28, |application| match application {
        Application::Cargo(cargo) => cargo.items.len(),
        other => panic!("not cargo: {other:?}"),
    });
}

// --- the tide -------------------------------------------------------------------------------------

fn date() -> W {
    let mut w = W::default();
    w.u(7, 4).u(17, 5);
    w
}

fn older_place() -> W {
    let mut w = W::default();
    w.i(20_000_001, 27).i(-15_000_003, 28);
    w.u(13, 5).u(42, 6).u(14, 5).u(43, 6).u(230, 9).u(12, 7);
    w
}

fn newer_place() -> W {
    let mut w = W::default();
    w.i(-1_500_003, 25).i(2_000_001, 24);
    w.u(13, 5).u(42, 6).u(14, 5).u(43, 6).u(230, 9).u(12, 8);
    w
}

fn window(function: u8, bits: W) -> TidalWindow {
    match sample(ADDRESSED, function, W::default()).with(bits) {
        Some(Application::TidalWindow(window)) => window,
        other => panic!("not a tidal window: {other:?}"),
    }
}

#[test]
fn a_tidal_window_gives_every_field() {
    let expected = |position| TidalWindow {
        date: Moment {
            month: Some(7),
            day: Some(17),
            ..Moment::default()
        },
        places: vec![TidalPlace {
            position,
            from: time(13, 42),
            to: time(14, 43),
            current_direction: degrees(230.0),
            current_speed: exact(1.2 * KNOT),
        }],
    };
    let older = expected(place(20_000_001.0 / 600_000.0, -15_000_003.0 / 600_000.0));
    assert_eq!(window(14, join(date(), older_place())), older);
    let newer = expected(place(2_000_001.0 / 60_000.0, -1_500_003.0 / 60_000.0));
    assert_eq!(window(32, join(date(), newer_place())), newer);

    let count = |application: &Application| match application {
        Application::TidalWindow(window) => window.places.len(),
        other => panic!("not a tidal window: {other:?}"),
    };
    sample(ADDRESSED, 14, date()).check_parts(&older_place(), 3, count);
    sample(ADDRESSED, 32, date()).check_parts(&newer_place(), 3, count);
}

#[test]
fn a_tidal_window_without_values() {
    let nothing = TidalWindow {
        date: Moment::default(),
        places: vec![TidalPlace {
            position: None,
            from: Moment::default(),
            to: Moment::default(),
            current_direction: None,
            current_speed: None,
        }],
    };
    let mut older = number(0, 9);
    older.i(91 * 600_000, 27).i(181 * 600_000, 28);
    older
        .u(24, 5)
        .u(60, 6)
        .u(24, 5)
        .u(60, 6)
        .u(360, 9)
        .u(127, 7);
    assert_eq!(window(14, older), nothing);
    let mut newer = number(0, 9);
    newer.i(181 * 60_000, 25).i(91 * 60_000, 24);
    newer
        .u(24, 5)
        .u(60, 6)
        .u(24, 5)
        .u(60, 6)
        .u(360, 9)
        .u(255, 8);
    assert_eq!(window(32, newer), nothing);
}

#[test]
fn the_limits_of_a_tidal_window() {
    let speed = |function, start, len, raw| {
        let place = if function == 14 {
            older_place()
        } else {
            newer_place()
        };
        window(function, change(join(date(), place), start, len, raw)).places[0].current_speed
    };
    assert_eq!(speed(14, 95, 7, 126), exact(12.6 * KNOT));
    assert_eq!(speed(32, 89, 8, 250), exact(25.0 * KNOT));
    assert_eq!(speed(32, 89, 8, 251), or_more(25.1 * KNOT));
    assert_eq!(speed(32, 89, 8, 252), None);
    let older = sample(ADDRESSED, 14, W::default());
    for (start, len, value) in [(9, 27, 90 * 600_000 + 1), (36, 28, 180 * 600_000 + 1)] {
        let bits = change(join(date(), older_place()), start, len, value);
        assert_eq!(older.with(bits), None);
    }
}

// --- one number -----------------------------------------------------------------------------------

#[test]
fn an_air_draught() {
    let message = sample(BROADCAST, 15, number(123, 11));
    message.check_length(5);
    let draught = |raw| match message.with(number(raw, 11)) {
        Some(Application::AirDraught(draught)) => draught,
        other => panic!("not an air draught: {other:?}"),
    };
    assert_eq!(draught(123), exact(12.3));
    assert_eq!(draught(0), None);
    assert_eq!(draught(2046), exact(204.6));
    assert_eq!(draught(2047), or_more(204.7));
}

#[test]
fn persons_on_board() {
    for (carrier, function, spare) in [(ADDRESSED, 16, 35), (BROADCAST, 16, 3), (ADDRESSED, 40, 3)]
    {
        let message = sample(carrier, function, number(1234, 13));
        message.check_length(spare);
        let persons = |raw| match message.with(number(raw, 13)) {
            Some(Application::Persons(persons)) => persons,
            other => panic!("not persons: {other:?}"),
        };
        assert_eq!(persons(1234), exact(1234.0));
        assert_eq!(persons(0), None);
        assert_eq!(persons(8190), exact(8190.0));
        assert_eq!(persons(8191), or_more(8191.0));
    }
}

// --- more about a ship ----------------------------------------------------------------------------

fn details_bits() -> W {
    let mut w = W::default();
    w.u(777, 10).u(1234, 13);
    w.t("NLRTM", 5).t("BEANR", 5).t("DEHAM", 5);
    (0..26).for_each(|index| {
        w.u(index % 4, 2);
    });
    w.u(7, 4)
        .u(12_345, 18)
        .u(77, 12)
        .t("A33A2CC", 7)
        .u(54_321, 18);
    w.u(1, 2).u(2, 2).u(1, 2).u(2, 2).u(2500, 14).u(23, 13);
    w
}

fn details(bits: W) -> ShipDetails {
    match sample(BROADCAST, 24, W::default()).with(bits) {
        Some(Application::ShipDetails(details)) => *details,
        other => panic!("not details of a ship: {other:?}"),
    }
}

#[test]
fn details_of_a_ship_give_every_field() {
    let mut equipment = [0; 25];
    for (index, state) in equipment.iter_mut().enumerate() {
        *state = (index % 4) as u8;
    }
    let expected = ShipDetails {
        linkage: 777,
        air_draught: exact(12.34),
        last_port: Some("NLRTM".into()),
        next_port: Some("BEANR".into()),
        second_port: Some("DEHAM".into()),
        equipment,
        ice_class: Some(7),
        horsepower: exact(12_345.0),
        vhf_channel: Some(77),
        ship_type: Some("A33A2CC".into()),
        gross_tonnage: exact(54_321.0),
        laden: Some(true),
        heavy_fuel_oil: Some(true),
        light_fuel_oil: Some(false),
        diesel_oil: Some(true),
        fuel: exact(2_500_000.0),
        persons: exact(23.0),
    };
    assert_eq!(details_bits().len(), 294);
    assert_eq!(details(details_bits()), expected);
    sample(BROADCAST, 24, details_bits()).check_length(10);
    assert_eq!(EQUIPMENT[13], "radar (ARPA)");
}

#[test]
fn details_of_a_ship_without_values() {
    let mut w = W::default();
    w.u(0, 23).t("", 15).u(0, 52);
    w.u(15, 4).u(262_143, 18).u(0, 12).t("", 7).u(262_143, 18);
    w.u(0, 2).u(0, 2).u(0, 2).u(0, 2).u(16_383, 14).u(0, 13);
    let expected = ShipDetails {
        linkage: 0,
        air_draught: None,
        last_port: None,
        next_port: None,
        second_port: None,
        equipment: [0; 25],
        ice_class: None,
        horsepower: None,
        vhf_channel: None,
        ship_type: None,
        gross_tonnage: None,
        laden: None,
        heavy_fuel_oil: None,
        light_fuel_oil: None,
        diesel_oil: None,
        fuel: None,
        persons: None,
    };
    assert_eq!(details(w), expected);
}

#[test]
fn the_limits_of_details_of_a_ship() {
    let with = |start, len, value| details(change(details_bits(), start, len, value));
    assert_eq!(with(10, 13, 8190).air_draught, exact(81.9));
    assert_eq!(with(10, 13, 8191).air_draught, or_more(81.91));
    assert_eq!(with(169, 18, 262_141).horsepower, exact(262_141.0));
    assert_eq!(with(169, 18, 262_142).horsepower, or_more(262_142.0));
    assert_eq!(with(241, 18, 262_142).gross_tonnage, or_more(262_142.0));
    assert_eq!(with(267, 14, 16_381).fuel, exact(16_381_000.0));
    assert_eq!(with(267, 14, 16_382).fuel, or_more(16_382_000.0));
    assert_eq!(with(281, 13, 8191).persons, or_more(8191.0));
    assert_eq!(with(259, 2, 2).laden, Some(false));
    assert_eq!(with(259, 2, 3).laden, None);
    assert_eq!(with(261, 2, 3).heavy_fuel_oil, None);
    assert_eq!(with(165, 4, 12).ice_class, Some(12));
}

// --- targets of a traffic centre ------------------------------------------------------------------

fn target_with(kind: u64, identity: impl Fn(&mut W)) -> W {
    let mut w = W::default();
    w.u(kind, 2);
    identity(&mut w);
    w.u(9, 4).i(2_000_001, 24).i(-1_500_003, 25);
    w.u(230, 9).u(42, 6).u(12, 8);
    assert_eq!(w.len(), 120);
    w
}

fn target(kind: u64, number: u64) -> W {
    target_with(kind, |w| {
        w.u(number, 42);
    })
}

fn targets(bits: W) -> Vec<CentreTarget> {
    match sample(BROADCAST, 17, W::default()).with(bits) {
        Some(Application::CentreTargets(targets)) => targets,
        other => panic!("not targets: {other:?}"),
    }
}

#[test]
fn targets_of_a_traffic_centre_give_every_field() {
    let named = |kind: u64, name: &'static str| {
        target_with(kind, move |w| {
            w.t(name, 7);
        })
    };
    let bits = [
        target(0, 244_123_456),
        target(1, 9_123_456),
        named(2, "PA1234"),
        named(3, "ECHO 7"),
    ]
    .into_iter()
    .reduce(join)
    .unwrap();
    let expected = [
        Identity::Mmsi(Mmsi(244_123_456)),
        Identity::Imo(9_123_456),
        Identity::CallSign(Some("PA1234".into())),
        Identity::Other(Some("ECHO 7".into())),
    ]
    .map(|identity| CentreTarget {
        identity,
        position: place(2_000_001.0 / 60_000.0, -1_500_003.0 / 60_000.0),
        course: degrees(230.0),
        second: Some(42),
        speed: Some(12.0 * KNOT),
    });
    assert_eq!(targets(bits), expected);
    let message = sample(BROADCAST, 17, W::default());
    message.check_parts(
        &target(0, 244_123_456),
        4,
        |application| match application {
            Application::CentreTargets(targets) => targets.len(),
            other => panic!("not targets: {other:?}"),
        },
    );
}

#[test]
fn a_target_without_values() {
    let mut w = W::default();
    w.u(3, 2).t("", 7).u(0, 4);
    w.i(91 * 60_000, 24)
        .i(181 * 60_000, 25)
        .u(360, 9)
        .u(60, 6)
        .u(255, 8);
    let expected = CentreTarget {
        identity: Identity::Other(None),
        position: None,
        course: None,
        second: None,
        speed: None,
    };
    assert_eq!(targets(w), [expected]);
    let last = change(target(3, 0), 106, 6, 59);
    assert_eq!(targets(last)[0].second, Some(59));
    let fast = change(target(3, 0), 112, 8, 254);
    assert_eq!(targets(fast)[0].speed, Some(254.0 * KNOT));
}

#[test]
fn a_number_that_nobody_can_have_is_another_message() {
    let message = sample(BROADCAST, 17, W::default());
    let read = |kind, number| message.with(target(kind, number)).is_some();
    assert!(read(0, 999_999_999));
    assert!(!read(0, 1_000_000_000));
    assert!(!read(0, (1 << 42) - 1));
    assert!(read(1, 9_999_999));
    assert!(!read(1, 10_000_000));
}

// --- entering a port ------------------------------------------------------------------------------

fn entry_bits() -> W {
    let mut w = W::default();
    w.u(777, 10).u(7, 4).u(17, 5).u(13, 5).u(42, 6);
    w.t("EAST BASIN 4", 20).t("NLRTM", 5);
    w.i(-1_500_003, 25).i(2_000_001, 24);
    w
}

#[test]
fn a_time_to_enter_a_port() {
    let message = sample(ADDRESSED, 18, entry_bits());
    let expected = PortEntry {
        linkage: 777,
        time: month_day_time(7, 17, 13, 42),
        berth: Some("EAST BASIN 4".into()),
        destination: Some("NLRTM".into()),
        position: place(2_000_001.0 / 60_000.0, -1_500_003.0 / 60_000.0),
    };
    let expected = Application::PortEntry(Box::new(expected));
    assert_eq!(message.read(), Some(expected));
    message.check_length(43);

    let mut w = W::default();
    w.u(0, 10).u(0, 4).u(0, 5).u(24, 5).u(60, 6).t("", 25);
    w.i(181 * 60_000, 25).i(91 * 60_000, 24);
    let nothing = PortEntry {
        linkage: 0,
        time: Moment::default(),
        berth: None,
        destination: None,
        position: None,
    };
    let nothing = Application::PortEntry(Box::new(nothing));
    assert_eq!(message.with(w), Some(nothing));
}

fn berth_bits(known: u64) -> W {
    let mut w = W::default();
    w.u(777, 10).u(123, 9).u(45, 8).u(2, 3);
    w.u(7, 4).u(17, 5).u(13, 5).u(42, 6).u(known, 1);
    (0..26).for_each(|index| {
        w.u(index % 3, 2);
    });
    w.t("EAST BASIN 4", 20);
    w.i(-1_500_003, 25).i(2_000_001, 24);
    w
}

fn berth(bits: W) -> Berth {
    match sample(ADDRESSED, 20, W::default()).with(bits) {
        Some(Application::Berth(berth)) => *berth,
        other => panic!("not a berth: {other:?}"),
    }
}

#[test]
fn a_berth_gives_every_field() {
    let mut services = [0; 26];
    for (index, service) in services.iter_mut().enumerate() {
        *service = (index % 3) as u8;
    }
    let expected = Berth {
        linkage: 777,
        length: exact(123.0),
        depth: exact(4.5),
        mooring: Some(2),
        time: month_day_time(7, 17, 13, 42),
        services: Some(services),
        name: Some("EAST BASIN 4".into()),
        position: place(2_000_001.0 / 60_000.0, -1_500_003.0 / 60_000.0),
    };
    assert_eq!(berth_bits(1).len(), 272);
    assert_eq!(berth(berth_bits(1)), expected);
    let unknown = Berth {
        services: None,
        ..expected
    };
    assert_eq!(berth(berth_bits(0)), unknown);
    sample(ADDRESSED, 20, berth_bits(1)).check_length(0);
    assert_eq!(SERVICES[1], "fuel");
    assert_eq!(SERVICES[5], "drinking water");
}

#[test]
fn a_berth_without_values_and_its_limits() {
    let mut w = W::default();
    w.u(0, 30)
        .u(0, 4)
        .u(0, 5)
        .u(24, 5)
        .u(60, 6)
        .u(0, 53)
        .t("", 20);
    w.i(181 * 60_000, 25).i(91 * 60_000, 24);
    let expected = Berth {
        linkage: 0,
        length: None,
        depth: None,
        mooring: None,
        time: Moment::default(),
        services: None,
        name: None,
        position: None,
    };
    assert_eq!(berth(w), expected);

    let with = |start, len, value| berth(change(berth_bits(1), start, len, value));
    assert_eq!(with(10, 9, 510).length, exact(510.0));
    assert_eq!(with(10, 9, 511).length, or_more(511.0));
    assert_eq!(with(19, 8, 254).depth, exact(25.4));
    assert_eq!(with(19, 8, 255).depth, or_more(25.5));
}
