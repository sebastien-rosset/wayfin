//! Tests for SPEC-0070 criteria 1 to 7 and 9, group A: weather and water.

use super::super::tests::*;
use super::super::*;
use super::*;
use crate::nmea0183::ais::tests::W;

const ZERO: f64 = 273.15;

fn sample(function: u8, bits: W) -> Sample {
    Sample {
        carrier: BROADCAST,
        area: 1,
        function,
        bits,
    }
}

pub(in super::super) fn samples() -> Vec<Sample> {
    let mut samples = vec![
        sample(11, older_bits()),
        sample(31, newer_bits()),
        sample(21, ship_bits()),
        sample(21, coded_bits()),
    ];
    samples.extend(
        sensor_reports()
            .into_iter()
            .map(|(bits, _)| sample(26, bits)),
    );
    samples
}

fn older_bits() -> W {
    let mut w = W::default();
    w.i(-2_000_001, 24).i(1_500_003, 25);
    w.u(17, 5).u(13, 5).u(42, 6);
    w.u(12, 7).u(19, 7).u(230, 9).u(241, 9);
    w.u(725, 11).u(81, 7).u(301, 10);
    w.u(213, 9).u(1, 2).u(123, 8).u(137, 9).u(2, 2);
    w.u(11, 8).u(91, 9);
    w.u(12, 8).u(92, 9).u(7, 5);
    w.u(13, 8).u(93, 9).u(9, 5);
    w.u(21, 8).u(5, 6).u(181, 9);
    w.u(14, 8).u(11, 6).u(191, 9);
    w.u(4, 4).u(263, 10).u(1, 3).u(351, 9).u(0, 2);
    w
}

fn weather(sample: &Sample, bits: W) -> Weather {
    match sample.with(bits) {
        Some(Application::Weather(weather)) => *weather,
        other => panic!("not weather: {other:?}"),
    }
}

#[test]
fn the_older_layout_gives_every_field() {
    let sample = sample(11, older_bits());
    let expected = Weather {
        position: place(-2_000_001.0 / 60_000.0, 1_500_003.0 / 60_000.0),
        accurate: None,
        time: day_time(17, 13, 42),
        wind: Wind {
            speed: exact(12.0 * KNOT),
            gust: exact(19.0 * KNOT),
            direction: degrees(230.0),
            gust_direction: degrees(241.0),
        },
        air_temperature: Some(12.5 + ZERO),
        humidity: Some(0.81),
        dew_point: Some(10.1 + ZERO),
        pressure: exact(101_300.0),
        pressure_trend: Some(Trend::Falling),
        visibility: exact(12.3 * 1852.0),
        water_level: Some(3.7),
        water_level_trend: Some(Trend::Rising),
        currents: [
            Current {
                depth: exact(0.0),
                speed: exact(1.1 * KNOT),
                direction: degrees(91.0),
            },
            Current {
                depth: exact(7.0),
                speed: exact(1.2 * KNOT),
                direction: degrees(92.0),
            },
            Current {
                depth: exact(9.0),
                speed: exact(1.3 * KNOT),
                direction: degrees(93.0),
            },
        ],
        waves: Waves {
            height: exact(2.1),
            period: Some(5.0),
            direction: degrees(181.0),
        },
        swell: Waves {
            height: exact(1.4),
            period: Some(11.0),
            direction: degrees(191.0),
        },
        sea_state: Some(4),
        water_temperature: Some(16.3 + ZERO),
        precipitation: Some(1),
        salinity: exact(35.1 * 0.001),
        ice: Some(0),
    };
    assert_eq!(weather(&sample, older_bits()), expected);
    sample.check_length(6);
}

/// Nothing but the depth of the current at the surface.
fn no_weather(accurate: Option<bool>) -> Weather {
    let current = Current {
        depth: None,
        speed: None,
        direction: None,
    };
    let waves = Waves {
        height: None,
        period: None,
        direction: None,
    };
    Weather {
        position: None,
        accurate,
        time: Moment::default(),
        wind: Wind {
            speed: None,
            gust: None,
            direction: None,
            gust_direction: None,
        },
        air_temperature: None,
        humidity: None,
        dew_point: None,
        pressure: None,
        pressure_trend: None,
        visibility: None,
        water_level: None,
        water_level_trend: None,
        currents: [
            Current {
                depth: exact(0.0),
                ..current
            },
            current,
            current,
        ],
        waves,
        swell: waves,
        sea_state: None,
        water_temperature: None,
        precipitation: None,
        salinity: None,
        ice: None,
    }
}

#[test]
fn the_older_layout_without_values() {
    // The highest number of every field, signed for the coordinates.
    let mut w = W::default();
    w.i(0x7F_FFFF, 24).i(0xFF_FFFF, 25);
    w.0.resize(290, true);
    assert_eq!(w.len(), 290);
    let sample = sample(11, older_bits());
    assert_eq!(weather(&sample, w), no_weather(None));
}

#[test]
fn zeros_for_what_a_station_does_not_measure_are_no_weather() {
    // As a station of the recordings sends it, with a few other bits: only the place and the time.
    for (function, whole, start, pressure, level) in [
        (11, older_bits(), 65, 125, 144),
        (31, newer_bits(), 66, 126, 145),
    ] {
        let message = sample(function, W::default());
        let len = whole.len();
        let mut zeros = W(whole.0);
        zeros.0.truncate(start);
        zeros.0.resize(len, false);
        let accurate = (function == 31).then_some(true);
        let zeros = || W(zeros.0.clone());
        for bits in [zeros(), change(zeros(), start, 7, 5)] {
            let found = weather(&message, bits);
            let expected = Weather {
                position: found.position,
                time: day_time(17, 13, 42),
                ..no_weather(accurate)
            };
            assert_eq!(found, expected);
            assert!(found.position.is_some());
        }
        // Either of them alone is a value.
        let real = weather(&message, change(zeros(), pressure, 9, 214));
        assert_eq!(real.water_level, Some(-10.0));
        let real = weather(
            &message,
            change(zeros(), level + if function == 31 { 3 } else { 0 }, 9, 137),
        );
        assert!(real.pressure.is_some());
        assert_eq!(real.wind.speed, exact(0.0));
    }
}

