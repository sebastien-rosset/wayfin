//! Tests for SPEC-0064. Payloads are built from the vendored layouts (`pgn::definitions`).

use std::collections::{BTreeMap, BTreeSet};

use engine_api::{Monotonic, Path, SourceId, Value};
use navcore::store::ManualClock;
use navcore::store::Report;
use navcore::store::Store;
use proptest::prelude::*;

use super::*;

mod datetime;
mod j1939;
mod more;
mod offset;
mod order;

use engine_api::DeviceSays;
use engine_api::EnginePart;
use engine_api::MobSays;
use engine_api::Priority;
use std::time::Duration;

use crate::mapping::assigned::Assignment;
use crate::mapping::store_config_with;
use crate::mapping::{ROWS as ROWS_0183, store_config};
use crate::n2k::pgn::definitions;
use crate::n2k::stream::GatewayFormat;
use crate::receive::{Gateway, Received};
use engine_api::Key;

/// A payload that starts with every field "unknown" (all ones), so only what a case sets is present.
struct Payload {
    pgn: u32,
    data: Vec<u8>,
}

impl Payload {
    fn new(pgn: u32) -> Self {
        let bits = definitions(pgn)[0]
            .fields
            .iter()
            .map(|f| usize::from(f.bit_offset) + usize::from(f.bit_length))
            .max()
            .unwrap();
        let mut p = Self {
            pgn,
            data: vec![0xff; bits.div_ceil(8)],
        };
        // A signed field's "unknown" is its largest positive value, not all ones.
        for f in definitions(pgn)[0].fields {
            if let Some(unknown) = f.unknown {
                p.raw(f.id, unknown as u64);
            }
        }
        p
    }

    fn raw(&mut self, id: &str, value: u64) -> &mut Self {
        let f = definitions(self.pgn)[0]
            .fields
            .iter()
            .find(|f| f.id == id)
            .unwrap_or_else(|| panic!("{} has no field {id}", self.pgn));
        for i in 0..usize::from(f.bit_length) {
            let at = usize::from(f.bit_offset) + i;
            if (value >> i) & 1 == 1 {
                self.data[at / 8] |= 1 << (at % 8);
            } else {
                self.data[at / 8] &= !(1 << (at % 8));
            }
        }
        self
    }

    /// A value in the database's unit (degrees for 129025 and 129029).
    fn set(&mut self, id: &str, value: f64) -> &mut Self {
        let f = definitions(self.pgn)[0]
            .fields
            .iter()
            .find(|f| f.id == id)
            .unwrap();
        let raw = ((value - f.offset) / f.resolution).round() as i64;
        self.raw(id, raw as u64)
    }

    fn message(&self) -> Message {
        Message {
            pgn: self.pgn,
            priority: 2,
            source: 35,
            destination: None,
            time: None,
            data: self.data.clone(),
        }
    }
}

/// What a fresh mapper of connection `can0` says about one message.
fn entries(message: &Message, origin: &Origin) -> Vec<Entry> {
    Mapper::new(origin.clone()).entries(message, Monotonic::ZERO)
}

/// The reports of a payload on connection `can0`, by path.
fn reports(p: &Payload) -> BTreeMap<String, Report> {
    entries(&p.message(), &Origin::new("can0"))
        .into_iter()
        .map(|e| (e.key.path.as_str().to_owned(), e.report))
        .collect()
}

fn number(reports: &BTreeMap<String, Report>, path: &str) -> f64 {
    match reports.get(path) {
        Some(Report::Value {
            value: Value::Number(n),
            ..
        }) => *n,
        other => panic!("{path}: {other:?}"),
    }
}

fn word<'a>(reports: &'a BTreeMap<String, Report>, path: &str) -> &'a str {
    match reports.get(path) {
        Some(Report::Value {
            value: Value::Code(c),
            ..
        }) => c,
        other => panic!("{path}: {other:?}"),
    }
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-3
}

/// A 129029 with a live differential fix.
fn gnss() -> Payload {
    let mut p = Payload::new(129029);
    p.set("latitude", 45.0)
        .set("longitude", -90.0)
        .raw("method", 2)
        .raw("integrity", 1);
    p.set("altitude", 12.0)
        .set("numberOfSvs", 9.0)
        .set("hdop", 0.8)
        .set("pdop", 1.4);
    p.set("geoidalSeparation", -20.0);
    p
}

#[test]
fn the_tables_are_well_formed() {
    let mut seen = BTreeSet::new();
    let mut ranks: BTreeMap<&str, BTreeSet<u8>> = BTreeMap::new();
    for row in ROWS {
        assert!(Path::new(row.path).is_ok(), "{}", row.path);
        assert!(!row.timeout.is_zero());
        assert!(
            seen.insert((row.pgn, row.field, row.path)),
            "{} {}",
            row.pgn,
            row.field
        );
        ranks.entry(row.path).or_default().insert(row.rank);
        // One path has one timeout, whichever network it comes from.
        for other in ROWS_0183.iter().filter(|o| o.path == row.path) {
            assert_eq!(other.timeout, row.timeout, "{}", row.path);
        }
        for other in ROWS.iter().filter(|o| o.path == row.path) {
            assert_eq!(other.timeout, row.timeout, "{}", row.path);
        }
    }
    assert!(!ranks.is_empty());
    for (path, ranks) in ranks {
        let expected: BTreeSet<u8> = (1..=u8::try_from(ranks.len()).unwrap()).collect();
        assert_eq!(ranks, expected, "{path}");
    }
}

#[test]
fn a_gnss_fix_fills_position_and_quality() {
    let r = reports(&gnss());
    let Some(Report::Value {
        value: Value::Position(at),
        ..
    }) = r.get("navigation.position")
    else {
        panic!("{r:?}");
    };
    assert!(close(at.latitude_degrees(), 45.0) && close(at.longitude_degrees(), -90.0));
    assert!(close(number(&r, "navigation.gnss.satellites"), 9.0));
    assert!(close(number(&r, "navigation.gnss.horizontalDilution"), 0.8));
    assert!(close(number(&r, "navigation.gnss.positionDilution"), 1.4));
    assert!(close(number(&r, "navigation.gnss.antennaAltitude"), 12.0));
    assert!(close(
        number(&r, "navigation.gnss.geoidalSeparation"),
        -20.0
    ));
    assert_eq!(word(&r, "navigation.gnss.methodQuality"), "DGNSS fix");
    assert_eq!(word(&r, "navigation.gnss.integrity"), "Safe");
    assert_eq!(r.len(), 8);
}

