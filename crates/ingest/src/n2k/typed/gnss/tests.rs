//! Tests for SPEC-0037. Payloads are built from the vendored layouts (`pgn::definitions`), never from a
//! second copy of them.

use super::*;
use crate::n2k::typed::tests::hand_written;
use crate::n2k::typed::tests::{blank, code, info, near, set, write};
use crate::n2k::typed::{Typed, typed};

const SYSTEM: u32 = 126992;
const TIME_DATE: u32 = 129033;
const GNSS: u32 = 129029;
const DOPS: u32 = 129539;

/// The fixed part of 129029 in bytes; each reference station adds [`STATION`].
const GNSS_FIXED: usize = 43;
/// One repetition of the reference stations, in bytes.
const STATION: usize = 4;

fn system(p: &[u8]) -> SystemTime {
    match typed(SYSTEM, p) {
        Some(Typed::SystemTime(v)) => v,
        other => panic!("expected 126992, got {other:?}"),
    }
}

fn time_date(p: &[u8]) -> TimeDate {
    match typed(TIME_DATE, p) {
        Some(Typed::TimeDate(v)) => v,
        other => panic!("expected 129033, got {other:?}"),
    }
}

fn gnss(p: &[u8]) -> GnssPosition {
    match typed(GNSS, p) {
        Some(Typed::GnssPosition(v)) => v,
        other => panic!("expected 129029, got {other:?}"),
    }
}

fn dops(p: &[u8]) -> GnssDops {
    match typed(DOPS, p) {
        Some(Typed::GnssDops(v)) => v,
        other => panic!("expected 129539, got {other:?}"),
    }
}

/// Sets a field to the raw value the database gives for `what` ("unknown", "out of range" or
/// "reserved"); false when it gives none for that field.
fn special(payload: &mut [u8], pgn: u32, id: &str, what: &str) -> bool {
    let f = info(pgn, id);
    let raw = match what {
        "unknown" => f.unknown,
        "out of range" => f.out_of_range,
        _ => f.reserved,
    };
    match raw {
        Some(raw) => {
            code(payload, pgn, id, raw as u64);
            true
        }
        None => false,
    }
}

/// A 129029 payload whose every field is unknown, with room for `stations` repetitions that are all
/// unknown too, and the count set to `count`.
fn unknown_gnss(stations: usize, count: u64) -> Vec<u8> {
    let mut p = vec![0xFF; GNSS_FIXED + STATION * stations];
    // The three 64-bit fields have no unknown value in the database; leave them at zero.
    for id in ["latitude", "longitude", "altitude"] {
        code(&mut p, GNSS, id, 0);
    }
    code(&mut p, GNSS, "integrity", 0);
    code(&mut p, GNSS, "referenceStations", count);
    p
}

/// Writes the fields of one reference station (`n` counted from 0) of a 129029 payload.
fn station(p: &mut [u8], n: usize, kind: u64, id: u64, age: f64) {
    let shift = 8 * STATION * n;
    let t = info(GNSS, "referenceStationType");
    let i = info(GNSS, "referenceStationId");
    let a = info(GNSS, "ageOfDgnssCorrections");
    write(
        p,
        usize::from(t.bit_offset) + shift,
        usize::from(t.bit_length),
        kind,
    );
    write(
        p,
        usize::from(i.bit_offset) + shift,
        usize::from(i.bit_length),
        id,
    );
    let raw = (age / a.resolution).round() as u64;
    write(
        p,
        usize::from(a.bit_offset) + shift,
        usize::from(a.bit_length),
        raw,
    );
}

// ---- criterion 1

#[test]
fn each_pgn_gives_its_own_variant() {
    assert!(matches!(typed(SYSTEM, &[0; 8]), Some(Typed::SystemTime(_))));
    assert!(matches!(
        typed(TIME_DATE, &[0; 8]),
        Some(Typed::TimeDate(_))
    ));
    assert!(matches!(
        typed(GNSS, &[0; GNSS_FIXED]),
        Some(Typed::GnssPosition(_))
    ));
    assert!(matches!(typed(DOPS, &[0; 8]), Some(Typed::GnssDops(_))));
    // The neighbours are not in the table.
    for pgn in [
        126991, 126994, 129030, 129032, 129034, 129538, 129541, 129545,
    ] {
        assert_eq!(hand_written(pgn, &[0; GNSS_FIXED]), None, "{pgn}");
    }
}