#[test]
fn the_31st_is_a_day_in_the_older_layout() {
    let sample = sample(11, older_bits());
    let time = |day: i64, hour: i64, minute: i64| {
        let bits = change(older_bits(), 49, 5, day);
        let bits = change(bits, 54, 5, hour);
        sample
            .with(change(bits, 59, 6, minute))
            .map(|application| match application {
                Application::Weather(weather) => weather.time,
                other => panic!("not weather: {other:?}"),
            })
    };
    assert_eq!(time(31, 5, 30), Some(day_time(31, 5, 30)));
    let part = |day, hour, minute| {
        Some(Moment {
            month: None,
            day,
            hour,
            minute,
        })
    };
    assert_eq!(time(31, 5, 63), part(Some(31), Some(5), None));
    assert_eq!(time(31, 31, 7), part(Some(31), None, Some(7)));
    assert_eq!(time(31, 31, 63), part(None, None, None));
    assert_eq!(time(30, 31, 63), part(Some(30), None, None));
    assert_eq!(time(17, 0, 0), Some(day_time(17, 0, 0)));
    for (day, hour, minute) in [
        (0, 5, 5),
        (17, 24, 5),
        (17, 30, 5),
        (17, 5, 60),
        (17, 5, 62),
    ] {
        assert_eq!(time(day, hour, minute), None, "{day} {hour} {minute}");
    }
}

#[test]
fn the_ranges_of_the_older_layout() {
    let sample = sample(11, older_bits());
    let with = |start, len, value| weather(&sample, change(older_bits(), start, len, value));
    // Highest value and the next number, by the bits after the numbers of the message.
    assert_eq!(with(65, 7, 126).wind.speed, exact(126.0 * KNOT));
    assert_eq!(with(97, 11, 0).air_temperature, Some(-60.0 + ZERO));
    assert_eq!(with(97, 11, 1200).air_temperature, Some(60.0 + ZERO));
    assert_eq!(with(97, 11, 1201).air_temperature, None);
    assert_eq!(with(108, 7, 100).humidity, Some(1.0));
    assert_eq!(with(108, 7, 101).humidity, None);
    assert_eq!(with(115, 10, 0).dew_point, Some(-20.0 + ZERO));
    assert_eq!(with(115, 10, 701).dew_point, None);
    assert_eq!(with(125, 9, 0).pressure, exact(80_000.0));
    assert_eq!(with(125, 9, 400).pressure, exact(120_000.0));
    assert_eq!(with(125, 9, 401).pressure, None);
    assert_eq!(with(136, 8, 250).visibility, exact(25.0 * 1852.0));
    assert_eq!(with(136, 8, 251).visibility, None);
    assert_eq!(with(144, 9, 0).water_level, Some(-10.0));
    assert_eq!(with(144, 9, 400).water_level, Some(30.0));
    assert_eq!(with(144, 9, 401).water_level, None);
    assert_eq!(with(155, 8, 251).currents[0].speed, None);
    assert_eq!(with(163, 9, 360).currents[0].direction, None);
    assert_eq!(with(216, 8, 251).waves.height, None);
    assert_eq!(with(224, 6, 60).waves.period, Some(60.0));
    assert_eq!(with(224, 6, 61).waves.period, None);
    assert_eq!(with(262, 4, 12).sea_state, Some(12));
    assert_eq!(with(262, 4, 13).sea_state, None);
    assert_eq!(with(266, 10, 0).water_temperature, Some(-10.0 + ZERO));
    assert_eq!(with(266, 10, 601).water_temperature, None);
    assert_eq!(with(276, 3, 6).precipitation, Some(6));
    assert_eq!(with(279, 9, 501).salinity, None);
    assert_eq!(with(288, 2, 2).ice, Some(2));
}

#[test]
fn a_coordinate_out_of_range_is_another_message() {
    for (function, bits, fields) in [
        (11, older_bits(), [(0, 24, 90), (24, 25, 180)]),
        (31, newer_bits(), [(25, 24, 90), (0, 25, 180)]),
        (21, ship_bits(), [(146, 24, 90), (121, 25, 180)]),
    ] {
        for (start, len, most) in fields {
            for sign in [-1, 1] {
                let read = |raw: i64| {
                    let mut changed = W(bits.0.clone());
                    changed = change(changed, start, len, sign * raw);
                    sample(function, W::default()).with(changed)
                };
                assert!(read(most * 60_000).is_some(), "{function} {len}");
                assert_eq!(read(most * 60_000 + 1), None, "{function} {len}");
            }
        }
    }
}

fn newer_bits() -> W {
    let mut w = W::default();
    w.i(-1_500_003, 25).i(2_000_001, 24).u(1, 1);
    w.u(17, 5).u(13, 5).u(42, 6);
    w.u(12, 7).u(19, 7).u(230, 9).u(241, 9);
    w.i(-125, 11).u(81, 7).i(-101, 10);
    w.u(214, 9).u(2, 2).u(0, 1).u(123, 7).u(1370, 12).u(0, 2);
    w.u(11, 8).u(91, 9);
    w.u(12, 8).u(92, 9).u(7, 5);
    w.u(13, 8).u(93, 9).u(9, 5);
    w.u(21, 8).u(5, 6).u(181, 9);
    w.u(14, 8).u(11, 6).u(191, 9);
    w.u(4, 4).i(-13, 10).u(5, 3).u(351, 9).u(1, 2);
    w
}

#[test]
fn the_newer_layout_gives_every_field() {
    let sample = sample(31, newer_bits());
    let older = weather(&super::tests::sample(11, older_bits()), older_bits());
    let expected = Weather {
        position: place(2_000_001.0 / 60_000.0, -1_500_003.0 / 60_000.0),
        accurate: Some(true),
        air_temperature: Some(-12.5 + ZERO),
        dew_point: Some(-10.1 + ZERO),
        pressure: exact(101_300.0),
        pressure_trend: Some(Trend::Rising),
        water_level: Some(3.7),
        water_level_trend: Some(Trend::Steady),
        water_temperature: Some(-1.3 + ZERO),
        precipitation: Some(5),
        ice: Some(1),
        ..older
    };
    assert_eq!(weather(&sample, newer_bits()), expected);
    let inaccurate = weather(&sample, change(newer_bits(), 49, 1, 0));
    assert_eq!(inaccurate.accurate, Some(false));
    sample.check_length(10);
}