#[test]
fn a_method_that_is_not_live_voids_the_position_and_the_altitude_only() {
    let words = [
        (0, "no GPS", false),
        (1, "GNSS Fix", true),
        (2, "DGNSS fix", true),
        (3, "Precise GNSS", true),
        (4, "RTK fixed integer", true),
        (5, "RTK float", true),
        (6, "Estimated (DR) mode", false),
        (7, "Manual input", false),
        (8, "Simulator mode", false),
    ];
    for (method, expected, live) in words {
        let mut p = gnss();
        p.raw("method", method);
        let r = reports(&p);
        assert_eq!(word(&r, "navigation.gnss.methodQuality"), expected);
        for path in ["navigation.position", "navigation.gnss.antennaAltitude"] {
            assert_eq!(r[path] != Report::NoValidData, live, "{method} {path}");
        }
        assert!(close(number(&r, "navigation.gnss.satellites"), 9.0));
    }
    // No method is not known to be live, and an empty position that is not live still says so.
    let mut p = Payload::new(129029);
    let r = reports(&p);
    assert_eq!(r["navigation.position"], Report::NoValidData);
    assert_eq!(r["navigation.gnss.antennaAltitude"], Report::NoValidData);
    assert_eq!(r["navigation.datetime"], Report::NoValidData);
    // Integrity is a 2-bit field with no "unknown": all ones is the code for "Unsafe".
    assert_eq!(word(&r, "navigation.gnss.integrity"), "Unsafe");
    assert_eq!(r.len(), 4);
    p.raw("integrity", 0);
    assert_eq!(
        word(&reports(&p), "navigation.gnss.integrity"),
        "no Integrity checking"
    );
    for (raw, expected) in [(2, "Caution"), (3, "Unsafe")] {
        p.raw("integrity", raw);
        assert_eq!(word(&reports(&p), "navigation.gnss.integrity"), expected);
    }
}

#[test]
fn a_device_whose_fix_is_not_live_voids_its_rapid_position_and_course_too() {
    let mut mapper = Mapper::new(Origin::new("can0"));
    let mut fast = Payload::new(129025);
    fast.set("latitude", 45.0).set("longitude", -90.0);
    let mut cog = Payload::new(129026);
    cog.raw("cogReference", 0).set("cog", 1.5).set("sog", 3.2);
    let mut estimated = gnss();
    estimated.raw("method", 6);

    let mut voided = |payload: &Payload, address: u8, millis: u64| {
        let mut message = payload.message();
        message.source = address;
        let entries = mapper.entries(&message, Monotonic::from_millis(millis));
        assert!(!entries.is_empty());
        entries.iter().all(|e| e.report == Report::NoValidData)
    };

    assert!(!voided(&fast, 35, 0));
    voided(&estimated, 35, 1000);
    assert!(voided(&fast, 35, 1100));
    assert!(voided(&cog, 35, 1100));
    // Another device is not concerned.
    assert!(!voided(&fast, 36, 1100));
    // It holds for 10 s after the device last said so.
    assert!(voided(&fast, 35, 11_000));
    assert!(!voided(&fast, 35, 11_001));
    // A live fix ends it at once.
    voided(&estimated, 35, 12_000);
    voided(&gnss(), 35, 12_500);
    assert!(!voided(&fast, 35, 12_600));
}

#[test]
fn the_rapid_position_and_the_dilutions() {
    let mut p = Payload::new(129025);
    p.set("latitude", 45.0).set("longitude", -90.0);
    assert_eq!(
        reports(&p).keys().collect::<Vec<_>>(),
        ["navigation.position"]
    );
    let mut p = Payload::new(129539);
    p.set("hdop", 1.1);
    assert!(close(
        number(&reports(&p), "navigation.gnss.horizontalDilution"),
        1.1
    ));
}

// SPEC-0179, criterion 2.
#[test]
fn the_dilutions_say_the_vertical_one_and_the_dimension() {
    const VDOP: &str = "navigation.gnss.verticalDilution";
    const DIMENSION: &str = "navigation.gnss.fixDimension";
    for (raw, expected) in [(1, "2D"), (2, "3D")] {
        let mut p = Payload::new(129539);
        p.set("vdop", 1.7).raw("actualMode", raw);
        let r = reports(&p);
        assert!(close(number(&r, VDOP), 1.7), "{raw}");
        assert_eq!(word(&r, DIMENSION), expected);
    }
    // One dimension and automatic say neither.
    for raw in [0, 3] {
        let mut p = Payload::new(129539);
        p.raw("actualMode", raw);
        let r = reports(&p);
        assert!(
            matches!(r.get(DIMENSION), Some(Report::NoValidData)),
            "{raw}: {r:?}"
        );
    }
    let mut p = Payload::new(129539);
    p.set("hdop", 1.1);
    let r = reports(&p);
    assert!(!r.contains_key(DIMENSION) && !r.contains_key(VDOP), "{r:?}");
}

#[test]
fn course_and_heading_follow_their_reference() {
    for (raw, cog, other) in [
        (
            0,
            "navigation.courseOverGroundTrue",
            "navigation.courseOverGroundMagnetic",
        ),
        (
            1,
            "navigation.courseOverGroundMagnetic",
            "navigation.courseOverGroundTrue",
        ),
    ] {
        let mut p = Payload::new(129026);
        p.raw("cogReference", raw).set("cog", 1.5).set("sog", 3.2);
        let r = reports(&p);
        assert!(close(number(&r, cog), 1.5));
        assert!(!r.contains_key(other));
        assert!(close(number(&r, "navigation.speedOverGround"), 3.2));
    }
    // Error (2) and unknown (3) are no reference.
    for raw in [2, 3] {
        let mut p = Payload::new(129026);
        p.raw("cogReference", raw).set("cog", 1.5);
        assert!(reports(&p).is_empty(), "{raw}");
    }

    let mut p = Payload::new(127250);
    p.raw("reference", 0)
        .set("heading", 1.0)
        .set("deviation", 0.1)
        .set("variation", -0.2);
    let r = reports(&p);
    assert!(close(number(&r, "navigation.headingTrue"), 1.0));
    assert!(!r.contains_key("navigation.headingMagnetic"));
    assert!(close(number(&r, "navigation.magneticDeviation"), 0.1));
    assert!(close(number(&r, "navigation.magneticVariation"), -0.2));

    // A magnetic heading is corrected for deviation, across north.
    for (heading, deviation, expected) in [(1.0, 0.1, 1.1), (6.2, 0.2, 6.4 - std::f64::consts::TAU)]
    {
        let mut p = Payload::new(127250);
        p.raw("reference", 1)
            .set("heading", heading)
            .set("deviation", deviation);
        assert!(close(
            number(&reports(&p), "navigation.headingMagnetic"),
            expected
        ));
    }
    let mut p = Payload::new(127250);
    p.raw("reference", 1).set("heading", 1.0);
    assert!(close(
        number(&reports(&p), "navigation.headingMagnetic"),
        1.0
    ));
}