// ---- criterion 2

#[test]
fn a_date_and_a_time_are_days_and_seconds() {
    let mut p = blank(8);
    set(&mut p, SYSTEM, "date", 19_723.0);
    set(&mut p, SYSTEM, "time", 3_600.5);
    let v = system(&p).utc;
    assert_eq!(v.days, Some(19_723));
    assert!(near(v.seconds.unwrap(), 3_600.5));
    // 2024-01-01T00:00:00Z is 1 704 067 200 seconds after the epoch.
    assert!(near(v.unix_seconds().unwrap(), 1_704_067_200.0 + 3_600.5));
}

#[test]
fn the_unix_time_needs_both_the_date_and_the_time() {
    let both = UtcStamp {
        days: Some(1),
        seconds: Some(2.5),
    };
    assert!(near(both.unix_seconds().unwrap(), 86_402.5));
    let no_date = UtcStamp {
        days: None,
        seconds: Some(2.5),
    };
    let no_time = UtcStamp {
        days: Some(1),
        seconds: None,
    };
    assert_eq!(no_date.unix_seconds(), None);
    assert_eq!(no_time.unix_seconds(), None);
}

#[test]
fn an_unknown_date_or_time_is_absent_on_its_own() {
    let mut p = blank(8);
    set(&mut p, SYSTEM, "date", 20_000.0);
    set(&mut p, SYSTEM, "time", 100.0);
    let mut no_date = p.clone();
    assert!(special(&mut no_date, SYSTEM, "date", "unknown"));
    let v = system(&no_date).utc;
    assert_eq!((v.days, v.unix_seconds()), (None, None));
    assert!(near(v.seconds.unwrap(), 100.0));
    let mut no_time = p.clone();
    assert!(special(&mut no_time, SYSTEM, "time", "unknown"));
    let v = system(&no_time).utc;
    assert_eq!((v.seconds, v.unix_seconds()), (None, None));
    assert_eq!(v.days, Some(20_000));
}

#[test]
fn the_time_of_day_stops_before_86401_seconds() {
    for (seconds, kept) in [
        (0.0, true),
        (86_399.999_9, true),
        (86_400.0, true),
        (86_400.999_9, true),
        (86_401.0, false),
        (86_500.0, false),
    ] {
        let mut p = blank(8);
        set(&mut p, SYSTEM, "time", seconds);
        assert_eq!(system(&p).utc.seconds.is_some(), kept, "{seconds}");
        let mut p = blank(8);
        set(&mut p, TIME_DATE, "time", seconds);
        assert_eq!(time_date(&p).utc.seconds.is_some(), kept, "{seconds}");
    }
}

#[test]
fn the_date_and_the_time_are_the_same_in_every_pgn_that_has_them() {
    for pgn in [SYSTEM, TIME_DATE] {
        let mut p = blank(8);
        set(&mut p, pgn, "date", 12_345.0);
        set(&mut p, pgn, "time", 45_296.25);
        let utc = match typed(pgn, &p) {
            Some(Typed::SystemTime(v)) => v.utc,
            Some(Typed::TimeDate(v)) => v.utc,
            other => panic!("{other:?}"),
        };
        assert_eq!(utc.days, Some(12_345), "{pgn}");
        assert!(near(utc.seconds.unwrap(), 45_296.25), "{pgn}");
    }
    let mut p = blank(GNSS_FIXED);
    set(&mut p, GNSS, "date", 12_345.0);
    set(&mut p, GNSS, "time", 45_296.25);
    let utc = gnss(&p).utc;
    assert_eq!(utc.days, Some(12_345));
    assert!(near(utc.seconds.unwrap(), 45_296.25));
}

// ---- criterion 3