#[test]
fn the_newer_layout_without_values() {
    let mut w = W::default();
    w.i(181 * 60_000, 25).i(91 * 60_000, 24).u(0, 1);
    w.u(0, 5).u(24, 5).u(60, 6);
    w.u(127, 7).u(127, 7).u(360, 9).u(360, 9);
    w.i(-1024, 11).u(101, 7).i(501, 10);
    w.u(511, 9).u(3, 2).u(0, 1).u(127, 7).u(4001, 12).u(3, 2);
    w.u(255, 8).u(360, 9);
    w.u(255, 8).u(360, 9).u(31, 5);
    w.u(255, 8).u(360, 9).u(31, 5);
    w.u(255, 8).u(63, 6).u(360, 9);
    w.u(255, 8).u(63, 6).u(360, 9);
    w.u(13, 4).i(501, 10).u(7, 3).u(510, 9).u(3, 2);
    let sample = sample(31, newer_bits());
    assert_eq!(weather(&sample, w), no_weather(Some(false)));
}

#[test]
fn senders_of_the_newer_layout_that_use_the_missing_values_of_the_older_one() {
    // All bits set, except where the position, the time and the accuracy are.
    let mut w = newer_bits();
    w.0.truncate(66);
    w.0.resize(294, true);
    let sample = sample(31, newer_bits());
    let found = weather(&sample, w);
    let expected = Weather {
        position: found.position,
        time: found.time,
        ..no_weather(Some(true))
    };
    assert_eq!(found, expected);
    assert_eq!(found.time, day_time(17, 13, 42));
    // Next to it, both ways.
    for (raw, celsius) in [(-2, -0.2), (0, 0.0)] {
        let found = weather(&sample, change(newer_bits(), 98, 11, raw));
        assert_eq!(found.air_temperature, Some(celsius + ZERO));
    }
}

#[test]
fn the_limits_of_the_newer_layout() {
    let sample = sample(31, newer_bits());
    let with = |start, len, value| weather(&sample, change(newer_bits(), start, len, value));
    assert_eq!(with(66, 7, 125).wind.speed, exact(125.0 * KNOT));
    assert_eq!(with(66, 7, 126).wind.speed, or_more(126.0 * KNOT));
    assert_eq!(with(73, 7, 126).wind.gust, or_more(126.0 * KNOT));
    assert_eq!(with(98, 11, 600).air_temperature, Some(60.0 + ZERO));
    assert_eq!(with(98, 11, 601).air_temperature, None);
    assert_eq!(with(98, 11, -601).air_temperature, None);
    assert_eq!(with(116, 10, 500).dew_point, Some(50.0 + ZERO));
    assert_eq!(with(116, 10, -201).dew_point, None);
    assert_eq!(with(126, 9, 0).pressure, or_less(79_900.0));
    assert_eq!(with(126, 9, 1).pressure, exact(80_000.0));
    assert_eq!(with(126, 9, 401).pressure, exact(120_000.0));
    assert_eq!(with(126, 9, 402).pressure, or_more(120_100.0));
    assert_eq!(with(126, 9, 403).pressure, None);
    assert_eq!(with(137, 1, 1).visibility, or_more(12.3 * 1852.0));
    assert_eq!(with(137, 8, 0xFF).visibility, None);
    assert_eq!(with(137, 8, 126).visibility, exact(12.6 * 1852.0));
    assert_eq!(with(145, 12, 0).water_level, Some(-10.0));
    assert_eq!(with(145, 12, 4000).water_level, Some(30.0));
    for (index, start) in [159, 176, 198].into_iter().enumerate() {
        assert_eq!(
            with(start, 8, 250).currents[index].speed,
            exact(25.0 * KNOT)
        );
        assert_eq!(
            with(start, 8, 251).currents[index].speed,
            or_more(25.1 * KNOT)
        );
        assert_eq!(with(start, 8, 252).currents[index].speed, None);
    }
    assert_eq!(with(193, 5, 30).currents[1].depth, exact(30.0));
    assert_eq!(with(220, 8, 250).waves.height, exact(25.0));
    assert_eq!(with(220, 8, 251).waves.height, or_more(25.1));
    assert_eq!(with(243, 8, 251).swell.height, or_more(25.1));
    assert_eq!(with(243, 8, 252).swell.height, None);
    assert_eq!(with(251, 6, 60).swell.period, Some(60.0));
    assert_eq!(with(251, 6, 61).swell.period, None);
    assert_eq!(with(270, 10, -100).water_temperature, Some(-10.0 + ZERO));
    assert_eq!(with(270, 10, -101).water_temperature, None);
    assert_eq!(with(283, 9, 500).salinity, exact(50.0 * 0.001));
    assert_eq!(with(283, 9, 501).salinity, or_more(50.1 * 0.001));
    assert_eq!(with(283, 9, 502).salinity, None);
}

#[test]
fn a_time_out_of_range_is_another_message() {
    let sample = sample(31, newer_bits());
    for (start, len, value) in [(55, 5, 25), (55, 5, 31), (60, 6, 61), (60, 6, 63)] {
        assert_eq!(sample.with(change(newer_bits(), start, len, value)), None);
    }
}

// --- sensors -------------------------------------------------------------------------------------

/// The start of a report of this kind.
fn report(kind: u64) -> W {
    let mut w = W::default();
    w.u(kind, 4).u(17, 5).u(13, 5).u(42, 6).u(99, 7);
    w
}

/// Fills a report up; the spare bits are set because nothing looks at them.
fn full(mut w: W) -> W {
    assert!(w.len() <= 112, "{}", w.len());
    w.0.resize(112, true);
    w
}