#[test]
fn motion_depth_log_and_rudder() {
    let mut p = Payload::new(127258);
    p.set("variation", 0.2);
    assert!(close(
        number(&reports(&p), "navigation.magneticVariation"),
        0.2
    ));
    let mut p = Payload::new(127251);
    p.set("rate", 0.05);
    assert!(close(number(&reports(&p), "navigation.rateOfTurn"), 0.05));
    let mut p = Payload::new(127257);
    p.set("yaw", 0.1).set("pitch", -0.2).set("roll", 0.3);
    let r = reports(&p);
    for (axis, value) in [("yaw", 0.1), ("pitch", -0.2), ("roll", 0.3)] {
        assert!(close(
            number(&r, &format!("navigation.attitude.{axis}")),
            value
        ));
    }
    let mut p = Payload::new(128259);
    p.set("speedWaterReferenced", 2.5)
        .set("speedGroundReferenced", 2.7);
    let r = reports(&p);
    assert!(close(number(&r, "navigation.speedThroughWater"), 2.5));
    assert!(close(number(&r, "navigation.speedOverGround"), 2.7));
    assert_eq!(r.len(), 2);
    let mut p = Payload::new(128267);
    p.set("depth", 7.5).set("offset", 0.5);
    let r = reports(&p);
    assert!(close(number(&r, "environment.depth.belowTransducer"), 7.5));
    assert!(close(number(&r, "environment.depth.belowSurface"), 8.0));
    assert!(close(
        number(&r, "environment.depth.surfaceToTransducer"),
        0.5
    ));
    assert_eq!(r.len(), 3);
    let mut p = Payload::new(128275);
    p.set("log", 5000.0).set("tripLog", 120.0);
    let r = reports(&p);
    assert!(close(number(&r, "navigation.log"), 5000.0));
    assert!(close(number(&r, "navigation.trip.log"), 120.0));
    let mut p = Payload::new(127245);
    p.raw("instance", 0).set("position", -0.3);
    assert!(close(number(&reports(&p), "steering.rudderAngle"), -0.3));
    p.raw("instance", 1);
    assert!(reports(&p).is_empty());
}

#[test]
fn the_wind_reference_picks_the_paths() {
    const W: &str = "environment.wind.";
    let expected: [(u64, &[&str]); 7] = [
        (0, &["directionTrue", "speedOverGround"]),
        (1, &["directionMagnetic", "speedOverGround"]),
        (2, &["angleApparent", "speedApparent"]),
        (3, &["angleTrueWater", "speedTrue"]),
        (4, &["angleTrueWater", "speedTrue"]),
        (5, &[]),
        (7, &[]),
    ];
    for (reference, paths) in expected {
        let mut p = Payload::new(130306);
        p.raw("reference", reference)
            .set("windSpeed", 6.0)
            .set("windAngle", 5.5);
        let r = reports(&p);
        let got: Vec<&str> = r.keys().map(|k| k.strip_prefix(W).unwrap()).collect();
        assert_eq!(got, paths, "{reference}");
    }
    // An angle from the bow is negative to port; a direction stays in [0, 2 pi).
    let mut p = Payload::new(130306);
    p.raw("reference", 2).set("windAngle", 5.5);
    assert!(close(
        number(&reports(&p), "environment.wind.angleApparent"),
        5.5 - std::f64::consts::TAU
    ));
    p.raw("reference", 0);
    assert!(close(
        number(&reports(&p), "environment.wind.directionTrue"),
        5.5
    ));
}

#[test]
fn water_air_and_pressure_follow_their_source() {
    const SEA: &str = "environment.water.temperature";
    const AIR: &str = "environment.outside.temperature";
    const DEW: &str = "environment.outside.dewPointTemperature";
    for (pgn, source, value) in [
        (130316, "source", "temperature"),
        (130312, "source", "actualTemperature"),
        (130311, "temperatureSource", "temperature"),
    ] {
        for (raw, path) in [(0, Some(SEA)), (1, Some(AIR)), (9, Some(DEW)), (2, None)] {
            let mut p = Payload::new(pgn);
            p.raw(source, raw).set(value, 290.0);
            let r = reports(&p);
            assert_eq!(r.keys().next().map(String::as_str), path, "{pgn} {raw}");
            if let Some(path) = path {
                assert!(close(number(&r, path), 290.0));
            }
        }
    }
    let mut p = Payload::new(130310);
    p.set("waterTemperature", 285.0)
        .set("outsideAmbientAirTemperature", 291.0);
    p.set("atmosphericPressure", 101_300.0);
    let r = reports(&p);
    assert!(close(number(&r, SEA), 285.0));
    assert!(close(number(&r, AIR), 291.0));
    assert!(close(number(&r, "environment.outside.pressure"), 101_300.0));

    const HUMIDITY: &str = "environment.outside.relativeHumidity";
    for (pgn, source, value) in [
        (130313, "source", "actualHumidity"),
        (130311, "humiditySource", "humidity"),
    ] {
        let mut p = Payload::new(pgn);
        p.raw(source, 1).set(value, 55.0);
        assert!(close(number(&reports(&p), HUMIDITY), 0.55), "{pgn}");
        p.raw(source, 0);
        assert!(reports(&p).is_empty(), "{pgn}");
    }
    let mut p = Payload::new(130314);
    p.raw("source", 0).set("pressure", 101_000.0);
    assert!(close(
        number(&reports(&p), "environment.outside.pressure"),
        101_000.0
    ));
    p.raw("source", 1);
    assert!(reports(&p).is_empty());
    let mut p = Payload::new(130311);
    p.set("atmosphericPressure", 100_500.0);
    assert!(close(
        number(&reports(&p), "environment.outside.pressure"),
        100_500.0
    ));
}

#[test]
fn an_unknown_field_gives_no_entry_never_zero() {
    let pgns: BTreeSet<u32> = ROWS.iter().map(|r| r.pgn).collect();
    for pgn in pgns {
        // 129029 alone speaks when it is empty: it says the fix is not live (tested above).
        if pgn != 129029 {
            assert!(reports(&Payload::new(pgn)).is_empty(), "{pgn}");
        }
    }
}