#[test]
fn the_system_time_names_its_source() {
    let sources = [
        TimeSource::Gps,
        TimeSource::Glonass,
        TimeSource::RadioStation,
        TimeSource::LocalCesiumClock,
        TimeSource::LocalRubidiumClock,
        TimeSource::LocalCrystalClock,
    ];
    for (raw, expected) in sources.into_iter().enumerate() {
        let mut p = blank(8);
        code(&mut p, SYSTEM, "source", raw as u64);
        assert_eq!(system(&p).source, Some(expected), "{raw}");
        assert_eq!(TimeSource::from_code(raw as u64), Some(expected));
    }
    for raw in 6..16 {
        let mut p = blank(8);
        code(&mut p, SYSTEM, "source", raw);
        assert_eq!(system(&p).source, None, "{raw}");
        assert_eq!(TimeSource::from_code(raw), None);
    }
}

#[test]
fn the_sequence_id_is_the_byte_as_sent() {
    for (raw, expected) in [
        (0u64, Some(0u8)),
        (7, Some(7)),
        (252, Some(252)),
        // 253, 254 and 255 are the database's reserved, out-of-range and unknown values of a byte.
        (253, None),
        (254, None),
        (255, None),
    ] {
        let mut p = blank(8);
        code(&mut p, SYSTEM, "sid", raw);
        assert_eq!(system(&p).sid, expected, "{raw}");
        let mut p = blank(GNSS_FIXED);
        code(&mut p, GNSS, "sid", raw);
        assert_eq!(gnss(&p).sid, expected, "{raw}");
        let mut p = blank(8);
        code(&mut p, DOPS, "sid", raw);
        assert_eq!(dops(&p).sid, expected, "{raw}");
    }
}

// ---- criterion 4

#[test]
fn the_local_offset_is_in_signed_seconds() {
    for hours in [-12.0, -5.5, 0.0, 1.0, 14.0] {
        let mut p = blank(8);
        set(&mut p, TIME_DATE, "localOffset", hours * 3_600.0);
        assert!(
            near(time_date(&p).local_offset.unwrap(), hours * 3_600.0),
            "{hours}"
        );
    }
}

#[test]
fn a_local_offset_of_more_than_24_hours_is_absent() {
    for (seconds, kept) in [
        (86_400.0, true),
        (-86_400.0, true),
        (86_460.0, false),
        (-86_460.0, false),
        (1_965_840.0, false),
    ] {
        let mut p = blank(8);
        set(&mut p, TIME_DATE, "localOffset", seconds);
        assert_eq!(time_date(&p).local_offset.is_some(), kept, "{seconds}");
    }
}

// ---- criterion 5

fn full_gnss() -> Vec<u8> {
    let mut p = blank(GNSS_FIXED);
    code(&mut p, GNSS, "sid", 9);
    set(&mut p, GNSS, "date", 20_000.0);
    set(&mut p, GNSS, "time", 43_200.0);
    set(&mut p, GNSS, "latitude", 37.6);
    set(&mut p, GNSS, "longitude", -122.5);
    set(&mut p, GNSS, "altitude", 12.5);
    code(&mut p, GNSS, "gnssType", 2);
    code(&mut p, GNSS, "method", 2);
    code(&mut p, GNSS, "integrity", 1);
    code(&mut p, GNSS, "numberOfSvs", 11);
    set(&mut p, GNSS, "hdop", 0.9);
    set(&mut p, GNSS, "pdop", 1.7);
    set(&mut p, GNSS, "geoidalSeparation", -31.25);
    code(&mut p, GNSS, "referenceStations", 0);
    p
}

#[test]
fn a_gnss_position_with_everything() {
    let v = gnss(&full_gnss());
    assert_eq!(v.sid, Some(9));
    assert_eq!(v.utc.days, Some(20_000));
    let position = v.position.unwrap();
    assert!((position.latitude_degrees() - 37.6).abs() < 1e-9);
    assert!((position.longitude_degrees() + 122.5).abs() < 1e-9);
    assert!(near(v.altitude.unwrap(), 12.5));
    assert_eq!(v.gnss_type, Some(GnssType::GpsGlonass));
    assert_eq!(v.method, Some(GnssMethod::DgnssFix));
    assert_eq!(v.integrity, Some(GnssIntegrity::Safe));
    assert_eq!(v.satellites, Some(11));
    assert!(near(v.hdop.unwrap(), 0.9));
    assert!(near(v.pdop.unwrap(), 1.7));
    assert!(near(v.geoidal_separation.unwrap(), -31.25));
    assert!(v.reference_stations.is_empty());
}