/// One report of each kind with a value in every field, and what it says.
fn sensor_reports() -> Vec<(W, SensorContent)> {
    let mut reports = Vec::new();

    let mut w = report(0);
    w.i(-15_000_003, 28)
        .i(20_000_001, 27)
        .u(123, 11)
        .u(5, 4)
        .u(3, 3);
    let location = SensorContent::Location {
        position: place(20_000_001.0 / 600_000.0, -15_000_003.0 / 600_000.0),
        altitude: exact(12.3),
        owner: Some(5),
        timeout: Some(3),
    };
    reports.push((w, location));

    let mut w = report(1);
    w.t("NORTH PIER 2", 14);
    reports.push((w, SensorContent::Name(Some("NORTH PIER 2".into()))));

    let mut w = report(2);
    w.u(12, 7).u(19, 7).u(230, 9).u(241, 9).u(1, 3);
    w.u(22, 7)
        .u(29, 7)
        .u(250, 9)
        .u(18, 5)
        .u(6, 5)
        .u(7, 6)
        .u(90, 8);
    let wind = SensorContent::Wind {
        wind: Wind {
            speed: exact(12.0 * KNOT),
            gust: exact(19.0 * KNOT),
            direction: degrees(230.0),
            gust_direction: degrees(241.0),
        },
        sensor: 1,
        forecast: Wind {
            speed: exact(22.0 * KNOT),
            gust: exact(29.0 * KNOT),
            direction: degrees(250.0),
            gust_direction: None,
        },
        forecast_time: day_time(18, 6, 7),
        forecast_duration: Lasting::Seconds(5400.0),
    };
    reports.push((w, wind));

    let mut w = report(3);
    w.u(1, 1).i(-123, 16).u(1, 2).u(11, 5).u(2, 3);
    w.u(0, 1).i(456, 16).u(18, 5).u(6, 5).u(7, 6).u(30, 8);
    let level = SensorContent::WaterLevel {
        level: exact(-1.23),
        absolute: true,
        trend: Some(Trend::Falling),
        datum: Some(11),
        sensor: 2,
        forecast: exact(4.56),
        forecast_absolute: false,
        forecast_time: day_time(18, 6, 7),
        forecast_duration: Lasting::Seconds(1800.0),
    };
    reports.push((w, level));

    let mut w = report(4);
    w.u(11, 8).u(91, 9).u(2, 9);
    w.u(12, 8).u(92, 9).u(7, 9);
    w.u(13, 8).u(93, 9).u(300, 9).u(1, 3);
    let flow = |speed: f64, direction: f64, depth: f64| Current {
        depth: exact(depth),
        speed: exact(speed * KNOT),
        direction: degrees(direction),
    };
    let currents = SensorContent::Currents {
        currents: [
            flow(1.1, 91.0, 2.0),
            flow(1.2, 92.0, 7.0),
            flow(1.3, 93.0, 300.0),
        ],
        sensor: 1,
    };
    reports.push((w, currents));

    let mut w = report(5);
    w.u(11, 8).u(12, 8).u(13, 8).u(7, 9);
    w.u(21, 8).u(22, 8).u(23, 8).u(9, 9).u(4, 3);
    let vector = |north: f64, east: f64, up: f64, depth: f64| CurrentVector {
        north: exact(north * KNOT),
        east: exact(east * KNOT),
        up: exact(up * KNOT),
        depth: exact(depth),
    };
    let vectors = SensorContent::CurrentVectors {
        currents: [vector(1.1, 1.2, 1.3, 7.0), vector(2.1, 2.2, 2.3, 9.0)],
        sensor: 4,
    };
    reports.push((w, vectors));

    let mut w = report(6);
    w.u(45, 9).u(100, 7).u(11, 8).u(91, 9).u(2, 9);
    w.u(46, 9).u(110, 7).u(12, 8).u(92, 9).u(7, 9);
    let nearby = SensorContent::CurrentsNearby([
        CurrentNearby {
            bearing: degrees(45.0),
            distance: exact(100.0),
            current: flow(1.1, 91.0, 2.0),
        },
        CurrentNearby {
            bearing: degrees(46.0),
            distance: exact(110.0),
            current: flow(1.2, 92.0, 7.0),
        },
    ]);
    reports.push((w, nearby));

    let mut w = report(7);
    w.u(14, 8).u(11, 6).u(191, 9).u(4, 4).u(1, 3);
    w.u(263, 10).u(15, 7).u(2, 3);
    w.u(21, 8).u(5, 6).u(181, 9).u(3, 3).u(351, 9);
    let sea = SensorContent::Sea {
        swell: Waves {
            height: exact(1.4),
            period: Some(11.0),
            direction: degrees(191.0),
        },
        swell_sensor: 1,
        sea_state: Some(4),
        water_temperature: Some(16.3 + ZERO),
        water_temperature_depth: exact(1.5),
        water_sensor: 2,
        waves: Waves {
            height: exact(2.1),
            period: Some(5.0),
            direction: degrees(181.0),
        },
        waves_sensor: 3,
        salinity: exact(35.1 * 0.001),
    };
    reports.push((w, sea));

    let mut w = report(8);
    w.u(263, 10)
        .u(456, 10)
        .u(1234, 16)
        .u(351, 9)
        .u(1, 2)
        .u(2, 3);
    let salinity = SensorContent::Salinity {
        water_temperature: Some(16.3 + ZERO),
        conductivity: exact(4.56),
        pressure: exact(1_234_000.0),
        salinity: exact(35.1 * 0.001),
        method: 1,
        sensor: 2,
    };
    reports.push((w, salinity));

    let mut w = report(9);
    w.i(-125, 11).u(1, 3).u(2, 2).u(123, 8).i(-101, 10).u(2, 3);
    w.u(214, 9).u(1, 2).u(3, 3).u(351, 9);
    let weather = SensorContent::Weather {
        air_temperature: Some(-12.5 + ZERO),
        air_sensor: 1,
        precipitation: 2,
        visibility: exact(12.3 * 1852.0),
        dew_point: Some(-10.1 + ZERO),
        dew_point_sensor: 2,
        pressure: exact(101_300.0),
        pressure_trend: Some(Trend::Falling),
        pressure_sensor: 3,
        salinity: exact(35.1 * 0.001),
    };
    reports.push((w, weather));

    let mut w = report(10);
    w.u(1234, 13)
        .u(2345, 13)
        .u(1, 2)
        .u(3456, 13)
        .u(18, 5)
        .u(6, 5)
        .u(7, 6);
    let gap = SensorContent::AirGap {
        air_draught: exact(12.34),
        gap: exact(23.45),
        trend: Some(Trend::Rising),
        forecast: exact(34.56),
        forecast_time: day_time(18, 6, 7),
    };
    reports.push((w, gap));

    reports
        .into_iter()
        .map(|(bits, content)| (full(bits), content))
        .collect()
}

fn one_report(bits: W) -> SensorReport {
    match sample(26, W::default()).with(full(bits)) {
        Some(Application::Sensors(mut reports)) if reports.len() == 1 => reports.remove(0),
        other => panic!("not one report: {other:?}"),
    }
}

#[test]
fn every_kind_of_sensor_gives_every_field() {
    let reports = sensor_reports();
    assert_eq!(reports.len(), 11);
    for (bits, content) in reports {
        let expected = SensorReport {
            time: day_time(17, 13, 42),
            site: 99,
            content,
        };
        assert_eq!(one_report(bits), expected);
    }
}

