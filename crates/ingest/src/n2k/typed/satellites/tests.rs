//! Tests for SPEC-0039. Payloads are built from the vendored layouts (`pgn::definitions`), never from a
//! second copy of them.

use super::*;
use crate::n2k::typed::tests::hand_written;
use crate::n2k::typed::tests::{blank, code, info, near, set, write};
use crate::n2k::typed::{Typed, typed};
use core::f64::consts::{PI, TAU};

const SATS: u32 = 129540;
const DATUM: u32 = 129044;

/// The fixed part of 129540 in bytes; each satellite adds [`SAT`].
const SATS_FIXED: usize = 3;
/// One repetition of the satellites, in bytes.
const SAT: usize = 12;

fn sats(p: &[u8]) -> SatellitesInView {
    match typed(SATS, p) {
        Some(Typed::SatellitesInView(v)) => v,
        other => panic!("expected 129540, got {other:?}"),
    }
}

fn datum(p: &[u8]) -> Datum {
    match typed(DATUM, p) {
        Some(Typed::Datum(v)) => v,
        other => panic!("expected 129044, got {other:?}"),
    }
}

/// Writes a raw value into field `id` of repetition `n` of a 129540 payload.
fn put(p: &mut [u8], n: usize, id: &str, raw: u64) {
    let f = info(SATS, id);
    write(
        p,
        usize::from(f.bit_offset) + 8 * SAT * n,
        usize::from(f.bit_length),
        raw,
    );
}

/// Writes a physical value (in the database's unit) into field `id` of repetition `n`.
fn put_value(p: &mut [u8], n: usize, id: &str, value: f64) {
    let f = info(SATS, id);
    let raw = (value / f.resolution).round() as i64 as u64;
    let mask = if f.bit_length == 64 {
        u64::MAX
    } else {
        (1u64 << f.bit_length) - 1
    };
    put(p, n, id, raw & mask);
}

/// Writes the special value of a field of repetition `n`; false when the database gives none.
fn put_special(p: &mut [u8], n: usize, id: &str, what: &str) -> bool {
    let f = info(SATS, id);
    let raw = match what {
        "unknown" => f.unknown,
        "out of range" => f.out_of_range,
        _ => f.reserved,
    };
    match raw {
        Some(raw) => {
            put(p, n, id, raw as u64);
            true
        }
        None => false,
    }
}

/// A payload with room for `stations` satellites, announcing `count`, every satellite filled in.
fn filled_sats(room: usize, count: u64) -> Vec<u8> {
    let mut p = blank(SATS_FIXED + SAT * room);
    code(&mut p, SATS, "sid", 2);
    code(&mut p, SATS, "rangeResidualMode", 1);
    code(&mut p, SATS, "satsInView", count);
    for n in 0..room {
        put(&mut p, n, "prn", 10 + n as u64);
        put_value(&mut p, n, "elevation", 0.5);
        put_value(&mut p, n, "azimuth", 1.5);
        put_value(&mut p, n, "snr", 42.25);
        put_value(&mut p, n, "rangeResiduals", -1.5);
        put(&mut p, n, "status", 2);
        put(&mut p, n, "gnssSystem", 2);
    }
    p
}

/// A 129540 payload whose satellites are all unknown.
fn unknown_sats(room: usize, count: u64) -> Vec<u8> {
    let mut p = vec![0xFF; SATS_FIXED + SAT * room];
    code(&mut p, SATS, "satsInView", count);
    p
}

fn radians(a: Option<Angle>) -> Option<f64> {
    a.map(|a| a.radians())
}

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

fn filled_datum() -> Vec<u8> {
    let mut p = blank(20);
    p[0..4].copy_from_slice(b"W84A");
    set(&mut p, DATUM, "deltaLatitude", 0.5);
    set(&mut p, DATUM, "deltaLongitude", -1.25);
    set(&mut p, DATUM, "deltaAltitude", -12.34);
    p[16..20].copy_from_slice(b"W84\0");
    p
}

// ---- criterion 1

#[test]
fn each_pgn_gives_its_own_variant() {
    assert!(matches!(
        typed(SATS, &[0; SATS_FIXED]),
        Some(Typed::SatellitesInView(_))
    ));
    assert!(matches!(typed(DATUM, &[0; 20]), Some(Typed::Datum(_))));
    // The neighbours are not in the table.
    for pgn in [129043, 129045, 129541, 129542] {
        assert_eq!(hand_written(pgn, &[0; 20]), None, "{pgn}");
    }
}

// ---- criteria 2 and 3