#[test]
fn the_position_is_refused_when_a_coordinate_is_out_of_range() {
    for (lat, lon, ok) in [
        (90.0, 180.0, true),
        (-90.0, -180.0, true),
        (0.0, 0.0, true),
        (90.5, 10.0, false),
        (-90.5, 10.0, false),
        (10.0, 180.5, false),
        (10.0, -180.5, false),
    ] {
        let mut p = full_gnss();
        set(&mut p, GNSS, "latitude", lat);
        set(&mut p, GNSS, "longitude", lon);
        assert_eq!(gnss(&p).position.is_some(), ok, "{lat} {lon}");
    }
}

#[test]
fn the_largest_raw_coordinate_is_not_a_position() {
    for id in ["latitude", "longitude"] {
        let mut p = full_gnss();
        code(&mut p, GNSS, id, i64::MAX as u64);
        assert_eq!(gnss(&p).position, None, "{id}");
        // The other coordinate and everything else is kept.
        assert!(gnss(&p).altitude.is_some());
    }
}

#[test]
fn a_position_needs_both_coordinates_in_the_payload() {
    // The latitude ends at byte 15 and the longitude at byte 23.
    let p = full_gnss();
    assert!(gnss(&p[..23]).position.is_some());
    assert_eq!(gnss(&p[..22]).position, None);
    assert_eq!(gnss(&p[..15]).position, None);
}

#[test]
fn the_altitude_is_bounded_to_100_km() {
    for (metres, kept) in [
        (0.0, true),
        (100_000.0, true),
        (-100_000.0, true),
        (100_000.001, false),
        (-100_000.001, false),
    ] {
        let mut p = full_gnss();
        set(&mut p, GNSS, "altitude", metres);
        assert_eq!(gnss(&p).altitude.is_some(), kept, "{metres}");
    }
    let mut p = full_gnss();
    code(&mut p, GNSS, "altitude", i64::MAX as u64);
    assert_eq!(gnss(&p).altitude, None);
}

#[test]
fn the_geoidal_separation_has_no_bound_of_its_own() {
    for metres in [-100.0, 0.0, 62.5] {
        let mut p = full_gnss();
        set(&mut p, GNSS, "geoidalSeparation", metres);
        assert!(near(gnss(&p).geoidal_separation.unwrap(), metres));
    }
}

#[test]
fn the_gnss_lookups_have_names() {
    let types = [
        GnssType::Gps,
        GnssType::Glonass,
        GnssType::GpsGlonass,
        GnssType::GpsSbas,
        GnssType::GpsSbasGlonass,
        GnssType::Chayka,
        GnssType::Integrated,
        GnssType::Surveyed,
        GnssType::Galileo,
    ];
    for (raw, expected) in types.into_iter().enumerate() {
        let mut p = full_gnss();
        code(&mut p, GNSS, "gnssType", raw as u64);
        assert_eq!(gnss(&p).gnss_type, Some(expected), "{raw}");
        assert_eq!(GnssType::from_code(raw as u64), Some(expected));
    }
    let methods = [
        GnssMethod::NoGnss,
        GnssMethod::GnssFix,
        GnssMethod::DgnssFix,
        GnssMethod::PreciseGnss,
        GnssMethod::RtkFixed,
        GnssMethod::RtkFloat,
        GnssMethod::Estimated,
        GnssMethod::Manual,
        GnssMethod::Simulate,
    ];
    for (raw, expected) in methods.into_iter().enumerate() {
        let mut p = full_gnss();
        code(&mut p, GNSS, "method", raw as u64);
        assert_eq!(gnss(&p).method, Some(expected), "{raw}");
        assert_eq!(GnssMethod::from_code(raw as u64), Some(expected));
    }
    let integrities = [
        GnssIntegrity::NoChecking,
        GnssIntegrity::Safe,
        GnssIntegrity::Caution,
        GnssIntegrity::Unsafe,
    ];
    for (raw, expected) in integrities.into_iter().enumerate() {
        let mut p = full_gnss();
        code(&mut p, GNSS, "integrity", raw as u64);
        assert_eq!(gnss(&p).integrity, Some(expected), "{raw}");
        assert_eq!(GnssIntegrity::from_code(raw as u64), Some(expected));
    }
    for raw in 9..16 {
        let mut p = full_gnss();
        code(&mut p, GNSS, "gnssType", raw);
        code(&mut p, GNSS, "method", raw);
        let v = gnss(&p);
        // A method that is sent and not listed is told apart from none (SPEC-0138 R2); 15 is none.
        let method = (raw != 15).then_some(GnssMethod::Unrecognised);
        assert_eq!((v.gnss_type, v.method), (None, method), "{raw}");
        assert_eq!(GnssType::from_code(raw), None);
        assert_eq!(GnssMethod::from_code(raw), None);
    }
    assert_eq!(GnssIntegrity::from_code(4), None);
}