#[test]
fn several_reports_in_one_message() {
    let part = full(report(1));
    sample(26, W::default()).check_parts(&part, 8, |application| match application {
        Application::Sensors(reports) => reports.len(),
        other => panic!("not sensors: {other:?}"),
    });
    // Each is read from its own place.
    let reports = sensor_reports();
    let bits = W([reports[1].0.0.clone(), reports[3].0.0.clone()].concat());
    let Some(Application::Sensors(found)) = sample(26, W::default()).with(bits) else {
        panic!("not sensors");
    };
    assert_eq!(found[0].content, reports[1].1);
    assert_eq!(found[1].content, reports[3].1);
}

#[test]
fn a_reserved_kind_of_sensor_is_another_message() {
    for kind in 11..16 {
        assert_eq!(sample(26, W::default()).with(full(report(kind))), None);
    }
    // Also when it comes second.
    let bits = W([full(report(1)).0, full(report(11)).0].concat());
    assert_eq!(sample(26, W::default()).with(bits), None);
}

#[test]
fn sensors_without_values() {
    let content = |kind: u64, write: &dyn Fn(&mut W)| {
        let mut w = report(kind);
        write(&mut w);
        one_report(w).content
    };
    let no_wind = Wind {
        speed: None,
        gust: None,
        direction: None,
        gust_direction: None,
    };
    let no_current = Current {
        depth: None,
        speed: None,
        direction: None,
    };
    let no_waves = Waves {
        height: None,
        period: None,
        direction: None,
    };
    let mut w = W::default();
    w.u(1, 4).u(0, 5).u(24, 5).u(60, 6).u(0, 7).t("", 14);
    let nothing = one_report(w);
    assert_eq!(nothing.time, Moment::default());
    assert_eq!(nothing.content, SensorContent::Name(None));

    let location = content(0, &|w| {
        w.i(181 * 600_000, 28)
            .i(91 * 600_000, 27)
            .u(2002, 11)
            .u(0, 7);
    });
    let expected = SensorContent::Location {
        position: None,
        altitude: None,
        owner: None,
        timeout: None,
    };
    assert_eq!(location, expected);

    let wind = content(2, &|w| {
        w.u(122, 7).u(122, 7).u(360, 9).u(360, 9).u(0, 3);
        w.u(122, 7)
            .u(122, 7)
            .u(360, 9)
            .u(0, 5)
            .u(24, 5)
            .u(60, 6)
            .u(255, 8);
    });
    let expected = SensorContent::Wind {
        wind: no_wind,
        sensor: 0,
        forecast: no_wind,
        forecast_time: Moment::default(),
        forecast_duration: Lasting::Unknown,
    };
    assert_eq!(wind, expected);

    let level = content(3, &|w| {
        w.u(0, 1).i(-32768, 16).u(3, 2).u(14, 5).u(7, 3);
        w.u(1, 1).i(-32768, 16).u(0, 5).u(24, 5).u(60, 6).u(255, 8);
    });
    let expected = SensorContent::WaterLevel {
        level: None,
        absolute: false,
        trend: None,
        datum: None,
        sensor: 7,
        forecast: None,
        forecast_absolute: true,
        forecast_time: Moment::default(),
        forecast_duration: Lasting::Unknown,
    };
    assert_eq!(level, expected);

    let currents = content(4, &|w| {
        for _ in 0..3 {
            w.u(247, 8).u(360, 9).u(362, 9);
        }
        w.u(0, 3);
    });
    let expected = SensorContent::Currents {
        currents: [no_current; 3],
        sensor: 0,
    };
    assert_eq!(currents, expected);

    let vectors = content(5, &|w| {
        for _ in 0..2 {
            w.u(247, 8).u(247, 8).u(247, 8).u(362, 9);
        }
        w.u(0, 3);
    });
    let no_vector = CurrentVector {
        north: None,
        east: None,
        up: None,
        depth: None,
    };
    let expected = SensorContent::CurrentVectors {
        currents: [no_vector; 2],
        sensor: 0,
    };
    assert_eq!(vectors, expected);

    let nearby = content(6, &|w| {
        for _ in 0..2 {
            w.u(360, 9).u(122, 7).u(247, 8).u(360, 9).u(362, 9);
        }
    });
    let nowhere = CurrentNearby {
        bearing: None,
        distance: None,
        current: no_current,
    };
    assert_eq!(nearby, SensorContent::CurrentsNearby([nowhere; 2]));

    let sea = content(7, &|w| {
        w.u(247, 8).u(61, 6).u(360, 9).u(13, 4).u(0, 3);
        w.u(601, 10).u(122, 7).u(0, 3);
        w.u(247, 8).u(61, 6).u(360, 9).u(0, 3).u(502, 9);
    });
    let expected = SensorContent::Sea {
        swell: no_waves,
        swell_sensor: 0,
        sea_state: None,
        water_temperature: None,
        water_temperature_depth: None,
        water_sensor: 0,
        waves: no_waves,
        waves_sensor: 0,
        salinity: None,
    };
    assert_eq!(sea, expected);

    for (conductivity, pressure, salt) in [(702, 60_002, 502), (703, 60_003, 503)] {
        let salinity = content(8, &|w| {
            w.u(601, 10).u(conductivity, 10).u(pressure, 16).u(salt, 9);
            w.u(0, 2).u(0, 3);
        });
        let expected = SensorContent::Salinity {
            water_temperature: None,
            conductivity: None,
            pressure: None,
            salinity: None,
            method: 0,
            sensor: 0,
        };
        assert_eq!(salinity, expected);
    }

    for visibility in [242, 243] {
        let weather = content(9, &|w| {
            w.i(-1024, 11)
                .u(0, 3)
                .u(0, 2)
                .u(visibility, 8)
                .i(501, 10)
                .u(0, 3);
            w.u(403, 9).u(3, 2).u(0, 3).u(502, 9);
        });
        let expected = SensorContent::Weather {
            air_temperature: None,
            air_sensor: 0,
            precipitation: 0,
            visibility: None,
            dew_point: None,
            dew_point_sensor: 0,
            pressure: None,
            pressure_trend: None,
            pressure_sensor: 0,
            salinity: None,
        };
        assert_eq!(weather, expected);
    }

    let gap = content(10, &|w| {
        w.u(0, 13)
            .u(0, 13)
            .u(3, 2)
            .u(0, 13)
            .u(0, 5)
            .u(24, 5)
            .u(60, 6);
    });
    let expected = SensorContent::AirGap {
        air_draught: None,
        gap: None,
        trend: None,
        forecast: None,
        forecast_time: Moment::default(),
    };
    assert_eq!(gap, expected);
}