#[test]
fn the_satellites_in_view_message() {
    let v = sats(&filled_sats(2, 2));
    assert_eq!(v.sid, Some(2));
    assert_eq!(
        v.range_residual_mode,
        Some(RangeResidualMode::CalculatedAfterPosition)
    );
    assert_eq!(v.announced, Some(2));
    assert_eq!(v.satellites.len(), 2);
    let second = &v.satellites[1];
    assert_eq!(second.prn, Some(11));
    assert!(near(radians(second.elevation).unwrap(), 0.5));
    assert!(near(radians(second.azimuth).unwrap(), 1.5));
    assert!(near(second.snr.unwrap(), 42.25));
    assert!(near(second.range_residual.unwrap(), -1.5));
    assert_eq!(second.status, Some(SatelliteStatus::Used));
    assert_eq!(second.system, Some(GnssSystem::Galileo));
    assert_eq!(v.satellites[0].prn, Some(10));
}

#[test]
fn the_list_follows_the_count_and_the_payload() {
    assert!(sats(&filled_sats(0, 0)).satellites.is_empty());
    // Room for satellites that the count does not announce.
    assert!(sats(&filled_sats(2, 0)).satellites.is_empty());
    assert_eq!(sats(&filled_sats(3, 1)).satellites.len(), 1);
    // A count larger than the payload holds.
    let v = sats(&filled_sats(2, 5));
    assert_eq!(v.announced, Some(5));
    assert_eq!(v.satellites.len(), 2);
    // An unknown count gives what the payload holds.
    let v = sats(&filled_sats(2, 255));
    assert_eq!(v.announced, None);
    assert_eq!(v.satellites.len(), 2);
}

#[test]
fn a_huge_count_is_bounded_by_the_payload_and_by_255() {
    assert_eq!(sats(&unknown_sats(300, 252)).satellites.len(), 252);
    assert_eq!(sats(&unknown_sats(300, 255)).satellites.len(), 255);
    assert_eq!(sats(&unknown_sats(10, 252)).satellites.len(), 10);
}

#[test]
fn a_satellite_with_nothing_known_stays_in_the_list() {
    let mut p = filled_sats(2, 2);
    for id in [
        "prn",
        "elevation",
        "azimuth",
        "snr",
        "rangeResiduals",
        "status",
        "gnssSystem",
    ] {
        assert!(put_special(&mut p, 1, id, "unknown"), "{id}");
    }
    let v = sats(&p);
    assert_eq!(v.satellites.len(), 2);
    assert_eq!(v.satellites[0].prn, Some(10));
    assert_eq!(
        v.satellites[1],
        Satellite {
            prn: None,
            elevation: None,
            azimuth: None,
            snr: None,
            range_residual: None,
            status: None,
            system: None
        }
    );
}

#[test]
fn every_lookup_has_names_and_the_others_have_none() {
    for (raw, expected) in [
        (0u64, Some(RangeResidualMode::UsedForPosition)),
        (1, Some(RangeResidualMode::CalculatedAfterPosition)),
        (2, None),
        (3, None),
    ] {
        let mut p = filled_sats(1, 1);
        code(&mut p, SATS, "rangeResidualMode", raw);
        assert_eq!(sats(&p).range_residual_mode, expected, "{raw}");
        assert_eq!(RangeResidualMode::from_code(raw), expected);
    }
    let statuses = [
        SatelliteStatus::NotTracked,
        SatelliteStatus::Tracked,
        SatelliteStatus::Used,
        SatelliteStatus::NotTrackedDiff,
        SatelliteStatus::TrackedDiff,
        SatelliteStatus::UsedDiff,
    ];
    for (raw, expected) in statuses.into_iter().enumerate() {
        let mut p = filled_sats(1, 1);
        put(&mut p, 0, "status", raw as u64);
        assert_eq!(sats(&p).satellites[0].status, Some(expected), "{raw}");
        assert_eq!(SatelliteStatus::from_code(raw as u64), Some(expected));
    }
    let systems = [
        GnssSystem::Gps,
        GnssSystem::Glonass,
        GnssSystem::Galileo,
        GnssSystem::BeiDou,
        GnssSystem::Qzss,
    ];
    for (raw, expected) in systems.into_iter().enumerate() {
        let mut p = filled_sats(1, 1);
        put(&mut p, 0, "gnssSystem", raw as u64);
        assert_eq!(sats(&p).satellites[0].system, Some(expected), "{raw}");
        assert_eq!(GnssSystem::from_code(raw as u64), Some(expected));
    }
    for raw in 6..15 {
        let mut p = filled_sats(1, 1);
        put(&mut p, 0, "status", raw);
        put(&mut p, 0, "gnssSystem", raw);
        let s = &sats(&p).satellites[0];
        assert_eq!((s.status, s.system), (None, None), "{raw}");
        assert_eq!(SatelliteStatus::from_code(raw), None);
        assert_eq!(GnssSystem::from_code(raw), None);
    }
    assert_eq!(GnssSystem::from_code(5), None);
}