#[test]
fn a_dilution_is_not_negative() {
    for (value, kept) in [
        (0.0, true),
        (0.01, true),
        (25.5, true),
        (-0.01, false),
        (-3.0, false),
    ] {
        let mut p = full_gnss();
        set(&mut p, GNSS, "hdop", value);
        set(&mut p, GNSS, "pdop", value);
        let v = gnss(&p);
        assert_eq!(v.hdop.is_some(), kept, "{value}");
        assert_eq!(v.pdop.is_some(), kept, "{value}");
        let mut p = blank(8);
        set(&mut p, DOPS, "hdop", value);
        set(&mut p, DOPS, "vdop", value);
        set(&mut p, DOPS, "tdop", value);
        let v = dops(&p);
        assert_eq!(v.hdop.is_some(), kept, "{value}");
        assert_eq!(v.vdop.is_some(), kept, "{value}");
        assert_eq!(v.tdop.is_some(), kept, "{value}");
    }
}

// ---- criterion 6

#[test]
fn the_reference_stations_come_in_order() {
    let mut p = unknown_gnss(3, 3);
    station(&mut p, 0, 0, 100, 1.5);
    station(&mut p, 1, 8, 2_000, 0.25);
    station(&mut p, 2, 3, 4_092, 655.0);
    let stations = gnss(&p).reference_stations;
    assert_eq!(stations.len(), 3);
    assert_eq!(stations[0].station_type, Some(GnssType::Gps));
    assert_eq!(stations[0].id, Some(100));
    assert!(near(stations[0].age_of_correction.unwrap(), 1.5));
    assert_eq!(stations[1].station_type, Some(GnssType::Galileo));
    assert_eq!(stations[1].id, Some(2_000));
    assert!(near(stations[1].age_of_correction.unwrap(), 0.25));
    assert_eq!(stations[2].station_type, Some(GnssType::GpsSbas));
    assert_eq!(stations[2].id, Some(4_092));
    assert!(near(stations[2].age_of_correction.unwrap(), 655.0));
}

#[test]
fn no_stations_is_an_empty_list() {
    assert!(gnss(&unknown_gnss(0, 0)).reference_stations.is_empty());
    // Room for a station that the count does not announce.
    assert!(gnss(&unknown_gnss(1, 0)).reference_stations.is_empty());
}

#[test]
fn the_list_is_no_longer_than_the_count_or_the_payload() {
    let mut p = unknown_gnss(3, 1);
    for n in 0..3 {
        station(&mut p, n, 0, 7, 1.0);
    }
    assert_eq!(gnss(&p).reference_stations.len(), 1);
    let mut p = unknown_gnss(2, 5);
    for n in 0..2 {
        station(&mut p, n, 0, 7, 1.0);
    }
    assert_eq!(gnss(&p).reference_stations.len(), 2);
}

#[test]
fn an_unknown_count_gives_the_stations_the_payload_holds() {
    let mut p = unknown_gnss(2, 255);
    for n in 0..2 {
        station(&mut p, n, 0, 7, 1.0);
    }
    assert_eq!(gnss(&p).reference_stations.len(), 2);
}