#[test]
fn the_source_names_the_connection_the_address_the_instance_and_the_pgn() {
    let source = |p: &Payload| {
        entries(&p.message(), &Origin::new("can0"))[0]
            .source
            .clone()
    };
    let mut p = Payload::new(128267);
    p.set("depth", 3.0);
    assert_eq!(source(&p), SourceId::new("nmea2000:can0:35:128267"));
    let mut p = Payload::new(130316);
    p.raw("source", 0)
        .raw("instance", 2)
        .set("temperature", 285.0);
    assert_eq!(source(&p), SourceId::new("nmea2000:can0:35.2:130316"));
    // The other messages a device sends for several sensors name the instance too.
    for (pgn, field, value, instance) in [
        (130312, "source", "actualTemperature", 4),
        (130313, "source", "actualHumidity", 5),
        (130314, "source", "pressure", 6),
    ] {
        let mut p = Payload::new(pgn);
        let kind = u64::from(pgn != 130314);
        p.raw(field, kind)
            .raw("instance", instance)
            .set(value, 50.0);
        let expected = format!("nmea2000:can0:35.{instance}:{pgn}");
        assert_eq!(source(&p), SourceId::new(&expected));
    }
    // A number with no row gives nothing.
    let mut other = p.message();
    other.pgn = 127488;
    assert!(entries(&other, &Origin::new("can0")).is_empty());
}

/// A store with the priority lists of the two connections.
struct Rig {
    clock: ManualClock,
    store: Store,
}

impl Rig {
    fn new() -> Self {
        Self {
            clock: ManualClock::new(),
            store: Store::new(store_config(&[Origin::new("gps"), Origin::new("can0")])),
        }
    }
}

#[test]
fn an_nmea2000_position_takes_over_from_a_silent_nmea0183_one_and_back() {
    let rmc = "$GPRMC,123519,A,4807.038,N,01131.000,E,022.4,084.4,230394,003.1,W,A*";
    let rmc = format!(
        "{rmc}{:02X}",
        crate::nmea0183::checksum(&rmc[1..rmc.len() - 1])
    );
    let mut fast = Payload::new(129025);
    fast.set("latitude", 45.0).set("longitude", -90.0);
    let key = Key::own("navigation.position").unwrap();

    let mut rig = Rig::new();
    let preferred = [Origin::new("gps"), Origin::new("can0").with_tier(1)];
    rig.store = Store::new(store_config(&preferred));
    // Both every second; the RMC is silent after 3 s and back at 12 s: stale after 8 s, and selected
    // again after it has been back for the failback time (5 s).
    for millis in (0..=20_000_u64).step_by(100) {
        let now = Monotonic::from_millis(millis);
        rig.clock.set(now);
        if millis % 1000 == 0 {
            for e in entries(&fast.message(), &Origin::new("can0")) {
                rig.store.apply(now, &e.key, &e.source, e.report);
            }
            if millis <= 3000 || millis >= 12_000 {
                for statement in
                    crate::receive::receive(rmc.as_bytes(), &Origin::new("gps")).unwrap()
                {
                    rig.store.apply_statement(now, statement);
                }
            }
        }
        rig.store.tick(now);
        let reading = rig.store.cell().load().get(&key, now).expect("a position");
        let expected = if millis <= 8000 || millis >= 17_000 {
            "nmea0183:gps:GPRMC"
        } else {
            "nmea2000:can0:35:129025"
        };
        assert_eq!(reading.source, SourceId::new(expected), "at {millis} ms");
    }
}

proptest! {
    #[test]
    fn no_payload_panics_and_every_value_is_finite_on_a_path_of_the_table(
        index in 0..ROWS.len().max(1),
        data in proptest::collection::vec(any::<u8>(), 0..64),
    ) {
        if let Some(row) = ROWS.get(index) {
            let message = Message {
                pgn: row.pgn,
                priority: 2,
                source: 1,
                destination: None,
                time: None,
                data,
            };
            for e in entries(&message, &Origin::new("can0")) {
                let path = e.key.path.as_str();
                // Or a numbered place of the same messages (SPEC-0159).
                let numbered = ["environment.inside.", "tanks.", "propulsion."]
                    .iter()
                    .any(|start| path.starts_with(start))
                    && navcore::contract::of(path).is_some();
                prop_assert!(numbered || ROWS.iter().any(|r| r.path == path), "{}", path);
                if let Report::Value { value: Value::Number(n), .. } = e.report {
                    prop_assert!(n.is_finite());
                }
            }
        }
    }
}

// Criterion 7.
#[test]
fn the_quality_follows_the_position_to_the_same_address() {
    // 129025 gives a position and no quality; a 129029 without one gives the quality.
    let mut fast = Payload::new(129025);
    fast.set("latitude", 45.0).set("longitude", -90.0);
    let quality = |address: u8, method: u64| {
        let mut p = Payload::new(129029);
        p.raw("method", method);
        let mut message = p.message();
        message.source = address;
        message
    };

    let mut rig = Rig::new();
    let mut mapper = Mapper::new(Origin::new("can0"));
    let now = Monotonic::from_millis(100);
    rig.clock.set(now);
    // Another receiver's fix arrives first, so it would be chosen if the word chose freely.
    for message in [quality(36, 5), quality(35, 2), fast.message()] {
        for e in mapper.entries(&message, now) {
            // Only the second receiver sends a position.
            if e.key.path.as_str() != "navigation.position" || message.pgn == 129025 {
                rig.store.apply(now, &e.key, &e.source, e.report);
            }
        }
    }
    rig.store.tick(now);
    let key = Key::own("navigation.gnss.methodQuality").unwrap();
    let reading = rig.store.cell().load().get(&key, now).expect("a quality");
    assert_eq!(reading.source, SourceId::new("nmea2000:can0:35:129029"));
}

// Criterion 8: the offset of the depth, as for a DPT.
#[test]
fn the_offset_says_what_the_depth_is_measured_from() {
    const D: &str = "environment.depth.";
    let report = |depth: Option<f64>, offset: Option<f64>| {
        let mut p = Payload::new(128267);
        if let Some(depth) = depth {
            p.set("depth", depth);
        }
        if let Some(offset) = offset {
            p.set("offset", offset);
        }
        reports(&p)
    };
    let below_keel = report(Some(5.0), Some(-1.5));
    assert!(close(number(&below_keel, &format!("{D}belowKeel")), 3.5));
    assert!(close(
        number(&below_keel, &format!("{D}transducerToKeel")),
        1.5
    ));
    assert_eq!(below_keel.len(), 3);
    // In the mud: given as it is.
    let mud = report(Some(5.0), Some(-6.0));
    assert!(close(number(&mud, &format!("{D}belowKeel")), -1.0));
    for offset in [Some(0.0), None] {
        assert_eq!(report(Some(5.0), offset).len(), 1, "{offset:?}");
    }
    let alone = report(None, Some(0.5));
    assert_eq!(alone.len(), 1);
    assert!(close(
        number(&alone, &format!("{D}surfaceToTransducer")),
        0.5
    ));
}

// ---- SPEC-0081: sources are devices