/// The content of the report of this kind with one field changed, counted from the first bit of the
/// report.
fn changed_report(kind: usize, start: usize, len: usize, value: i64) -> SensorContent {
    let (bits, _) = sensor_reports().swap_remove(kind);
    one_report(change(bits, 27 + start, len, value)).content
}

#[test]
fn the_limits_of_the_sensors() {
    let altitude = |raw| match changed_report(0, 55, 11, raw) {
        SensorContent::Location { altitude, .. } => altitude,
        other => panic!("{other:?}"),
    };
    assert_eq!(altitude(2000), exact(200.0));
    assert_eq!(altitude(2001), or_more(200.1));
    assert_eq!(altitude(0), exact(0.0));

    for start in [0, 7, 35, 42] {
        let speed = |raw| match changed_report(2, start, 7, raw) {
            SensorContent::Wind { wind, forecast, .. } => match start {
                0 => wind.speed,
                7 => wind.gust,
                35 => forecast.speed,
                _ => forecast.gust,
            },
            other => panic!("{other:?}"),
        };
        assert_eq!(speed(120), exact(120.0 * KNOT));
        assert_eq!(speed(121), or_more(121.0 * KNOT));
        assert_eq!(speed(123), None);
    }

    for start in [1, 28] {
        let level = |raw| match changed_report(3, start, 16, raw) {
            SensorContent::WaterLevel {
                level, forecast, ..
            } => match start {
                1 => level,
                _ => forecast,
            },
            other => panic!("{other:?}"),
        };
        assert_eq!(level(32766), exact(327.66));
        assert_eq!(level(32767), or_more(327.67));
        assert_eq!(level(-32766), exact(-327.66));
        assert_eq!(level(-32767), or_less(-327.67));
    }

    let first = |start, len, raw| match changed_report(4, start, len, raw) {
        SensorContent::Currents { currents, .. } => currents[0],
        other => panic!("{other:?}"),
    };
    assert_eq!(first(0, 8, 245).speed, exact(24.5 * KNOT));
    assert_eq!(first(0, 8, 246).speed, or_more(24.6 * KNOT));
    assert_eq!(first(17, 9, 360).depth, exact(360.0));
    assert_eq!(first(17, 9, 361).depth, or_more(361.0));

    let up = |raw| match changed_report(5, 16, 8, raw) {
        SensorContent::CurrentVectors { currents, .. } => currents[0].up,
        other => panic!("{other:?}"),
    };
    assert_eq!(up(246), or_more(24.6 * KNOT));

    let distance = |raw| match changed_report(6, 9, 7, raw) {
        SensorContent::CurrentsNearby(places) => places[0].distance,
        other => panic!("{other:?}"),
    };
    assert_eq!(distance(120), exact(120.0));
    assert_eq!(distance(121), or_more(121.0));

    let sea = |start, len, raw| match changed_report(7, start, len, raw) {
        SensorContent::Sea {
            swell,
            water_temperature_depth,
            waves,
            salinity,
            ..
        } => (
            swell.height,
            water_temperature_depth,
            waves.height,
            salinity,
        ),
        other => panic!("{other:?}"),
    };
    assert_eq!(sea(0, 8, 245).0, exact(24.5));
    assert_eq!(sea(0, 8, 246).0, or_more(24.6));
    assert_eq!(sea(40, 7, 120).1, exact(12.0));
    assert_eq!(sea(40, 7, 121).1, or_more(12.1));
    assert_eq!(sea(40, 7, 127).1, None);
    assert_eq!(sea(50, 8, 246).2, or_more(24.6));
    assert_eq!(sea(76, 9, 500).3, exact(50.0 * 0.001));
    assert_eq!(sea(76, 9, 501).3, or_more(50.1 * 0.001));

    let salt = |start, len, raw| match changed_report(8, start, len, raw) {
        SensorContent::Salinity {
            conductivity,
            pressure,
            salinity,
            ..
        } => (conductivity, pressure, salinity),
        other => panic!("{other:?}"),
    };
    assert_eq!(salt(10, 10, 700).0, exact(7.0));
    assert_eq!(salt(10, 10, 701).0, or_more(7.01));
    assert_eq!(salt(20, 16, 60_000).1, exact(60_000_000.0));
    assert_eq!(salt(20, 16, 60_001).1, or_more(60_001_000.0));
    assert_eq!(salt(36, 9, 501).2, or_more(50.1 * 0.001));

    let air = |start, len, raw| match changed_report(9, start, len, raw) {
        SensorContent::Weather {
            visibility,
            pressure,
            salinity,
            ..
        } => (visibility, pressure, salinity),
        other => panic!("{other:?}"),
    };
    assert_eq!(air(16, 8, 240).0, exact(24.0 * 1852.0));
    assert_eq!(air(16, 8, 241).0, or_more(24.1 * 1852.0));
    assert_eq!(air(37, 9, 0).1, or_less(79_900.0));
    assert_eq!(air(37, 9, 401).1, exact(120_000.0));
    assert_eq!(air(37, 9, 402).1, or_more(120_100.0));
    assert_eq!(air(51, 9, 501).2, or_more(50.1 * 0.001));

    for (start, field) in [(0, 0), (13, 1), (28, 2)] {
        let gap = |raw| match changed_report(10, start, 13, raw) {
            SensorContent::AirGap {
                air_draught,
                gap,
                forecast,
                ..
            } => [air_draught, gap, forecast][field],
            other => panic!("{other:?}"),
        };
        assert_eq!(gap(8190), exact(81.90));
        assert_eq!(gap(8191), or_more(81.91));
        assert_eq!(gap(1), exact(0.01));
    }
}

#[test]
fn the_trends_of_the_sensors_have_their_own_numbers() {
    let level = |raw| match changed_report(3, 17, 2, raw) {
        SensorContent::WaterLevel { trend, .. } => trend,
        other => panic!("{other:?}"),
    };
    assert_eq!(level(0), Some(Trend::Rising));
    assert_eq!(level(2), Some(Trend::Steady));
    let gap = |raw| match changed_report(10, 26, 2, raw) {
        SensorContent::AirGap { trend, .. } => trend,
        other => panic!("{other:?}"),
    };
    assert_eq!(gap(0), Some(Trend::Steady));
    assert_eq!(gap(2), Some(Trend::Falling));
    let pressure = |raw| match changed_report(9, 46, 2, raw) {
        SensorContent::Weather { pressure_trend, .. } => pressure_trend,
        other => panic!("{other:?}"),
    };
    assert_eq!(pressure(0), Some(Trend::Steady));
    assert_eq!(pressure(2), Some(Trend::Rising));
}