#[test]
fn a_station_with_nothing_known_stays_in_the_list() {
    let mut p = unknown_gnss(2, 2);
    station(&mut p, 0, 0, 5, 2.0);
    station(&mut p, 1, 15, 4_095, 655.35);
    let stations = gnss(&p).reference_stations;
    assert_eq!(stations.len(), 2);
    assert_eq!(stations[0].id, Some(5));
    assert_eq!(
        stations[1],
        ReferenceStation {
            station_type: None,
            id: None,
            age_of_correction: None
        }
    );
}

#[test]
fn a_station_type_that_is_not_in_the_table_is_absent() {
    for raw in 9..15 {
        let mut p = unknown_gnss(1, 1);
        station(&mut p, 0, raw, 5, 2.0);
        let s = &gnss(&p).reference_stations[0];
        assert_eq!(s.station_type, None, "{raw}");
        assert_eq!(s.id, Some(5));
    }
}

#[test]
fn a_huge_count_is_bounded_by_the_payload_and_by_255() {
    let p = unknown_gnss(300, 252);
    assert_eq!(gnss(&p).reference_stations.len(), 252);
    let p = unknown_gnss(300, 255);
    assert_eq!(gnss(&p).reference_stations.len(), 255);
}

// ---- criterion 7

#[test]
fn the_dops_message() {
    let mut p = blank(8);
    code(&mut p, DOPS, "sid", 4);
    code(&mut p, DOPS, "desiredMode", 3);
    code(&mut p, DOPS, "actualMode", 2);
    set(&mut p, DOPS, "hdop", 0.85);
    set(&mut p, DOPS, "vdop", 1.25);
    set(&mut p, DOPS, "tdop", 0.5);
    let v = dops(&p);
    assert_eq!(v.sid, Some(4));
    assert_eq!(v.desired_mode, Some(GnssMode::Auto));
    assert_eq!(v.actual_mode, Some(GnssMode::ThreeD));
    assert!(near(v.hdop.unwrap(), 0.85));
    assert!(near(v.vdop.unwrap(), 1.25));
    assert!(near(v.tdop.unwrap(), 0.5));
}

#[test]
fn every_gnss_mode_has_a_name_and_the_others_have_none() {
    let modes = [
        GnssMode::OneD,
        GnssMode::TwoD,
        GnssMode::ThreeD,
        GnssMode::Auto,
    ];
    for (raw, expected) in modes.into_iter().enumerate() {
        let mut p = blank(8);
        code(&mut p, DOPS, "desiredMode", raw as u64);
        code(&mut p, DOPS, "actualMode", raw as u64);
        let v = dops(&p);
        assert_eq!(v.desired_mode, Some(expected), "{raw}");
        assert_eq!(v.actual_mode, Some(expected), "{raw}");
        assert_eq!(GnssMode::from_code(raw as u64), Some(expected));
    }
    for raw in 4..8 {
        let mut p = blank(8);
        code(&mut p, DOPS, "desiredMode", raw);
        code(&mut p, DOPS, "actualMode", raw);
        let v = dops(&p);
        assert_eq!((v.desired_mode, v.actual_mode), (None, None), "{raw}");
        assert_eq!(GnssMode::from_code(raw), None);
    }
}

// ---- criterion 8