const GPS_A: u64 = 0xC050_8C00_2260_0001;
const GPS_B: u64 = 0xC050_8C00_2260_0002;

fn claim(address: u8, name: u64) -> Message {
    Message {
        pgn: 60_928,
        priority: 6,
        source: address,
        destination: None,
        time: None,
        data: name.to_le_bytes().to_vec(),
    }
}

fn rapid_from(address: u8) -> Message {
    let mut p = Payload::new(129025);
    p.set("latitude", 45.0).set("longitude", -122.0);
    let mut message = p.message();
    message.source = address;
    message
}

fn source_of(mapper: &mut Mapper, message: &Message) -> String {
    mapper.entries(message, Monotonic::ZERO)[0]
        .source
        .as_str()
        .to_owned()
}

fn named(name: u64) -> String {
    format!("nmea2000:can0:n{name:016x}:129025")
}

fn by_address(address: u8) -> String {
    format!("nmea2000:can0:{address}:129025")
}

fn mapper() -> Mapper {
    Mapper::new(Origin::new("can0"))
}

// Criteria 1 and 2.
#[test]
fn a_device_keeps_its_source_when_addresses_are_swapped() {
    let mut m = mapper();
    assert_eq!(source_of(&mut m, &rapid_from(1)), by_address(1));
    let _ = m.claim(&claim(1, GPS_A));
    let _ = m.claim(&claim(2, GPS_B));
    assert_eq!(source_of(&mut m, &rapid_from(1)), named(GPS_A));
    assert_eq!(source_of(&mut m, &rapid_from(2)), named(GPS_B));
    let _ = m.claim(&claim(2, GPS_A));
    // Device B has not claimed yet: nobody is known at address 1.
    assert_eq!(source_of(&mut m, &rapid_from(1)), by_address(1));
    let _ = m.claim(&claim(1, GPS_B));
    assert_eq!(source_of(&mut m, &rapid_from(2)), named(GPS_A));
    assert_eq!(source_of(&mut m, &rapid_from(1)), named(GPS_B));
}

#[test]
fn the_instance_stays_part_of_the_source() {
    let mut p = Payload::new(130312);
    p.raw("instance", 2)
        .raw("source", 0)
        .set("actualTemperature", 290.0);
    let mut m = mapper();
    let _ = m.claim(&claim(35, GPS_A));
    assert_eq!(
        source_of(&mut m, &p.message()),
        format!("nmea2000:can0:n{GPS_A:016x}.2:130312")
    );
}

// Criteria 3 and 4.
#[test]
fn a_claim_replaces_who_was_at_the_address() {
    let mut m = mapper();
    let _ = m.claim(&claim(1, GPS_A));
    let _ = m.claim(&claim(1, GPS_B));
    assert_eq!(source_of(&mut m, &rapid_from(1)), named(GPS_B));
    for gone in [claim(254, GPS_B), claim(1, u64::MAX)] {
        let _ = m.claim(&claim(1, GPS_B));
        let _ = m.claim(&gone);
        assert_eq!(source_of(&mut m, &rapid_from(1)), by_address(1), "{gone:?}");
    }
    let mut short = claim(1, GPS_A);
    short.data.truncate(4);
    let _ = m.claim(&short);
    assert_eq!(source_of(&mut m, &rapid_from(1)), by_address(1));
}

fn estimated_from(address: u8) -> Message {
    let mut p = gnss();
    p.raw("method", 6);
    let mut message = p.message();
    message.source = address;
    message
}

fn voided(m: &mut Mapper, address: u8, at: Monotonic) -> bool {
    m.entries(&rapid_from(address), at)[0].report == Report::NoValidData
}

// Criterion 5.
#[test]
fn what_a_device_said_about_its_fix_moves_with_it() {
    let later = Monotonic::ZERO.plus(std::time::Duration::from_secs(1));
    let mut m = mapper();
    let _ = m.claim(&claim(1, GPS_A));
    let _ = m.claim(&claim(2, GPS_B));
    m.entries(&estimated_from(1), Monotonic::ZERO);
    assert!(voided(&mut m, 1, later) && !voided(&mut m, 2, later));
    let _ = m.claim(&claim(2, GPS_A));
    let _ = m.claim(&claim(1, GPS_B));
    assert!(voided(&mut m, 2, later), "the estimating device moved to 2");
    assert!(!voided(&mut m, 1, later), "the other one never said so");
    // Said before the claim was heard.
    let mut m = mapper();
    m.entries(&estimated_from(1), Monotonic::ZERO);
    let _ = m.claim(&claim(1, GPS_A));
    assert!(voided(&mut m, 1, later));
}

// Criterion 5: whatever takes a name off an address, what was said there stays said.
#[test]
fn a_claim_that_takes_the_name_away_leaves_the_fix_not_live() {
    let later = Monotonic::ZERO.plus(std::time::Duration::from_secs(1));
    let mut short = claim(1, GPS_B);
    short.data.truncate(4);
    for taken in [
        short,
        claim(1, u64::MAX),
        claim(254, GPS_A),
        claim(1, GPS_B),
    ] {
        let mut m = mapper();
        let _ = m.claim(&claim(1, GPS_A));
        m.entries(&estimated_from(1), Monotonic::ZERO);
        let _ = m.claim(&taken);
        assert!(voided(&mut m, 1, later), "{taken:?}");
    }
}

#[test]
fn course_and_speed_are_voided_at_the_new_address_too() {
    let mut p = Payload::new(129026);
    p.raw("cogReference", 0).set("cog", 1.0).set("sog", 3.0);
    let mut message = p.message();
    message.source = 2;
    let mut m = mapper();
    let _ = m.claim(&claim(1, GPS_A));
    m.entries(&estimated_from(1), Monotonic::ZERO);
    let _ = m.claim(&claim(2, GPS_A));
    let found = m.entries(&message, Monotonic::ZERO);
    assert_eq!(found.len(), 2);
    for entry in found {
        assert_eq!(entry.report, Report::NoValidData);
        assert!(entry.source.as_str().contains(&format!(":n{GPS_A:016x}:")));
    }
}

// Criterion 6.
#[test]
fn ais_messages_are_attributed_to_the_device() {
    let mut m = mapper();
    let _ = m.claim(&claim(43, GPS_A));
    let message = Message {
        pgn: 129_038,
        priority: 4,
        source: 43,
        destination: None,
        time: None,
        data: vec![0; 28],
    };
    assert_eq!(
        m.source(&message).as_str(),
        format!("nmea2000:can0:n{GPS_A:016x}:129038")
    );
}