#[test]
fn a_forecast_of_no_length_is_cancelled() {
    let wind = match changed_report(2, 74, 8, 0) {
        SensorContent::Wind {
            forecast_duration, ..
        } => forecast_duration,
        other => panic!("{other:?}"),
    };
    let level = match changed_report(3, 60, 8, 0) {
        SensorContent::WaterLevel {
            forecast_duration, ..
        } => forecast_duration,
        other => panic!("{other:?}"),
    };
    assert_eq!([wind, level], [Lasting::Cancelled; 2]);
}

#[test]
fn the_names_of_datums_and_weather() {
    assert_eq!(datum_name(0), Some("mean lower low water"));
    assert_eq!(datum_name(6), Some("mean sea level"));
    assert_eq!(datum_name(10), Some("WGS 84"));
    assert_eq!(datum_name(11), Some("lowest astronomical tide"));
    assert_eq!(datum_name(13), Some("gauge"));
    assert_eq!(datum_name(14), None);
    assert_eq!(present_weather_name(0), Some("clear"));
    assert_eq!(present_weather_name(3), Some("fog"));
    assert_eq!(present_weather_name(7), Some("thunderstorm"));
    assert_eq!(present_weather_name(8), None);
}

// --- weather from ships --------------------------------------------------------------------------

fn ship_bits() -> W {
    let mut w = W::default();
    w.u(0, 1).t("OFF THE CAPE", 20);
    w.i(-1_500_003, 25).i(2_000_001, 24);
    w.u(17, 5).u(13, 5).u(42, 6);
    w.u(3, 4).u(0, 1).u(12, 7).u(81, 7).u(22, 7).u(230, 9);
    w.u(214, 9).u(7, 4).i(-125, 11).u(263, 10);
    w.u(5, 6).u(21, 8).u(181, 9);
    w.u(14, 8).u(191, 9).u(11, 6);
    w
}

fn ship(bits: W) -> ShipWeather {
    match sample(21, W::default()).with(bits) {
        Some(Application::ShipWeather(weather)) => *weather,
        other => panic!("not weather of a ship: {other:?}"),
    }
}

#[test]
fn weather_from_a_ship_gives_every_field() {
    let expected = ShipWeather {
        place: Some("OFF THE CAPE".into()),
        position: place(2_000_001.0 / 60_000.0, -1_500_003.0 / 60_000.0),
        time: day_time(17, 13, 42),
        weather: Some(3),
        visibility: exact(1.2 * 1852.0),
        humidity: Some(0.81),
        wind_speed: Some(22.0 * KNOT),
        wind_direction: degrees(230.0),
        pressure: exact(101_300.0),
        pressure_tendency: 7,
        air_temperature: Some(-12.5 + ZERO),
        water_temperature: Some(16.3 + ZERO),
        waves: Waves {
            height: exact(2.1),
            period: Some(5.0),
            direction: degrees(181.0),
        },
        swell: Waves {
            height: exact(1.4),
            period: Some(11.0),
            direction: degrees(191.0),
        },
    };
    assert_eq!(ship(ship_bits()), expected);
    sample(21, ship_bits()).check_length(3);
}

#[test]
fn weather_from_a_ship_without_values() {
    let mut w = W::default();
    w.u(0, 1).t("", 20);
    w.i(181 * 60_000, 25).i(91 * 60_000, 24);
    w.u(0, 5).u(24, 5).u(60, 6);
    w.u(8, 4).u(0, 1).u(127, 7).u(127, 7).u(127, 7).u(360, 9);
    w.u(403, 9).u(0, 4).i(-1024, 11).u(601, 10);
    w.u(63, 6).u(255, 8).u(360, 9);
    w.u(255, 8).u(360, 9).u(63, 6);
    let no_waves = Waves {
        height: None,
        period: None,
        direction: None,
    };
    let expected = ShipWeather {
        place: None,
        position: None,
        time: Moment::default(),
        weather: None,
        visibility: None,
        humidity: None,
        wind_speed: None,
        wind_direction: None,
        pressure: None,
        pressure_tendency: 0,
        air_temperature: None,
        water_temperature: None,
        waves: no_waves,
        swell: no_waves,
    };
    assert_eq!(ship(w), expected);
}

#[test]
fn the_limits_of_weather_from_a_ship() {
    let with = |start, len, value| ship(change(ship_bits(), start, len, value));
    assert_eq!(with(190, 1, 1).visibility, or_more(1.2 * 1852.0));
    assert_eq!(with(191, 7, 126).visibility, exact(12.6 * 1852.0));
    assert_eq!(with(205, 7, 126).wind_speed, Some(126.0 * KNOT));
    assert_eq!(with(221, 9, 401).pressure, exact(120_000.0));
    assert_eq!(with(221, 9, 402).pressure, or_more(120_100.0));
    assert_eq!(with(221, 9, 0).pressure, or_less(79_900.0));
    assert_eq!(with(186, 4, 9).weather, Some(9));
    assert_eq!(with(261, 8, 250).waves.height, exact(25.0));
    assert_eq!(with(261, 8, 251).waves.height, None);
}

fn coded_bits() -> W {
    let mut w = W::default();
    w.u(1, 1).u(12_345, 16).u(13_456, 15);
    w.u(7, 4).u(17, 6).u(13, 5).u(4, 3);
    w.u(30, 7).u(11, 5).u(31, 7);
    w.u(1132, 11).u(512, 10).u(2, 4);
    w.u(46, 7).u(21, 8).u(9, 7).u(23, 8).u(41, 8).u(47, 7);
    w.u(601, 10).u(81, 7).u(151, 9).u(20, 6);
    w.u(300, 9).u(6, 5).u(7, 5).u(8, 4).u(5, 4);
    w.u(31, 6).u(32, 6).u(33, 6).u(50, 7);
    w.u(5, 5).u(3, 6);
    w.u(18, 6).u(9, 5).u(5, 6);
    w.u(27, 6).u(12, 5).u(7, 6);
    w.u(15, 7)
        .u(1, 3)
        .u(2, 3)
        .u(3, 5)
        .u(4, 4)
        .u(6, 5)
        .u(8, 5)
        .u(3, 4);
    w
}

fn coded(bits: W) -> CodedShipWeather {
    match sample(21, W::default()).with(bits) {
        Some(Application::CodedShipWeather(weather)) => *weather,
        other => panic!("not coded weather of a ship: {other:?}"),
    }
}