#[test]
fn a_special_value_is_absent_in_every_field() {
    // (PGN, field, payload length): every quantity and lookup of the four messages that can be unknown,
    // out of range or reserved. The three 64-bit fields have no special value in the database.
    let fields: [(u32, &str, usize); 22] = [
        (SYSTEM, "sid", 8),
        (SYSTEM, "source", 8),
        (SYSTEM, "date", 8),
        (SYSTEM, "time", 8),
        (TIME_DATE, "date", 8),
        (TIME_DATE, "time", 8),
        (TIME_DATE, "localOffset", 8),
        (GNSS, "sid", GNSS_FIXED),
        (GNSS, "date", GNSS_FIXED),
        (GNSS, "time", GNSS_FIXED),
        (GNSS, "gnssType", GNSS_FIXED),
        (GNSS, "method", GNSS_FIXED),
        (GNSS, "numberOfSvs", GNSS_FIXED),
        (GNSS, "hdop", GNSS_FIXED),
        (GNSS, "pdop", GNSS_FIXED),
        (GNSS, "geoidalSeparation", GNSS_FIXED),
        (DOPS, "sid", 8),
        (DOPS, "desiredMode", 8),
        (DOPS, "actualMode", 8),
        (DOPS, "hdop", 8),
        (DOPS, "vdop", 8),
        (DOPS, "tdop", 8),
    ];
    let mut tried = 0;
    for (pgn, id, len) in fields {
        for what in ["unknown", "out of range", "reserved"] {
            let mut p = blank(len);
            if pgn == GNSS {
                p = full_gnss();
            }
            if !special(&mut p, pgn, id, what) {
                continue;
            }
            tried += 1;
            let absent = match typed(pgn, &p) {
                Some(Typed::SystemTime(v)) => match id {
                    "sid" => v.sid.is_none(),
                    "source" => v.source.is_none(),
                    "date" => v.utc.days.is_none(),
                    _ => v.utc.seconds.is_none(),
                },
                Some(Typed::TimeDate(v)) => match id {
                    "date" => v.utc.days.is_none(),
                    "time" => v.utc.seconds.is_none(),
                    _ => v.local_offset.is_none(),
                },
                Some(Typed::GnssPosition(v)) => match id {
                    "sid" => v.sid.is_none(),
                    "date" => v.utc.days.is_none(),
                    "time" => v.utc.seconds.is_none(),
                    "gnssType" => v.gnss_type.is_none(),
                    // "Out of range" says something was sent: it is not live (SPEC-0138 R2).
                    "method" if what != "unknown" => v.method == Some(GnssMethod::Unrecognised),
                    "method" => v.method.is_none(),
                    "numberOfSvs" => v.satellites.is_none(),
                    "hdop" => v.hdop.is_none(),
                    "pdop" => v.pdop.is_none(),
                    _ => v.geoidal_separation.is_none(),
                },
                Some(Typed::GnssDops(v)) => match id {
                    "sid" => v.sid.is_none(),
                    "desiredMode" => v.desired_mode.is_none(),
                    "actualMode" => v.actual_mode.is_none(),
                    "hdop" => v.hdop.is_none(),
                    "vdop" => v.vdop.is_none(),
                    _ => v.tdop.is_none(),
                },
                other => panic!("{other:?}"),
            };
            assert!(absent, "{pgn} {id} {what}");
        }
    }
    assert!(tried >= 28, "only {tried} special values were tried");
}

#[test]
fn a_short_payload_has_only_what_it_holds() {
    // 129033: the date is bytes 0 and 1, the time bytes 2 to 5, the offset bytes 6 and 7.
    let mut p = blank(8);
    set(&mut p, TIME_DATE, "date", 20_000.0);
    set(&mut p, TIME_DATE, "time", 100.0);
    set(&mut p, TIME_DATE, "localOffset", -18_000.0);
    assert_eq!(time_date(&p[..0]).utc.days, None);
    assert_eq!(time_date(&p[..1]).utc.days, None);
    assert_eq!(time_date(&p[..2]).utc.days, Some(20_000));
    assert_eq!(time_date(&p[..2]).utc.seconds, None);
    assert_eq!(time_date(&p[..5]).utc.seconds, None);
    assert!(time_date(&p[..6]).utc.seconds.is_some());
    assert_eq!(time_date(&p[..7]).local_offset, None);
    assert!(time_date(&p[..8]).local_offset.is_some());
    // 129539: the three dilutions follow two bytes.
    let mut p = blank(8);
    set(&mut p, DOPS, "hdop", 1.0);
    set(&mut p, DOPS, "vdop", 2.0);
    set(&mut p, DOPS, "tdop", 3.0);
    let v = dops(&p[..5]);
    assert_eq!((v.hdop.is_some(), v.vdop, v.tdop), (true, None, None));
    assert_eq!(dops(&[]).sid, None);
}

#[test]
fn nothing_panics_on_any_length_of_any_number() {
    for pgn in [SYSTEM, TIME_DATE, GNSS, DOPS] {
        for len in 0..80 {
            for fill in [0x00u8, 0x55, 0xFF] {
                let _ = typed(pgn, &vec![fill; len]);
            }
        }
    }
}