// Criterion 8.
#[test]
fn the_names_of_a_connection_are_bounded() {
    let mut m = mapper();
    for n in 0..512u64 {
        let _ = m.claim(&claim(1, n + 1));
    }
    assert_eq!(source_of(&mut m, &rapid_from(1)), named(512));
    let _ = m.claim(&claim(1, 1_000));
    assert_eq!(source_of(&mut m, &rapid_from(1)), by_address(1));
    // A name already known is still used.
    let _ = m.claim(&claim(1, 7));
    assert_eq!(source_of(&mut m, &rapid_from(1)), named(7));
}

proptest! {
    #[test]
    fn no_sequence_of_claims_panics(steps in prop::collection::vec((any::<u8>(), any::<u64>(), prop::collection::vec(any::<u8>(), 0..12)), 0..64)) {
        let mut m = mapper();
        for (address, name, data) in steps {
            let _ = m.claim(&claim(address, name));
            let mut raw = claim(address, name);
            raw.data = data;
            let _ = m.claim(&raw);
            let _ = m.entries(&rapid_from(address), Monotonic::ZERO);
        }
    }
}

#[test]
fn a_time_to_go_is_counted_from_a_live_fix_only() {
    for (method, seconds) in [(2, Some(100.0)), (6, None)] {
        let mut fix = gnss();
        fix.raw("method", method)
            .raw("date", 20_000)
            .set("time", 43_200.0);
        let mut navigation = Payload::new(129284);
        navigation.raw("etaDate", 20_000).set("etaTime", 43_300.0);
        let mut mapper = Mapper::new(Origin::new("can0"));
        mapper.course(&fix.message(), Monotonic::ZERO);
        let (_, statement) = mapper
            .course(&navigation.message(), Monotonic::ZERO)
            .expect("about the course");
        let says = statement.says.expect("says");
        assert_eq!(says.time_to_go.map(|(_, s)| s), seconds, "method {method}");
    }
}

// ---- engines, tanks and batteries (SPEC-0092)

/// The values of a payload by path, as numbers.
fn numbers(p: &Payload) -> BTreeMap<String, f64> {
    reports(p)
        .into_iter()
        .filter_map(|(path, report)| match report {
            Report::Value {
                value: Value::Number(n),
                ..
            } => Some((path, n)),
            _ => None,
        })
        .collect()
}

fn expect(p: &Payload, expected: &[(&str, f64)]) {
    let got = numbers(p);
    assert_eq!(got.len(), expected.len(), "{got:?}");
    for (path, value) in expected {
        assert!(close(got[*path], *value), "{path}: {got:?}");
    }
}

#[test]
fn an_engine_fills_its_paths_by_instance() {
    let mut p = Payload::new(127488);
    p.raw("instance", 1)
        .set("speed", 1800.0)
        .set("boostPressure", 120_000.0)
        .set("tiltTrim", 12.0);
    expect(
        &p,
        &[
            ("propulsion.engine1.revolutions", 30.0),
            ("propulsion.engine1.boostPressure", 120_000.0),
            ("propulsion.engine1.drive.trimState", 0.12),
        ],
    );
    let mut p = Payload::new(127489);
    p.raw("instance", 0)
        .set("oilPressure", 300_000.0)
        .set("oilTemperature", 350.0)
        .set("temperature", 355.0)
        .set("alternatorPotential", 14.2)
        .set("fuelRate", 3.6)
        .set("totalEngineHours", 7200.0)
        .set("coolantPressure", 90_000.0)
        .set("fuelPressure", 400_000.0)
        .set("engineLoad", 40.0)
        .set("engineTorque", 30.0);
    expect(
        &p,
        &[
            ("propulsion.engine0.oilPressure", 300_000.0),
            ("propulsion.engine0.oilTemperature", 350.0),
            ("propulsion.engine0.temperature", 355.0),
            ("propulsion.engine0.alternatorVoltage", 14.2),
            ("propulsion.engine0.fuel.rate", 1e-6),
            ("propulsion.engine0.runTime", 7200.0),
            ("propulsion.engine0.coolantPressure", 90_000.0),
            ("propulsion.engine0.fuel.pressure", 400_000.0),
            ("propulsion.engine0.engineLoad", 0.4),
            ("propulsion.engine0.engineTorque", 0.3),
        ],
    );
}

#[test]
fn a_transmission_says_its_gear_and_oil() {
    let mut p = Payload::new(127493);
    p.raw("instance", 1)
        .raw("transmissionGear", 2)
        .set("oilPressure", 500_000.0)
        .set("oilTemperature", 330.0);
    let r = reports(&p);
    assert_eq!(word(&r, "propulsion.engine1.transmission.gear"), "Reverse");
    assert!(close(
        number(&r, "propulsion.engine1.transmission.oilPressure"),
        500_000.0
    ));
    assert!(close(
        number(&r, "propulsion.engine1.transmission.oilTemperature"),
        330.0
    ));
    assert_eq!(r.len(), 3);
}

#[test]
fn a_tank_is_named_by_what_it_holds() {
    let kinds = [
        (0, "fuel"),
        (1, "freshWater"),
        (2, "wasteWater"),
        (3, "liveWell"),
        (4, "lubrication"),
        (5, "blackWater"),
    ];
    for (code, kind) in kinds {
        let mut p = Payload::new(127505);
        p.raw("instance", 2)
            .raw("type", code)
            .set("level", 75.0)
            .set("capacity", 200.0);
        let level = format!("tanks.{kind}.2.currentLevel");
        let capacity = format!("tanks.{kind}.2.capacity");
        expect(&p, &[(&level, 0.75), (&capacity, 0.2)]);
    }
    let mut p = Payload::new(127505);
    p.raw("instance", 2).raw("type", 6).set("level", 75.0);
    assert!(reports(&p).is_empty());
}

#[test]
fn a_battery_fills_its_paths() {
    let mut p = Payload::new(127508);
    p.raw("instance", 1)
        .set("voltage", 12.6)
        .set("current", -4.5)
        .set("temperature", 298.0);
    expect(
        &p,
        &[
            ("electrical.batteries.1.voltage", 12.6),
            ("electrical.batteries.1.current", -4.5),
            ("electrical.batteries.1.temperature", 298.0),
        ],
    );
    let mut p = Payload::new(127506);
    p.raw("instance", 1)
        .raw("dcType", 0)
        .set("stateOfCharge", 80.0)
        .set("stateOfHealth", 95.0)
        .set("timeRemaining", 3600.0);
    expect(
        &p,
        &[
            ("electrical.batteries.1.capacity.stateOfCharge", 0.8),
            ("electrical.batteries.1.capacity.stateOfHealth", 0.95),
            ("electrical.batteries.1.capacity.timeRemaining", 3600.0),
        ],
    );
    // A solar panel is not a battery.
    p.raw("dcType", 3);
    assert!(reports(&p).is_empty());
}