#[test]
fn an_elevation_stays_within_a_quarter_turn() {
    for (angle, kept) in [
        (0.0, true),
        (-0.5, true),
        (PI / 2.0 - 0.0001, true),
        (-PI / 2.0 + 0.0001, true),
        (PI / 2.0 + 0.0001, false),
        (-PI / 2.0 - 0.0001, false),
        (3.0, false),
    ] {
        let mut p = filled_sats(1, 1);
        put_value(&mut p, 0, "elevation", angle);
        assert_eq!(sats(&p).satellites[0].elevation.is_some(), kept, "{angle}");
    }
}

#[test]
fn an_azimuth_stops_below_a_full_turn() {
    for (angle, kept) in [
        (0.0, true),
        (TAU - 0.0001, true),
        (TAU + 0.0001, false),
        (6.5, false),
    ] {
        let mut p = filled_sats(1, 1);
        put_value(&mut p, 0, "azimuth", angle);
        assert_eq!(sats(&p).satellites[0].azimuth.is_some(), kept, "{angle}");
    }
}

#[test]
fn the_signal_to_noise_ratio_is_in_decibels_as_sent() {
    for db in [-30.5, 0.0, 51.75, 200.0] {
        let mut p = filled_sats(1, 1);
        put_value(&mut p, 0, "snr", db);
        assert!(near(sats(&p).satellites[0].snr.unwrap(), db), "{db}");
    }
}

// ---- criterion 4

#[test]
fn the_datum_message() {
    let v = datum(&filled_datum());
    assert_eq!(v.local_datum.as_deref(), Some("W84A"));
    assert!(near(
        radians(v.delta_latitude).unwrap(),
        0.5f64.to_radians()
    ));
    assert!(near(
        radians(v.delta_longitude).unwrap(),
        (-1.25f64).to_radians()
    ));
    assert!(near(v.delta_altitude.unwrap(), -12.34));
    assert_eq!(v.reference_datum.as_deref(), Some("W84"));
}

#[test]
fn the_text_loses_its_padding_and_empty_text_is_absent() {
    for (bytes, expected) in [
        (*b"W84\0", Some("W84")),
        (*b"W84\xFF", Some("W84")),
        (*b"W84@", Some("W84")),
        (*b"AB\0\0", Some("AB")),
        (*b"\xFF\xFF\xFF\xFF", None),
        (*b"\0\0\0\0", None),
        (*b"@@@@", None),
    ] {
        let mut p = filled_datum();
        p[0..4].copy_from_slice(&bytes);
        p[16..20].copy_from_slice(&bytes);
        let v = datum(&p);
        assert_eq!(v.local_datum.as_deref(), expected, "{bytes:?}");
        assert_eq!(v.reference_datum.as_deref(), expected, "{bytes:?}");
    }
}

#[test]
fn the_deltas_stay_within_their_ranges() {
    for (degrees, kept) in [
        (0.0, true),
        (90.0, true),
        (-90.0, true),
        (90.5, false),
        (-90.5, false),
    ] {
        let mut p = filled_datum();
        set(&mut p, DATUM, "deltaLatitude", degrees);
        assert_eq!(datum(&p).delta_latitude.is_some(), kept, "{degrees}");
    }
    for (degrees, kept) in [
        (0.0, true),
        (180.0, true),
        (-180.0, true),
        (180.5, false),
        (-180.5, false),
    ] {
        let mut p = filled_datum();
        set(&mut p, DATUM, "deltaLongitude", degrees);
        assert_eq!(datum(&p).delta_longitude.is_some(), kept, "{degrees}");
    }
}

// ---- criterion 5

/// Whether the value of `id` in the decoded datum is absent.
fn datum_absent(v: &Datum, id: &str) -> bool {
    match id {
        "deltaLatitude" => v.delta_latitude.is_none(),
        "deltaLongitude" => v.delta_longitude.is_none(),
        _ => v.delta_altitude.is_none(),
    }
}