#[test]
fn coded_weather_from_a_ship_gives_every_field() {
    let from = |angle: f64| Some(Arrives::From(Angle::from_degrees(angle)));
    let expected = CodedShipWeather {
        position: place(44.56, -56.55),
        time: month_day_time(7, 17, 13, 40),
        course: degrees(150.0),
        speed: exact(5.5),
        heading: degrees(155.0),
        pressure: Some(101_320.0),
        pressure_change: Some(120.0),
        pressure_tendency: Some(2),
        wind_from: from(230.0),
        wind_speed: Some(10.5),
        apparent_wind_from_bow: from(45.0),
        apparent_wind_speed: Some(11.5),
        gust_speed: Some(20.5),
        gust_from: from(235.0),
        air_temperature: Some(283.1),
        humidity: Some(0.81),
        water_temperature: Some(283.1),
        visibility: Some(400.0 * 13.073),
        weather: Some(300),
        past_weather: [Some(6), Some(7)],
        cloud_cover: Some(0.8),
        low_cloud_amount: Some(5),
        cloud_types: [Some(31), Some(32), Some(33)],
        cloud_base: exact(400.0),
        wave_period: Some(5.0),
        wave_height: Some(1.5),
        swells: [
            Swell {
                from: from(180.0),
                period: Some(9.0),
                height: Some(2.5),
            },
            Swell {
                from: from(270.0),
                period: Some(12.0),
                height: Some(3.5),
            },
        ],
        ice_deposit: Some(0.15),
        ice_rate: Some(1),
        ice_cause: Some(2),
        sea_ice_concentration: Some(3),
        sea_ice_type: Some(4),
        sea_ice_situation: Some(6),
        sea_ice_development: Some(8),
        ice_edge: degrees(135.0),
    };
    assert_eq!(coded_bits().len(), 304);
    assert_eq!(coded(coded_bits()), expected);
    sample(21, coded_bits()).check_length(0);
}

#[test]
fn coded_weather_from_a_ship_without_values() {
    // All bits set is no value in every field.
    let no_swell = Swell {
        from: None,
        period: None,
        height: None,
    };
    let expected = CodedShipWeather {
        position: None,
        time: Moment::default(),
        course: None,
        speed: None,
        heading: None,
        pressure: None,
        pressure_change: None,
        pressure_tendency: None,
        wind_from: None,
        wind_speed: None,
        apparent_wind_from_bow: None,
        apparent_wind_speed: None,
        gust_speed: None,
        gust_from: None,
        air_temperature: None,
        humidity: None,
        water_temperature: None,
        visibility: None,
        weather: None,
        past_weather: [None; 2],
        cloud_cover: None,
        low_cloud_amount: None,
        cloud_types: [None; 3],
        cloud_base: None,
        wave_period: None,
        wave_height: None,
        swells: [no_swell; 2],
        ice_deposit: None,
        ice_rate: None,
        ice_cause: None,
        sea_ice_concentration: None,
        sea_ice_type: None,
        sea_ice_situation: None,
        sea_ice_development: None,
        ice_edge: None,
    };
    assert_eq!(coded(W(vec![true; 304])), expected);
}

#[test]
fn the_limits_of_coded_weather_from_a_ship() {
    let bits = |start, len, value| change(coded_bits(), start, len, value);
    let with = |start, len, value| coded(bits(start, len, value));
    // The place: 65535 is no longitude, and the number that the reference has does not fit.
    assert_eq!(with(1, 16, 65_535).position, None);
    assert_eq!(with(1, 16, 0).position, place(44.56, -180.0));
    assert_eq!(with(1, 16, 36_000).position, place(44.56, 180.0));
    let read = |bits| sample(21, W::default()).with(bits);
    assert_eq!(read(bits(1, 16, 36_001)), None);
    assert_eq!(with(17, 15, 0).position, place(-90.0, -56.55));
    assert_eq!(with(17, 15, 18_000).position, place(90.0, -56.55));
    assert_eq!(read(bits(17, 15, 18_001)), None);
    for (start, len, value) in [
        (32, 4, 0),
        (32, 4, 13),
        (36, 6, 0),
        (36, 6, 32),
        (42, 5, 24),
    ] {
        assert_eq!(read(bits(start, len, value)), None);
    }
    assert_eq!(read(bits(47, 3, 6)), None);
    assert_eq!(with(47, 3, 5).time.minute, Some(50));

    assert_eq!(with(50, 7, 0).course, degrees(0.0));
    assert_eq!(with(50, 7, 72).course, degrees(360.0));
    assert_eq!(with(50, 7, 73).course, None);
    assert_eq!(with(57, 5, 29).speed, exact(14.5));
    assert_eq!(with(57, 5, 30).speed, or_more(15.0));
    assert_eq!(with(62, 7, 0).heading, None);
    assert_eq!(with(69, 11, 0).pressure, Some(90_000.0));
    assert_eq!(with(69, 11, 2000).pressure, Some(110_000.0));
    assert_eq!(with(69, 11, 2001).pressure, None);
    assert_eq!(with(80, 10, 0).pressure_change, Some(-5_000.0));
    assert_eq!(with(80, 10, 1001).pressure_change, None);
    assert_eq!(with(94, 7, 0).wind_from, Some(Arrives::Calm));
    assert_eq!(with(94, 7, 73).wind_from, None);
    assert_eq!(with(109, 7, 0).apparent_wind_from_bow, Some(Arrives::Calm));
    assert_eq!(with(132, 7, 0).gust_from, Some(Arrives::Calm));
    assert_eq!(with(101, 8, 254).wind_speed, Some(127.0));
    assert_eq!(with(139, 10, 0).air_temperature, Some(223.0));
    assert_eq!(with(156, 9, 500).water_temperature, Some(318.0));
    assert_eq!(with(165, 6, 62).visibility, Some(3844.0 * 13.073));
    assert_eq!(with(190, 4, 10).cloud_cover, Some(1.0));
    assert_eq!(with(190, 4, 11).cloud_cover, None);
    assert_eq!(with(216, 7, 125).cloud_base, exact(2500.0));
    assert_eq!(with(216, 7, 126).cloud_base, or_more(2500.0));
    assert_eq!(with(234, 6, 0).swells[0].from, Some(Arrives::Calm));
    assert_eq!(with(234, 6, 37).swells[0].from, None);
    assert_eq!(with(300, 4, 8).ice_edge, degrees(360.0));
    assert_eq!(with(300, 4, 0).ice_edge, None);
}