#[test]
fn an_instance_that_is_not_said_fills_nothing_and_each_has_its_own_source() {
    for pgn in [127_488, 127_505, 127_508] {
        let mut p = Payload::new(pgn);
        match pgn {
            127_488 => p.set("speed", 600.0),
            127_505 => p.raw("type", 0).set("level", 10.0),
            _ => p.set("voltage", 12.0),
        };
        assert!(reports(&p).is_empty(), "{pgn}");
    }
    let mut mapper = Mapper::new(Origin::new("can0"));
    for instance in [0, 1] {
        let mut p = Payload::new(127488);
        p.raw("instance", instance).set("speed", 600.0);
        let entries = mapper.entries(&p.message(), Monotonic::ZERO);
        assert_eq!(
            entries[0].source,
            SourceId::new(&format!("nmea2000:can0:35.{instance}:127488"))
        );
    }
}

/// The source that the store of `config` selects for a path after one 127488 of engine 0.
fn selected_of_engine_0(config: navcore::store::Config, path: &str) -> Option<SourceId> {
    let mut p = Payload::new(127488);
    p.raw("instance", 0).set("speed", 600.0);
    p.set("boostPressure", 100_000.0);
    let mut store = Store::new(config);
    for e in entries(&p.message(), &Origin::new("can0")) {
        store.apply(Monotonic::ZERO, &e.key, &e.source, e.report);
    }
    store.tick(Monotonic::ZERO);
    let key = Key::own(path).unwrap();
    store
        .cell()
        .load()
        .get(&key, Monotonic::ZERO)
        .map(|r| r.source)
}

// SPEC-0092 criterion 5: a path that sentences or an assigned transducer fill too.
#[test]
fn a_path_that_others_fill_too_still_takes_an_nmea2000_value() {
    let can = SourceId::new("nmea2000:can0:35.0:127488");
    let origins = [Origin::new("can0")];
    for path in [
        "propulsion.engine0.revolutions",
        "propulsion.engine0.boostPressure",
    ] {
        let assigned = Assignment::new('P', "boost", "propulsion.engine0.boostPressure").unwrap();
        for config in [
            store_config(&origins),
            store_config_with(&origins, &[assigned]),
        ] {
            assert_eq!(
                selected_of_engine_0(config, path),
                Some(can.clone()),
                "{path}"
            );
        }
    }
}

// SPEC-0092 criterion 6.
#[test]
fn an_instance_of_16_or_more_fills_nothing() {
    for (instance, filled) in [(15, true), (16, false), (252, false)] {
        let mut p = Payload::new(127508);
        p.raw("instance", instance).set("voltage", 12.0);
        assert_eq!(!reports(&p).is_empty(), filled, "{instance}");
    }
}

#[test]
fn every_engine_tank_and_battery_message_needs_its_instance() {
    for (pgn, field, value) in [
        (127_489, "temperature", 350.0),
        (127_493, "oilPressure", 500_000.0),
        (127_506, "stateOfCharge", 50.0),
    ] {
        let mut p = Payload::new(pgn);
        if pgn == 127_506 {
            p.raw("dcType", 0);
        }
        p.set(field, value);
        assert!(reports(&p).is_empty(), "{pgn}");
    }
}

#[test]
fn each_gear_has_its_word_and_an_unknown_one_none() {
    for (gear, expected) in [(0, Some("Forward")), (1, Some("Neutral")), (3, None)] {
        let mut p = Payload::new(127493);
        p.raw("instance", 0).raw("transmissionGear", gear);
        let r = reports(&p);
        assert_eq!(r.len(), usize::from(expected.is_some()), "{gear}");
        if let Some(expected) = expected {
            assert_eq!(word(&r, "propulsion.engine0.transmission.gear"), expected);
        }
    }
}

#[test]
fn an_address_that_changes_hands_withdraws_its_instances() {
    let mut mapper = Mapper::new(Origin::new("can0"));
    let mut p = Payload::new(127508);
    p.raw("instance", 1).set("voltage", 12.0);
    let source = mapper.entries(&p.message(), Monotonic::ZERO)[0]
        .source
        .clone();
    let mut claim = p.message();
    claim.pgn = ADDRESS_CLAIM;
    claim.data = vec![1, 2, 3, 4, 5, 6, 7, 8];
    let gone = mapper.claim(&claim);
    assert!(
        gone.iter()
            .any(|prefix| source.as_str().starts_with(prefix)),
        "{gone:?}"
    );
}

// SPEC-0092 criterion 4.
#[test]
fn a_received_message_of_each_pgn_gives_values() {
    let mut messages = Vec::new();
    for (pgn, field, value) in [
        (127_488, "speed", 600.0),
        (127_489, "temperature", 350.0),
        (127_493, "oilPressure", 500_000.0),
        (127_505, "level", 50.0),
        (127_506, "stateOfCharge", 50.0),
        (127_508, "voltage", 12.0),
    ] {
        let mut p = Payload::new(pgn);
        p.raw("instance", 0).set(field, value);
        match pgn {
            127_505 => p.raw("type", 0),
            127_506 => p.raw("dcType", 0),
            _ => &mut p,
        };
        messages.push(p);
    }
    let format = GatewayFormat::ActisenseAscii;
    let mut gateway = Gateway::new(Origin::new("can0"), format);
    for p in messages {
        let data: String = p.data.iter().map(|b| format!("{b:02X}")).collect();
        let line = format!("A173321.107 23FF2 {:05X} {data}", p.pgn);
        let received = gateway.receive(Duration::from_secs(1), line.as_bytes());
        assert!(
            matches!(received, Ok(Received::Values(_))),
            "{}: {received:?}",
            p.pgn
        );
    }
}

// SPEC-0097 criterion 2.
#[test]
fn each_known_trim_tab_fills_its_path() {
    let message = |data: Vec<u8>| Message {
        pgn: 130_576,
        priority: 2,
        source: 35,
        destination: None,
        time: None,
        data,
    };
    let filled = |data: Vec<u8>| -> Vec<(String, Report)> {
        mapper()
            .entries(&message(data), Monotonic::ZERO)
            .into_iter()
            .map(|e| (e.key.path.as_str().to_owned(), e.report))
            .collect()
    };
    let both = filled(vec![100, 0, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF]);
    let paths: Vec<&str> = both.iter().map(|(path, _)| path.as_str()).collect();
    assert_eq!(
        paths,
        ["steering.trimTab.port", "steering.trimTab.starboard"]
    );
    let one = filled(vec![127, 50, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF]);
    assert_eq!(one.len(), 1);
    assert!(
        matches!(&one[0], (path, Report::Value { value: Value::Number(n), .. })
            if path == "steering.trimTab.starboard" && *n == 0.5),
        "{one:?}"
    );
}