#[test]
fn a_special_value_is_absent_in_every_field_of_the_datum() {
    let mut tried = 0;
    for id in ["deltaLatitude", "deltaLongitude", "deltaAltitude"] {
        assert!(!datum_absent(&datum(&filled_datum()), id), "{id}");
        for what in ["unknown", "out of range", "reserved"] {
            let mut p = filled_datum();
            if !special(&mut p, DATUM, id, what) {
                continue;
            }
            tried += 1;
            assert!(datum_absent(&datum(&p), id), "{id} {what}");
        }
    }
    assert!(tried >= 3, "only {tried} special values were tried");
}

#[test]
fn a_special_value_is_absent_in_every_field_of_a_satellite() {
    let mut tried = 0;
    let ids = [
        "prn",
        "elevation",
        "azimuth",
        "snr",
        "rangeResiduals",
        "status",
        "gnssSystem",
    ];
    for id in ids {
        for what in ["unknown", "out of range", "reserved"] {
            let mut p = filled_sats(2, 2);
            if !put_special(&mut p, 1, id, what) {
                continue;
            }
            tried += 1;
            let v = sats(&p);
            // The second satellite lost the value; the first kept every one.
            let lost = &v.satellites[1];
            let kept = &v.satellites[0];
            let (gone, still) = match id {
                "prn" => (lost.prn.is_none(), kept.prn.is_some()),
                "elevation" => (lost.elevation.is_none(), kept.elevation.is_some()),
                "azimuth" => (lost.azimuth.is_none(), kept.azimuth.is_some()),
                "snr" => (lost.snr.is_none(), kept.snr.is_some()),
                "rangeResiduals" => (lost.range_residual.is_none(), kept.range_residual.is_some()),
                "status" => (lost.status.is_none(), kept.status.is_some()),
                _ => (lost.system.is_none(), kept.system.is_some()),
            };
            assert!(gone && still, "{id} {what}");
        }
    }
    assert!(tried >= 14, "only {tried} special values were tried");
}

#[test]
fn the_fixed_fields_of_the_satellites_message_have_special_values_too() {
    for id in ["sid", "rangeResidualMode", "satsInView"] {
        let mut p = filled_sats(1, 1);
        assert!(special(&mut p, SATS, id, "unknown"), "{id}");
        let v = sats(&p);
        let gone = match id {
            "sid" => v.sid.is_none(),
            "rangeResidualMode" => v.range_residual_mode.is_none(),
            _ => v.announced.is_none(),
        };
        assert!(gone, "{id}");
    }
    let mut p = filled_sats(1, 1);
    assert!(special(&mut p, SATS, "sid", "out of range"));
    assert_eq!(sats(&p).sid, None);
}

#[test]
fn a_short_payload_has_only_what_it_holds() {
    let p = filled_sats(2, 2);
    // A satellite that ends in the payload is read; a cut one is not listed.
    assert_eq!(sats(&p[..SATS_FIXED + SAT - 1]).satellites.len(), 0);
    assert_eq!(sats(&p[..SATS_FIXED + SAT]).satellites.len(), 1);
    assert_eq!(sats(&p[..SATS_FIXED + 2 * SAT - 1]).satellites.len(), 1);
    assert_eq!(sats(&[]).sid, None);
    // 129044: the first text is bytes 0 to 3, the latitude 4 to 7.
    let p = filled_datum();
    assert_eq!(datum(&p[..3]).local_datum, None);
    assert!(datum(&p[..4]).local_datum.is_some());
    assert_eq!(datum(&p[..7]).delta_latitude, None);
    assert!(datum(&p[..8]).delta_latitude.is_some());
    assert_eq!(datum(&p[..19]).reference_datum, None);
    assert!(datum(&p[..20]).reference_datum.is_some());
}

#[test]
fn nothing_panics_on_any_length_of_any_number() {
    for pgn in [SATS, DATUM] {
        for len in 0..120 {
            for fill in [0x00u8, 0x55, 0xFF] {
                let _ = typed(pgn, &vec![fill; len]);
            }
        }
    }
}

#[test]
fn a_rounding_error_at_a_quarter_turn_is_pulled_back_to_the_limit() {
    // The slack is far below one step of any field that uses it.
    let up = quarter_turn(Some(PI / 2.0 + 1e-13)).unwrap().radians();
    let down = quarter_turn(Some(-PI / 2.0 - 1e-13)).unwrap().radians();
    assert_eq!(up, PI / 2.0);
    assert_eq!(down, -PI / 2.0);
    assert_eq!(quarter_turn(Some(PI / 2.0 + 1e-9)), None);
    assert_eq!(quarter_turn(Some(-PI / 2.0 - 1e-9)), None);
    assert_eq!(quarter_turn(None), None);
}