// SPEC-0114, criterion 5.
#[test]
fn a_man_overboard_notification_says_overboard_test_or_over() {
    for (status, says) in [
        (0, MobSays::Overboard),
        (1, MobSays::Overboard),
        (2, MobSays::Test),
        (3, MobSays::Over),
        (7, MobSays::Overboard),
    ] {
        let mut p = Payload::new(127233);
        p.raw("mobEmitterId", 9).raw("manOverboardStatus", status);
        let report = Mapper::man_overboard(&p.message()).expect("a notification");
        assert_eq!((report.emitter, report.says), (Some(9), says), "{status}");
    }
    let mut short = Payload::new(127233).message();
    for len in 0..6 {
        short.data = vec![0; len];
        assert_eq!(Mapper::man_overboard(&short), None, "{len}");
    }
    short.data = vec![0; 6];
    assert!(Mapper::man_overboard(&short).is_some());
    assert_eq!(Mapper::man_overboard(&Payload::new(127488).message()), None);
}

// SPEC-0112, criteria 1, 6 and 7: the status words of an engine and its transmission.
#[test]
fn the_status_words_are_told_with_their_device_and_instance() {
    let mut engine = Payload::new(127489);
    engine
        .raw("instance", 1)
        .raw("discreteStatus1", 0b10)
        .raw("discreteStatus2", 0xffff);
    let (device, report) = mapper().status(&engine.message()).expect("a status");
    assert!(device.starts_with("nmea2000:"), "{device}");
    assert!(!device.ends_with("127489"), "{device}");
    assert_eq!(
        (report.part, report.instance, report.words),
        (EnginePart::Engine, 1, [Some(2), None])
    );

    let mut gearbox = Payload::new(127493);
    gearbox.raw("instance", 0).raw("discreteStatus1", 0b100);
    let (_, report) = mapper().status(&gearbox.message()).expect("a status");
    assert_eq!(
        (report.part, report.instance, report.words),
        (EnginePart::Transmission, 0, [Some(4), None])
    );

    // Nothing is given: no status.
    engine.raw("discreteStatus1", 0xffff);
    assert_eq!(mapper().status(&engine.message()), None);
    gearbox.raw("discreteStatus1", 0xff);
    assert_eq!(mapper().status(&gearbox.message()), None);
    gearbox.raw("discreteStatus1", 1).raw("instance", 0xff);
    assert_eq!(mapper().status(&gearbox.message()), None);
    assert_eq!(mapper().status(&Payload::new(127488).message()), None);
}

// SPEC-0111: what 126983 says by its state, type and trigger.
#[test]
fn an_alert_message_says_active_over_or_nothing() {
    let mapper = Mapper::new(Origin::new("bus"));
    let said = |alert_type: u64, state: u64, trigger: u64| {
        let mut p = Payload::new(126983);
        p.raw("alertType", alert_type)
            .raw("alertId", 9)
            .raw("alertState", state)
            .raw("triggerCondition", trigger)
            .raw("acknowledgeStatus", 0);
        mapper.device_alert(&p.message()).expect("an alert").says
    };
    for (code, priority) in [
        (1, Priority::Emergency),
        (2, Priority::Alarm),
        (5, Priority::Warning),
        (8, Priority::Caution),
        (9, Priority::Warning),
    ] {
        let DeviceSays::Active {
            priority: found, ..
        } = said(code, 2, 1)
        else {
            panic!("active");
        };
        assert_eq!(found, priority, "{code}");
    }
    for (state, acknowledged) in [(3, false), (4, true), (5, false)] {
        let DeviceSays::Active {
            acknowledged: found,
            ..
        } = said(2, state, 1)
        else {
            panic!("active {state}");
        };
        assert_eq!(found, acknowledged, "{state}");
    }
    assert_eq!(said(2, 0, 1), DeviceSays::Over);
    assert_eq!(said(2, 1, 1), DeviceSays::Over);
    assert_eq!(said(2, 2, 2), DeviceSays::Nothing);
    // With no number it names no alert, and another PGN is none.
    assert_eq!(mapper.device_alert(&Payload::new(126983).message()), None);
    assert_eq!(mapper.device_alert(&Payload::new(127488).message()), None);
}

// SPEC-0111, criterion 6: the words name the same alert as its state.
#[test]
fn the_words_of_an_alert_name_the_same_alert() {
    let mapper = Mapper::new(Origin::new("bus"));
    let about = |p: &mut Payload| {
        p.raw("alertSystem", 1)
            .raw("alertSubSystem", 2)
            .raw("alertId", 9)
            .raw("dataSourceNetworkIdName", 0xabc)
            .raw("dataSourceInstance", 3)
            .raw("dataSourceIndexSource", 4);
    };
    let mut state = Payload::new(126983);
    about(&mut state);
    state.raw("alertState", 2);
    let state = mapper.device_alert(&state.message()).expect("state");
    let mut message = Payload::new(126985).message();
    let mut words = Payload::new(126985);
    about(&mut words);
    let definition = definitions(126985)[0];
    let fixed = definition
        .fields
        .iter()
        .find(|f| f.id == "alertTextDescription")
        .expect("a text");
    message.data = words.data[..usize::from(fixed.bit_offset) / 8].to_vec();
    message.data.extend([6, 1]);
    message.data.extend(b"Fire");
    message.data.extend([2, 1]);
    let words = mapper.device_alert(&message).expect("words");
    assert_eq!(words.says, DeviceSays::Text("Fire".to_owned()));
    assert_eq!(
        (words.device, words.about, words.number),
        (state.device, state.about, state.number)
    );
}

/// SPEC-0190, criterion 10: the engine's own claim is told by its NAME, and anything else by its
/// address.
#[test]
fn only_what_the_engine_said_is_its_own() {
    let said = |pgn: u32, source: u8, data: Vec<u8>| crate::n2k::Message {
        pgn,
        priority: 6,
        source,
        destination: None,
        time: None,
        data,
    };
    let claim = |name: u64| said(60_928, 9, name.to_le_bytes().to_vec());
    let mut mapper = Mapper::new(Origin::new("can0"));
    // Before it joins, nothing is: not even a claim that cannot be read.
    assert!(!mapper.is_own(&said(60_928, 9, Vec::new())));
    assert!(!mapper.is_own(&said(127_250, 100, Vec::new())));
    mapper.set_own(&OwnDevice {
        name: Some(7),
        addresses: vec![100],
    });
    assert!(mapper.is_own(&claim(7)));
    assert!(!mapper.is_own(&claim(8)));
    assert!(mapper.is_own(&said(127_250, 100, Vec::new())));
    assert!(!mapper.is_own(&said(127_250, 101, Vec::new())));
}

mod products;
