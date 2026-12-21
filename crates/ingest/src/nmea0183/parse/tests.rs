//! Tests for SPEC-0005 (NMEA 0183 sentences to typed measurements).
//!
//! Written before the implementation: they fail against the stub in `parse.rs` by design. Every
//! rejection test names the exact error, and every "never panics" test first checks that a known
//! good sentence decodes, so a stub that returns an error for everything cannot pass them.

use std::f64::consts::TAU;

use proptest::prelude::*;

use super::*;
use crate::nmea0183::checksum;

// --- Sentences and helpers --------------------------------------------------------------------

/// Bodies (the text between `$` and `*`) of the examples used throughout.
const RMC: &str = "GPRMC,123519,A,4807.038,N,01131.000,E,022.4,084.4,230394,003.1,W";
const GGA: &str = "GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,";
const VTG: &str = "GPVTG,054.7,T,034.4,M,005.5,N,010.2,K,A";
const HDT: &str = "HEHDT,274.07,T";
const DPT: &str = "SDDPT,10.5,0.5";
const DBT: &str = "SDDBT,34.4,f,10.5,M,5.7,F";

const RMC_FIELDS: [&str; 11] = [
    "123519",
    "A",
    "4807.038",
    "N",
    "01131.000",
    "E",
    "022.4",
    "084.4",
    "230394",
    "003.1",
    "W",
];
const GGA_FIELDS: [&str; 14] = [
    "123519",
    "4807.038",
    "N",
    "01131.000",
    "E",
    "1",
    "08",
    "0.9",
    "545.4",
    "M",
    "46.9",
    "M",
    "",
    "",
];
const VTG_FIELDS: [&str; 9] = ["054.7", "T", "034.4", "M", "005.5", "N", "010.2", "K", "A"];
const HDT_FIELDS: [&str; 2] = ["274.07", "T"];
const DPT_FIELDS: [&str; 2] = ["10.5", "0.5"];
const DBT_FIELDS: [&str; 6] = ["34.4", "f", "10.5", "M", "5.7", "F"];

/// A body from an address, a base field list and replacements by index.
fn body(address: &str, base: &[&str], edits: &[(usize, &str)]) -> String {
    let mut fields: Vec<&str> = base.to_vec();
    for &(index, value) in edits {
        fields[index] = value;
    }
    format!("{address},{}", fields.join(","))
}

/// The framed sentence for a body: `$`, the body, `*` and the correct checksum.
fn frame(body: &str) -> String {
    format!("${body}*{:02X}", checksum(body))
}

fn parse_body(body: &str) -> Result<Sentence, ParseError> {
    parse(&frame(body))
}

fn rmc(body: &str) -> Rmc {
    match parse_body(body) {
        Ok(Sentence::Rmc(r)) => r,
        other => panic!("expected an RMC from {body}, got {other:?}"),
    }
}

fn rmc_data(r: &Rmc) -> &RmcData {
    match &r.status {
        Validity::Valid(data) => data,
        Validity::Void => panic!("expected a valid RMC, got void"),
    }
}

fn gga(body: &str) -> Gga {
    match parse_body(body) {
        Ok(Sentence::Gga(g)) => g,
        other => panic!("expected a GGA from {body}, got {other:?}"),
    }
}

fn vtg(body: &str) -> Vtg {
    match parse_body(body) {
        Ok(Sentence::Vtg(v)) => v,
        other => panic!("expected a VTG from {body}, got {other:?}"),
    }
}

fn vtg_data(v: &Vtg) -> &VtgData {
    match &v.status {
        Validity::Valid(data) => data,
        Validity::Void => panic!("expected a valid VTG, got void"),
    }
}

fn hdt(body: &str) -> Hdt {
    match parse_body(body) {
        Ok(Sentence::Hdt(h)) => h,
        other => panic!("expected an HDT from {body}, got {other:?}"),
    }
}

fn dpt(body: &str) -> Dpt {
    match parse_body(body) {
        Ok(Sentence::Dpt(d)) => d,
        other => panic!("expected a DPT from {body}, got {other:?}"),
    }
}

fn dbt(body: &str) -> Dbt {
    match parse_body(body) {
        Ok(Sentence::Dbt(d)) => d,
        other => panic!("expected a DBT from {body}, got {other:?}"),
    }
}

const KN: f64 = 1852.0 / 3600.0;
const FOOT: f64 = 0.3048;
const FATHOM: f64 = 1.8288;

fn assert_close(actual: f64, expected: f64, tolerance: f64, what: &str) {
    assert!(
        (actual - expected).abs() <= tolerance,
        "{what}: got {actual}, expected {expected} (tolerance {tolerance})"
    );
}

fn assert_angle_deg(actual: Option<Angle>, expected_degrees: f64, what: &str) {
    let angle = actual.unwrap_or_else(|| panic!("{what} is absent"));
    assert_close(angle.radians(), expected_degrees.to_radians(), 1e-12, what);
}

fn assert_position(actual: Option<Position>, latitude: f64, longitude: f64) {
    let p = actual.expect("position is absent");
    assert_close(p.latitude_degrees(), latitude, 1e-9, "latitude");
    assert_close(p.longitude_degrees(), longitude, 1e-9, "longitude");
}

// --- Criterion 1 ------------------------------------------------------------------------------

#[test]
fn rmc_example() {
    let r = rmc(RMC);
    assert_eq!(r.talker.as_str(), "GP");
    assert_eq!(
        r.time,
        Some(UtcTime {
            hour: 12,
            minute: 35,
            second: 19.0
        })
    );
    assert_eq!(
        r.date,
        Some(Date {
            year: 1994,
            month: 3,
            day: 23
        })
    );
    let data = rmc_data(&r);
    assert_position(data.position, 48.1173, 11.516_666_666_666_7);
    assert_close(
        data.speed_over_ground.expect("speed"),
        22.4 * 1852.0 / 3600.0,
        1e-9,
        "speed",
    );
    assert_close(
        data.speed_over_ground.expect("speed"),
        11.5236,
        5e-5,
        "speed against the spec's rounded value",
    );
    assert_angle_deg(data.course_over_ground, 84.4, "course");
    assert_angle_deg(data.magnetic_variation, -3.1, "variation, west is negative");
}

#[test]
fn rmc_variation_east_is_positive() {
    let b = body("GPRMC", &RMC_FIELDS, &[(9, "003.1"), (10, "E")]);
    assert_angle_deg(rmc_data(&rmc(&b)).magnetic_variation, 3.1, "variation");
}

#[test]
fn one_knot_is_exactly_1852_over_3600_metres_per_second() {
    let b = body("GPRMC", &RMC_FIELDS, &[(6, "1.0")]);
    assert_close(
        rmc_data(&rmc(&b)).speed_over_ground.expect("speed"),
        KN,
        1e-15,
        "1 kn",
    );
}

// --- Criterion 2 ------------------------------------------------------------------------------

#[test]
fn rmc_void_carries_no_values() {
    // Void with plausible values, with empty fields and with garbage in the value fields.
    let cases = [
        body("GPRMC", &RMC_FIELDS, &[(1, "V")]),
        "GPRMC,123519,V,,,,,,,230394,,".to_string(),
        body(
            "GPRMC",
            &RMC_FIELDS,
            &[(1, "V"), (2, "abc"), (3, "X"), (6, "nan"), (7, "999")],
        ),
    ];
    for b in &cases {
        let r = rmc(b);
        assert_eq!(r.status, Validity::Void, "{b}");
        // The time and date of a void sentence are kept.
        assert_eq!(
            r.time,
            Some(UtcTime {
                hour: 12,
                minute: 35,
                second: 19.0
            }),
            "{b}"
        );
        assert_eq!(
            r.date,
            Some(Date {
                year: 1994,
                month: 3,
                day: 23
            }),
            "{b}"
        );
    }
}

// --- Criterion 3 ------------------------------------------------------------------------------

fn position_of(lat: &str, ns: &str, lon: &str, ew: &str) -> Result<Option<Position>, ParseError> {
    let b = body(
        "GPRMC",
        &RMC_FIELDS,
        &[(2, lat), (3, ns), (4, lon), (5, ew)],
    );
    match parse_body(&b)? {
        Sentence::Rmc(r) => match r.status {
            Validity::Valid(data) => Ok(data.position),
            Validity::Void => panic!("unexpected void for {b}"),
        },
        other => panic!("expected an RMC from {b}, got {other:?}"),
    }
}

#[test]
fn position_signs_and_precision() {
    let cases = [
        (
            "4807.038",
            "N",
            "01131.000",
            "E",
            48.1173,
            11.516_666_666_666_7,
        ),
        ("3351.000", "S", "15112.000", "E", -33.85, 151.2),
        ("4000.000", "N", "07500.000", "W", 40.0, -75.0),
        (
            "3351.000",
            "S",
            "07030.250",
            "W",
            -33.85,
            -70.504_166_666_666_7,
        ),
        ("0000.000", "N", "00000.000", "E", 0.0, 0.0),
        ("9000.000", "N", "18000.000", "E", 90.0, 180.0),
        ("9000.000", "S", "18000.000", "W", -90.0, 180.0),
    ];
    for (lat, ns, lon, ew, expected_lat, expected_lon) in cases {
        let p = position_of(lat, ns, lon, ew).unwrap_or_else(|e| panic!("{lat} {lon}: {e:?}"));
        assert_position(p, expected_lat, expected_lon);
    }
}

#[test]
fn position_rejects_bad_minutes_range_and_hemisphere() {
    let lat = Field::Latitude;
    let lon = Field::Longitude;
    let cases: [(&str, &str, &str, &str, ParseError); 14] = [
        // Minutes of 60 or more.
        (
            "4860.000",
            "N",
            "01131.000",
            "E",
            ParseError::OutOfRange(lat),
        ),
        (
            "4807.038",
            "N",
            "01160.000",
            "E",
            ParseError::OutOfRange(lon),
        ),
        // Beyond the poles and the antimeridian.
        (
            "9000.001",
            "N",
            "01131.000",
            "E",
            ParseError::OutOfRange(lat),
        ),
        (
            "9100.000",
            "S",
            "01131.000",
            "E",
            ParseError::OutOfRange(lat),
        ),
        (
            "4807.038",
            "N",
            "18000.001",
            "E",
            ParseError::OutOfRange(lon),
        ),
        (
            "4807.038",
            "N",
            "19000.000",
            "W",
            ParseError::OutOfRange(lon),
        ),
        // Missing or unknown hemisphere letters, including one from the wrong axis.
        (
            "4807.038",
            "",
            "01131.000",
            "E",
            ParseError::InvalidHemisphere(lat),
        ),
        (
            "4807.038",
            "X",
            "01131.000",
            "E",
            ParseError::InvalidHemisphere(lat),
        ),
        (
            "4807.038",
            "E",
            "01131.000",
            "E",
            ParseError::InvalidHemisphere(lat),
        ),
        (
            "4807.038",
            "N",
            "01131.000",
            "",
            ParseError::InvalidHemisphere(lon),
        ),
        (
            "4807.038",
            "N",
            "01131.000",
            "N",
            ParseError::InvalidHemisphere(lon),
        ),
        // Not a number.
        (
            "48o7.038",
            "N",
            "01131.000",
            "E",
            ParseError::InvalidNumber(lat),
        ),
        ("4807.038", "N", "abc", "E", ParseError::InvalidNumber(lon)),
        (
            "4807.0.38",
            "N",
            "01131.000",
            "E",
            ParseError::InvalidNumber(lat),
        ),
    ];
    for (la, ns, lo, ew, expected) in cases {
        assert_eq!(
            position_of(la, ns, lo, ew),
            Err(expected),
            "{la},{ns},{lo},{ew}"
        );
    }
}

proptest! {
    /// Every valid latitude and longitude in degrees and minutes decodes to within 1e-9 degrees,
    /// with the sign from the hemisphere letter.
    #[test]
    fn position_round_trip(
        lat_deg in 0u32..90,
        lat_min in 0u32..60,
        lat_milli in 0u32..1000,
        lon_deg in 0u32..180,
        lon_min in 0u32..60,
        lon_milli in 0u32..1000,
        south in any::<bool>(),
        west in any::<bool>(),
    ) {
        let lat_field = format!("{lat_deg:02}{lat_min:02}.{lat_milli:03}");
        let lon_field = format!("{lon_deg:03}{lon_min:02}.{lon_milli:03}");
        let mut expected_lat = f64::from(lat_deg) + (f64::from(lat_min) + f64::from(lat_milli) / 1000.0) / 60.0;
        let mut expected_lon = f64::from(lon_deg) + (f64::from(lon_min) + f64::from(lon_milli) / 1000.0) / 60.0;
        if south { expected_lat = -expected_lat; }
        if west { expected_lon = -expected_lon; }
        let parsed = position_of(&lat_field, if south { "S" } else { "N" }, &lon_field, if west { "W" } else { "E" });
        let p = parsed.map_err(|e| TestCaseError::fail(format!("{e:?}")))?
            .ok_or_else(|| TestCaseError::fail("position absent"))?;
        prop_assert!((p.latitude_degrees() - expected_lat).abs() <= 1e-9);
        prop_assert!((p.longitude_degrees() - expected_lon).abs() <= 1e-9);
    }

    /// Minutes from 60 to 99 are always rejected, never carried into the degrees.
    #[test]
    fn position_rejects_minutes_of_60_or_more(
        deg in 0u32..89,
        minutes in 60u32..100,
        milli in 0u32..1000,
    ) {
        let lat = format!("{deg:02}{minutes:02}.{milli:03}");
        prop_assert_eq!(
            position_of(&lat, "N", "01131.000", "E"),
            Err(ParseError::OutOfRange(Field::Latitude))
        );
        let lon = format!("{deg:03}{minutes:02}.{milli:03}");
        prop_assert_eq!(
            position_of("4807.038", "N", &lon, "E"),
            Err(ParseError::OutOfRange(Field::Longitude))
        );
    }
}

// --- Criterion 4 ------------------------------------------------------------------------------

#[test]
fn empty_fields_are_absent_not_zero() {
    // RMC: each empty field is absent while the others keep their values.
    let b = body("GPRMC", &RMC_FIELDS, &[(7, "")]);
    let data = rmc(&b);
    let data = rmc_data(&data);
    assert_eq!(
        data.course_over_ground, None,
        "an empty course is not north"
    );
    assert!(data.speed_over_ground.is_some());

    let b = body("GPRMC", &RMC_FIELDS, &[(6, "")]);
    let data = rmc(&b);
    let data = rmc_data(&data);
    assert_eq!(
        data.speed_over_ground, None,
        "an empty speed is not stationary"
    );
    assert!(data.course_over_ground.is_some());

    // Any empty position field makes the position absent.
    for edits in [
        vec![(2, "")],
        vec![(4, "")],
        vec![(2, ""), (3, "")],
        vec![(4, ""), (5, "")],
        vec![(2, ""), (3, ""), (4, ""), (5, "")],
    ] {
        let b = body("GPRMC", &RMC_FIELDS, &edits);
        assert_eq!(rmc_data(&rmc(&b)).position, None, "{edits:?}");
    }

    // A value without a hemisphere is an error (criterion 3), not an absent position.
    assert_eq!(
        position_of("4807.038", "", "01131.000", "E"),
        Err(ParseError::InvalidHemisphere(Field::Latitude))
    );

    // Everything empty after a valid status.
    let all_empty = rmc("GPRMC,,A,,,,,,,,,");
    assert_eq!(all_empty.time, None);
    assert_eq!(all_empty.date, None);
    let data = rmc_data(&all_empty);
    assert_eq!(data.position, None);
    assert_eq!(data.speed_over_ground, None);
    assert_eq!(data.course_over_ground, None);
    assert_eq!(data.magnetic_variation, None);

    // GGA.
    let g = gga(&body(
        "GPGGA",
        &GGA_FIELDS,
        &[
            (0, ""),
            (5, ""),
            (6, ""),
            (7, ""),
            (8, ""),
            (9, ""),
            (10, ""),
            (11, ""),
        ],
    ));
    assert_eq!(g.time, None);
    assert_eq!(g.quality, None, "an empty quality is not 'no fix'");
    assert_eq!(
        g.satellites, None,
        "empty satellites is not zero satellites"
    );
    assert_eq!(g.hdop, None);
    assert_eq!(g.altitude, None);
    assert_eq!(g.geoid_separation, None);

    // VTG.
    let v = vtg(&body(
        "GPVTG",
        &VTG_FIELDS,
        &[(0, ""), (2, ""), (4, ""), (6, "")],
    ));
    let data = vtg_data(&v);
    assert_eq!(data.course_true, None);
    assert_eq!(data.course_magnetic, None);
    assert_eq!(data.speed_over_ground, None);

    // HDT, DPT, DBT.
    assert_eq!(
        hdt("HEHDT,,T").heading,
        None,
        "an empty heading is not north"
    );
    let d = dpt("SDDPT,,");
    assert_eq!(
        (d.depth, d.offset),
        (None, None),
        "empty depth is not zero depth"
    );
    assert_eq!(dbt("SDDBT,,f,,M,,F").depth, None);
}

// --- Criterion 5 ------------------------------------------------------------------------------

#[test]
fn gga_quality_and_units() {
    let g = gga(GGA);
    assert_eq!(g.talker.as_str(), "GP");
    assert_eq!(
        g.time,
        Some(UtcTime {
            hour: 12,
            minute: 35,
            second: 19.0
        })
    );
    assert_position(g.position, 48.1173, 11.516_666_666_666_7);
    assert_eq!(g.quality, Some(FixQuality::Gps));
    assert_eq!(g.satellites, Some(8));
    assert_close(g.hdop.expect("hdop"), 0.9, 1e-12, "hdop");
    assert_close(g.altitude.expect("altitude"), 545.4, 1e-12, "altitude");
    assert_close(
        g.geoid_separation.expect("geoid"),
        46.9,
        1e-12,
        "geoid separation",
    );

    let qualities = [
        ("1", FixQuality::Gps),
        ("2", FixQuality::Differential),
        ("4", FixQuality::RtkFixed),
        ("5", FixQuality::RtkFloat),
        ("6", FixQuality::Estimated),
        ("7", FixQuality::Manual),
        ("8", FixQuality::Simulation),
        ("3", FixQuality::Other(3)),
        ("9", FixQuality::Other(9)),
        ("42", FixQuality::Other(42)),
    ];
    for (field, expected) in qualities {
        let g = gga(&body("GPGGA", &GGA_FIELDS, &[(5, field)]));
        assert_eq!(g.quality, Some(expected), "quality {field}");
        assert!(g.position.is_some(), "quality {field} keeps the position");
    }

    // Units: metres only.
    let cases = [
        (9, "F", ParseError::InvalidUnit(Field::Altitude)),
        (9, "", ParseError::InvalidUnit(Field::Altitude)),
        (11, "X", ParseError::InvalidUnit(Field::GeoidSeparation)),
        (11, "", ParseError::InvalidUnit(Field::GeoidSeparation)),
    ];
    for (index, unit, expected) in cases {
        let b = body("GPGGA", &GGA_FIELDS, &[(index, unit)]);
        assert_eq!(parse_body(&b), Err(expected), "{b}");
    }

    // Not numbers.
    assert_eq!(
        parse_body(&body("GPGGA", &GGA_FIELDS, &[(5, "x")])),
        Err(ParseError::InvalidNumber(Field::Quality))
    );
    assert_eq!(
        parse_body(&body("GPGGA", &GGA_FIELDS, &[(6, "x")])),
        Err(ParseError::InvalidNumber(Field::Satellites))
    );
    assert_eq!(
        parse_body(&body("GPGGA", &GGA_FIELDS, &[(7, "x")])),
        Err(ParseError::InvalidNumber(Field::Hdop))
    );
}

#[test]
fn gga_no_fix_has_no_position() {
    let g = gga(&body("GPGGA", &GGA_FIELDS, &[(5, "0")]));
    assert_eq!(g.quality, Some(FixQuality::NoFix));
    assert_eq!(
        g.position, None,
        "quality 0 hides a position that is in the fields"
    );

    // And with the position fields empty, as many receivers send them.
    let g = gga("GPGGA,123519,,,,,0,00,,,M,,M,,");
    assert_eq!(g.quality, Some(FixQuality::NoFix));
    assert_eq!(g.position, None);
}

// --- Criterion 6 ------------------------------------------------------------------------------

#[test]
fn vtg_speed_source_and_consistency() {
    let v = vtg(VTG);
    assert_eq!(v.talker.as_str(), "GP");
    let data = vtg_data(&v);
    assert_angle_deg(data.course_true, 54.7, "true course");
    assert_angle_deg(data.course_magnetic, 34.4, "magnetic course");
    // Knots win when both are present: 5.5 kn, not 10.2 km/h (which is 2.8333 m/s).
    assert_close(
        data.speed_over_ground.expect("speed"),
        5.5 * KN,
        1e-12,
        "speed from knots",
    );

    // Knots only.
    let v = vtg(&body("GPVTG", &VTG_FIELDS, &[(6, "")]));
    assert_close(
        vtg_data(&v).speed_over_ground.expect("speed"),
        5.5 * KN,
        1e-12,
        "knots only",
    );

    // Km/h only: 1 km/h is exactly 1/3.6 m/s.
    let v = vtg(&body("GPVTG", &VTG_FIELDS, &[(4, "")]));
    assert_close(
        vtg_data(&v).speed_over_ground.expect("speed"),
        10.2 / 3.6,
        1e-12,
        "km/h only",
    );
    let v = vtg(&body("GPVTG", &VTG_FIELDS, &[(4, ""), (6, "3.6")]));
    assert_close(
        vtg_data(&v).speed_over_ground.expect("speed"),
        1.0,
        1e-12,
        "3.6 km/h",
    );

    // Consistency: 5.0 kn is 9.26 km/h; 0.1 kn is 0.1852 km/h.
    let within = body("GPVTG", &VTG_FIELDS, &[(4, "005.0"), (6, "009.4")]);
    assert_close(
        vtg_data(&vtg(&within)).speed_over_ground.expect("speed"),
        5.0 * KN,
        1e-12,
        "within 0.1 kn",
    );
    let beyond = body("GPVTG", &VTG_FIELDS, &[(4, "005.0"), (6, "009.5")]);
    assert_eq!(parse_body(&beyond), Err(ParseError::InconsistentSpeed));
    let far = body("GPVTG", &VTG_FIELDS, &[(4, "005.5"), (6, "020.0")]);
    assert_eq!(parse_body(&far), Err(ParseError::InconsistentSpeed));
}

#[test]
fn vtg_mode_n_is_void() {
    let v = vtg(&body("GPVTG", &VTG_FIELDS, &[(8, "N")]));
    assert_eq!(
        v.status,
        Validity::Void,
        "mode N is data not valid, whatever the fields hold"
    );

    // Other modes, and no mode field at all (before NMEA 2.3), are valid.
    for mode in ["A", "D", "E", "S"] {
        let v = vtg(&body("GPVTG", &VTG_FIELDS, &[(8, mode)]));
        assert!(matches!(v.status, Validity::Valid(_)), "mode {mode}");
    }
    let eight_fields = VTG.rsplit_once(',').expect("a comma").0;
    assert!(matches!(vtg(eight_fields).status, Validity::Valid(_)));
}

// --- Criterion 7 ------------------------------------------------------------------------------

#[test]
fn hdt_range_and_360() {
    let h = hdt(HDT);
    assert_eq!(h.talker.as_str(), "HE");
    assert_angle_deg(h.heading, 274.07, "heading");

    assert_eq!(hdt("HEHDT,0.0,T").heading.map(Angle::radians), Some(0.0));
    assert_eq!(
        hdt("HEHDT,360.0,T").heading.map(Angle::radians),
        Some(0.0),
        "360.0 is normalised to 0"
    );
    let almost = hdt("HEHDT,359.99,T").heading.expect("heading").radians();
    assert!((0.0..TAU).contains(&almost), "{almost}");
    assert_close(almost, 359.99_f64.to_radians(), 1e-12, "359.99");

    assert_eq!(
        parse_body("HEHDT,361.0,T"),
        Err(ParseError::OutOfRange(Field::Heading))
    );
}

proptest! {
    #[test]
    fn hdt_is_always_in_zero_to_tau(tenths in 0u32..=3600) {
        let text = format!("{:.1}", f64::from(tenths) / 10.0);
        let h = hdt(&format!("HEHDT,{text},T"));
        let radians = h.heading.expect("heading").radians();
        prop_assert!((0.0..TAU).contains(&radians), "{text} gave {radians}");
    }
}

// --- Criterion 8 ------------------------------------------------------------------------------

#[test]
fn dpt_offset() {
    let d = dpt(DPT);
    assert_eq!(d.talker.as_str(), "SD");
    assert_close(d.depth.expect("depth"), 10.5, 1e-12, "depth");
    assert_close(d.offset.expect("offset"), 0.5, 1e-12, "offset");

    // A negative offset (transducer to keel) is legal and kept as sent.
    let d = dpt("SDDPT,10.5,-0.8");
    assert_close(d.offset.expect("offset"), -0.8, 1e-12, "negative offset");

    // The maximum-range field of newer versions is ignored.
    assert_eq!(dpt("SDDPT,10.5,0.5,100"), dpt(DPT));
}

#[test]
fn dbt_unit_preference() {
    // Metres win over feet and fathoms, even when they disagree.
    let d = dbt("SDDBT,34.4,f,10.0,M,5.7,F");
    assert_eq!(d.talker.as_str(), "SD");
    assert_close(d.depth.expect("depth"), 10.0, 1e-12, "metres");

    // Feet when there are no metres; fathoms when there are neither.
    assert_close(
        dbt("SDDBT,34.4,f,,M,5.7,F").depth.expect("depth"),
        34.4 * FOOT,
        1e-12,
        "feet",
    );
    assert_close(
        dbt("SDDBT,,f,,M,5.7,F").depth.expect("depth"),
        5.7 * FATHOM,
        1e-12,
        "fathoms",
    );
    assert_close(
        dbt("SDDBT,10.0,f,,M,,F").depth.expect("depth"),
        3.048,
        1e-12,
        "10 ft",
    );
    assert_close(
        dbt("SDDBT,,f,,M,1.0,F").depth.expect("depth"),
        1.8288,
        1e-12,
        "1 fathom",
    );
}

#[test]
fn negative_depth_rejected() {
    let depth = ParseError::OutOfRange(Field::Depth);
    assert_eq!(parse_body("SDDPT,-1.0,0.5"), Err(depth));
    assert_eq!(parse_body("SDDBT,,f,-1.0,M,,F"), Err(depth));
    assert_eq!(parse_body("SDDBT,-3.0,f,,M,,F"), Err(depth));
    assert_eq!(parse_body("SDDBT,,f,,M,-1.0,F"), Err(depth));
    // Zero is a depth.
    assert_eq!(dpt("SDDPT,0.0,0.5").depth, Some(0.0));
}

// --- Criterion 9 ------------------------------------------------------------------------------

#[test]
fn out_of_range_and_non_finite_numbers_rejected() {
    let out = |f| Err(ParseError::OutOfRange(f));
    let bad = |f| Err(ParseError::InvalidNumber(f));

    // Below zero speed, course or heading outside [0, 360].
    assert_eq!(
        parse_body(&body("GPRMC", &RMC_FIELDS, &[(6, "-1.0")])),
        out(Field::Speed)
    );
    assert_eq!(
        parse_body(&body("GPRMC", &RMC_FIELDS, &[(7, "360.5")])),
        out(Field::Course)
    );
    assert_eq!(
        parse_body(&body("GPRMC", &RMC_FIELDS, &[(7, "-0.1")])),
        out(Field::Course)
    );
    assert_eq!(
        parse_body(&body("GPVTG", &VTG_FIELDS, &[(0, "400.0")])),
        out(Field::Course)
    );
    assert_eq!(
        parse_body(&body("GPVTG", &VTG_FIELDS, &[(2, "-5.0")])),
        out(Field::MagneticCourse)
    );
    assert_eq!(
        parse_body(&body("GPVTG", &VTG_FIELDS, &[(4, "-5.0"), (6, "")])),
        out(Field::Speed)
    );
    assert_eq!(
        parse_body(&body("GPVTG", &VTG_FIELDS, &[(4, ""), (6, "-5.0")])),
        out(Field::Speed)
    );
    assert_eq!(parse_body("HEHDT,-1.0,T"), out(Field::Heading));

    // 360.0 is inside [0, 360].
    assert!(parse_body(&body("GPRMC", &RMC_FIELDS, &[(7, "360.0")])).is_ok());

    // Non-finite numbers and exponents, in every kind of numeric field.
    for text in [
        "nan", "NaN", "inf", "-inf", "+inf", "infinity", "Infinity", "1e3", "1E3", "1.5e-3", "2e0",
    ] {
        assert_eq!(
            parse_body(&body("GPRMC", &RMC_FIELDS, &[(6, text)])),
            bad(Field::Speed),
            "speed {text}"
        );
        assert_eq!(
            parse_body(&body("GPRMC", &RMC_FIELDS, &[(7, text)])),
            bad(Field::Course),
            "course {text}"
        );
        assert_eq!(
            parse_body(&body("GPRMC", &RMC_FIELDS, &[(2, text)])),
            bad(Field::Latitude),
            "latitude {text}"
        );
        assert_eq!(
            parse_body(&format!("HEHDT,{text},T")),
            bad(Field::Heading),
            "heading {text}"
        );
        assert_eq!(
            parse_body(&format!("SDDPT,{text},0.5")),
            bad(Field::Depth),
            "depth {text}"
        );
        assert_eq!(
            parse_body(&body("GPGGA", &GGA_FIELDS, &[(8, text)])),
            bad(Field::Altitude),
            "altitude {text}"
        );
    }
}

proptest! {
    /// A negative speed is never clamped to zero, in RMC or VTG.
    #[test]
    fn negative_speed_is_rejected(speed in -1000.0f64..-0.001) {
        let text = format!("{speed:.3}");
        prop_assert_eq!(
            parse_body(&body("GPRMC", &RMC_FIELDS, &[(6, &text)])),
            Err(ParseError::OutOfRange(Field::Speed))
        );
        prop_assert_eq!(
            parse_body(&body("GPVTG", &VTG_FIELDS, &[(4, &text), (6, "")])),
            Err(ParseError::OutOfRange(Field::Speed))
        );
    }

    /// A course or heading above 360 is never wrapped back into range.
    #[test]
    fn course_and_heading_above_360_are_rejected(degrees in 360.001f64..100_000.0) {
        let text = format!("{degrees:.3}");
        prop_assert_eq!(
            parse_body(&body("GPRMC", &RMC_FIELDS, &[(7, &text)])),
            Err(ParseError::OutOfRange(Field::Course))
        );
        prop_assert_eq!(
            parse_body(&format!("HEHDT,{text},T")),
            Err(ParseError::OutOfRange(Field::Heading))
        );
    }
}

// --- Criterion 10 -----------------------------------------------------------------------------

#[test]
fn unsupported_and_proprietary_sentences() {
    let unsupported = |talker: &str, sentence_type: &str| {
        Ok(Sentence::Unsupported(Unsupported {
            talker: talker.to_string(),
            sentence_type: sentence_type.to_string(),
        }))
    };

    // A standard sentence that is not in the table, whatever its fields hold.
    assert_eq!(
        parse_body("GPGLL,4916.45,N,12311.12,W,225444,A,A"),
        unsupported("GP", "GLL")
    );
    assert_eq!(parse_body("IIMWV,garbage,,,"), unsupported("II", "MWV"));
    // A sentence whose type only starts like a supported one.
    assert_eq!(
        parse_body("GPRMB,A,0.66,L,003,004,"),
        unsupported("GP", "RMB")
    );

    // An encapsulated sentence.
    assert_eq!(
        parse("!AIVDM,1,1,,B,177KQJ5000G?tO`K>RA1wUbN0TKH,0*5C"),
        unsupported("AI", "VDM")
    );

    // A proprietary sentence: the talker is `P`, the type is the rest of the address.
    assert_eq!(parse_body("PGRMZ,93,f,3"), unsupported("P", "GRMZ"));

    // The accessors report the same for an unsupported sentence.
    let s = parse_body("GPGLL,4916.45,N,12311.12,W,225444,A,A").expect("unsupported, not an error");
    assert_eq!((s.talker(), s.sentence_type()), ("GP", "GLL"));
}

#[test]
fn framing_errors_pass_through_unchanged() {
    let bad_checksum = format!("{}*00", &frame(RMC)[..frame(RMC).len() - 3]);
    assert_eq!(
        parse(&bad_checksum),
        Err(ParseError::Sentence(SentenceError::ChecksumMismatch {
            computed: checksum(RMC),
            transmitted: 0
        }))
    );
    assert_eq!(
        parse(RMC),
        Err(ParseError::Sentence(SentenceError::MissingStart))
    );
    // Also for a type the decoder does not support: the checksum is checked first.
    let unsupported_bad = "$GPGLL,4916.45,N,12311.12,W,225444,A,A*00";
    assert!(matches!(
        parse(unsupported_bad),
        Err(ParseError::Sentence(SentenceError::ChecksumMismatch { .. }))
    ));
}

#[test]
fn short_addresses_are_rejected() {
    for b in ["", "G", "GP", "GPRM"] {
        assert_eq!(parse_body(b), Err(ParseError::InvalidAddress), "{b:?}");
    }
}

// --- Criterion 11 -----------------------------------------------------------------------------

fn with_talker(sentence: &Sentence, talker: Talker) -> Sentence {
    let mut s = sentence.clone();
    match &mut s {
        Sentence::Rmc(x) => x.talker = talker,
        Sentence::Gga(x) => x.talker = talker,
        Sentence::Vtg(x) => x.talker = talker,
        Sentence::Hdt(x) => x.talker = talker,
        Sentence::Dpt(x) => x.talker = talker,
        Sentence::Dbt(x) => x.talker = talker,
        Sentence::Unsupported(_) => panic!("only supported sentences have a Talker"),
    }
    s
}

#[test]
fn talker_independent() {
    let samples = [RMC, GGA, VTG, HDT, DPT, DBT];
    for sample in samples {
        let reference = parse_body(sample).expect("the reference sentence decodes");
        let address_len = sample.find(',').expect("a comma");
        let rest = &sample[address_len - 3..];
        // Every two-letter upper-case talker that is not the proprietary prefix.
        for first in 'A'..='Z' {
            if first == 'P' {
                continue;
            }
            for second in 'A'..='Z' {
                let talker_text = format!("{first}{second}");
                let parsed = parse_body(&format!("{talker_text}{rest}"))
                    .unwrap_or_else(|e| panic!("{talker_text}{rest}: {e:?}"));
                assert_eq!(parsed.talker(), talker_text);
                assert_eq!(parsed.sentence_type(), &rest[..3]);
                let talker = Talker([first as u8, second as u8]);
                assert_eq!(
                    parsed,
                    with_talker(&reference, talker),
                    "{talker_text}{rest}"
                );
            }
        }
    }
}

// --- Criterion 12 -----------------------------------------------------------------------------

/// Accepted field counts per sentence type: (address, base fields, minimum, maximum).
fn field_count_cases() -> Vec<(&'static str, Vec<&'static str>, usize, usize)> {
    vec![
        ("GPRMC", RMC_FIELDS.to_vec(), 11, 13),
        ("GPGGA", GGA_FIELDS.to_vec(), 14, 14),
        ("GPVTG", VTG_FIELDS.to_vec(), 8, 9),
        ("HEHDT", HDT_FIELDS.to_vec(), 2, 2),
        ("SDDPT", DPT_FIELDS.to_vec(), 2, 3),
        ("SDDBT", DBT_FIELDS.to_vec(), 6, 6),
    ]
}

#[test]
fn field_count_and_extensions() {
    for (address, base, min, max) in field_count_cases() {
        // Too few fields.
        let few: Vec<&str> = base[..min - 1].to_vec();
        let b = if few.is_empty() {
            address.to_string()
        } else {
            format!("{address},{}", few.join(","))
        };
        assert_eq!(
            parse_body(&b),
            Err(ParseError::FieldCount { found: min - 1 }),
            "{address} with {} fields",
            min - 1
        );

        // Too many fields, written as empty fields so only the count can be wrong.
        let mut many: Vec<&str> = base.clone();
        many.resize(max + 1, "");
        let b = format!("{address},{}", many.join(","));
        assert_eq!(
            parse_body(&b),
            Err(ParseError::FieldCount { found: max + 1 }),
            "{address} with {} fields",
            max + 1
        );
    }

    // Only the address, and one empty field.
    assert_eq!(
        parse_body("GPRMC"),
        Err(ParseError::FieldCount { found: 0 })
    );
    assert_eq!(
        parse_body("GPRMC,"),
        Err(ParseError::FieldCount { found: 1 })
    );
}

#[test]
fn newer_version_extensions_are_ignored() {
    // RMC: mode indicator (NMEA 2.3) and navigation status (NMEA 4.1) after the 11 fields.
    let base = parse_body(RMC).expect("RMC");
    assert_eq!(parse_body(&format!("{RMC},A")), Ok(base.clone()));
    assert_eq!(parse_body(&format!("{RMC},D")), Ok(base.clone()));
    assert_eq!(parse_body(&format!("{RMC},A,S")), Ok(base));

    // VTG: the mode indicator is optional.
    let without_mode = VTG.rsplit_once(',').expect("a comma").0;
    assert_eq!(parse_body(without_mode), parse_body(VTG));

    // DPT: the maximum-range field.
    assert_eq!(parse_body("SDDPT,10.5,0.5,"), parse_body(DPT));
    assert_eq!(parse_body("SDDPT,10.5,0.5,200"), parse_body(DPT));
}

// --- Criterion 13 -----------------------------------------------------------------------------

/// Calls `f` with every string of up to `max_len` bytes over `alphabet`, shortest first.
fn for_each_string(alphabet: &[u8], max_len: usize, f: &mut impl FnMut(&str)) {
    let mut indices: Vec<usize> = Vec::new();
    loop {
        let bytes: Vec<u8> = indices.iter().map(|&i| alphabet[i]).collect();
        f(std::str::from_utf8(&bytes).expect("ASCII alphabet"));
        // Next string in length-then-lexicographic order.
        let mut position = indices.len();
        loop {
            if position == 0 {
                indices.push(0);
                if indices.len() > max_len {
                    return;
                }
                break;
            }
            position -= 1;
            indices[position] += 1;
            if indices[position] < alphabet.len() {
                break;
            }
            indices[position] = 0;
        }
        if indices.len() > max_len {
            return;
        }
    }
}

/// The probes below take their sentences from `field_count_cases`, so a type added to `SUPPORTED`
/// fails here until it has a base example to probe.
#[test]
fn field_probes_cover_every_supported_sentence() {
    let mut probed: Vec<&str> = field_count_cases()
        .iter()
        .map(|case| &case.0[2..])
        .collect();
    let mut supported: Vec<&str> = SUPPORTED.iter().map(|s| s.sentence_type).collect();
    probed.sort_unstable();
    supported.sort_unstable();
    assert_eq!(probed, supported);
}

/// The framing and address layer: short bodies, every one of them.
#[test]
fn never_panics_on_short_bodies() {
    assert!(parse_body(RMC).is_ok(), "guard: a good sentence decodes");

    // Every ASCII body of up to two bytes, including control characters.
    let ascii: Vec<u8> = (0u8..128).collect();
    for_each_string(&ascii, 2, &mut |b| {
        let _ = parse_body(b);
    });

    // Every printable body of up to three bytes.
    let printable: Vec<u8> = (0x20u8..0x7F).collect();
    for_each_string(&printable, 3, &mut |b| {
        let _ = parse_body(b);
    });
}

/// The characters that decide what a field parser does: digits at both ends of the range, the
/// sign, the decimal point, the exponent, the letters that spell `inf` and `nan`, and the
/// hemisphere, status, unit and reference letters.
const FIELD_ALPHABET: &[u8] = b"09.-+eEinfaNSWAVKMT";

/// The field parsers: every field of every supported sentence takes every value of up to three
/// bytes over `FIELD_ALPHABET`, with the other fields valid so the sentence gets that far. The
/// cost is about 7,000 parses per field and does not depend on the number of sentences or on
/// how many sentences share a parser.
#[test]
fn never_panics_on_any_short_field() {
    assert!(parse_body(RMC).is_ok(), "guard: a good sentence decodes");
    for (address, base, _, _) in field_count_cases() {
        for index in 0..base.len() {
            for_each_string(FIELD_ALPHABET, 3, &mut |value| {
                let _ = parse_body(&body(address, &base, &[(index, value)]));
            });
        }
    }
}

/// The field splitter: how many fields there are and which of them are empty, for every
/// supported address and for a standard and a proprietary one that are not supported.
#[test]
fn never_panics_on_any_field_layout() {
    assert!(parse_body(RMC).is_ok(), "guard: a good sentence decodes");
    let mut addresses: Vec<&str> = field_count_cases().iter().map(|case| case.0).collect();
    addresses.extend(["GPGLL", "PGRMZ"]);
    for address in addresses {
        for_each_string(b",0A", 6, &mut |suffix| {
            let _ = parse_body(&format!("{address},{suffix}"));
        });
    }
}

/// Printable ASCII bytes, as a strategy for text of up to `max` characters.
fn printable_text(max: usize) -> impl Strategy<Value = String> {
    prop::collection::vec(0x20u8..0x7F, 0..=max)
        .prop_map(|bytes| String::from_utf8(bytes).expect("printable ASCII"))
}

/// A field alphabet that is mostly what real fields contain, so the numeric and letter paths run.
fn field_text() -> impl Strategy<Value = String> {
    const ALPHABET: &[u8] = b"0123456789.-+eEnNaAfFiIsSwWvVmMkKtTdD ";
    prop::collection::vec(prop::sample::select(ALPHABET), 0..=10)
        .prop_map(|bytes| String::from_utf8(bytes).expect("ASCII"))
}

proptest! {
    /// Any printable body of up to 76 characters (an 80-character sentence) with a correct
    /// checksum.
    #[test]
    fn never_panics_on_arbitrary_fields(
        address in prop::sample::select(vec![
            "GPRMC", "GPGGA", "GPVTG", "HEHDT", "SDDPT", "SDDBT", "GPGLL", "PGRMZ", "AIVDM",
        ]),
        fields in prop::collection::vec(field_text(), 0..=14),
        free_text in printable_text(76),
    ) {
        prop_assert!(parse_body(RMC).is_ok(), "guard: a good sentence decodes");
        let structured = format!("{address},{}", fields.join(","));
        if structured.len() <= 76 {
            let _ = parse_body(&structured);
        }
        let _ = parse_body(&free_text);
    }

    /// Any text at all, with or without framing: an error or a value, never a panic.
    #[test]
    fn never_panics_on_any_text(text in any::<String>()) {
        prop_assert!(parse_body(RMC).is_ok(), "guard: a good sentence decodes");
        let _ = parse(&text);
    }
}

// --- Criterion 14 -----------------------------------------------------------------------------

fn date_of(field: &str) -> Result<Option<Date>, ParseError> {
    match parse_body(&body("GPRMC", &RMC_FIELDS, &[(8, field)]))? {
        Sentence::Rmc(r) => Ok(r.date),
        other => panic!("expected an RMC, got {other:?}"),
    }
}

#[test]
fn rmc_date_two_digit_year() {
    let cases = [
        ("230394", 1994, 3, 23),
        ("010180", 1980, 1, 1),
        ("311299", 1999, 12, 31),
        ("010100", 2000, 1, 1),
        ("010127", 2027, 1, 1),
        ("311279", 2079, 12, 31),
        // Leap days: 1980, 1996 and 2000 are leap years.
        ("290280", 1980, 2, 29),
        ("290296", 1996, 2, 29),
        ("290200", 2000, 2, 29),
    ];
    for (field, year, month, day) in cases {
        assert_eq!(
            date_of(field),
            Ok(Some(Date { year, month, day })),
            "{field}"
        );
    }
}

#[test]
fn rmc_impossible_date_rejected() {
    for field in [
        "300294",  // 30 February
        "290294",  // 29 February in a common year
        "290201",  // 29 February 2001
        "011394",  // month 13
        "010094",  // month 0
        "000194",  // day 0
        "320194",  // day 32
        "310494",  // 31 April
        "2303",    // too short
        "2303940", // too long
        "23039a",  // not digits
    ] {
        assert_eq!(date_of(field), Err(ParseError::InvalidDate), "{field}");
    }
}

#[test]
fn rmc_impossible_time_rejected() {
    // Beyond the spec's list: a time that cannot exist is rejected, not clamped (criterion 9's
    // rule applied to the time field). Flagged for review in the pull request.
    for field in ["240000", "126000", "123599.5", "12", "12a519"] {
        let b = body("GPRMC", &RMC_FIELDS, &[(0, field)]);
        assert_eq!(parse_body(&b), Err(ParseError::InvalidTime), "{field}");
    }
    let r = rmc(&body("GPRMC", &RMC_FIELDS, &[(0, "123519.25")]));
    assert_eq!(
        r.time,
        Some(UtcTime {
            hour: 12,
            minute: 35,
            second: 19.25
        })
    );
}

// --- Criterion 15 -----------------------------------------------------------------------------

/// What a corpus example demonstrates.
#[derive(Clone, Copy)]
enum Kind {
    /// A complete, valid sentence.
    Valid,
    /// A valid sentence in which the named field (an entry of `absent_cases`) is empty.
    Absent(&'static str),
    /// A sentence that must be rejected with exactly this error.
    Rejected(ParseError),
}

struct Example {
    sentence_type: &'static str,
    kind: Kind,
    body: &'static str,
}

use Kind::{Absent, Rejected, Valid};

const fn ex(sentence_type: &'static str, kind: Kind, body: &'static str) -> Example {
    Example {
        sentence_type,
        kind,
        body,
    }
}

/// Every supported sentence type needs entries here. Adding a type to `SUPPORTED` without
/// adding its examples fails `every_supported_sentence_has_examples`.
static CORPUS: &[Example] = &[
    ex("RMC", Valid, RMC),
    ex(
        "RMC",
        Absent("time"),
        "GPRMC,,A,4807.038,N,01131.000,E,022.4,084.4,230394,003.1,W",
    ),
    ex(
        "RMC",
        Absent("date"),
        "GPRMC,123519,A,4807.038,N,01131.000,E,022.4,084.4,,003.1,W",
    ),
    ex(
        "RMC",
        Absent("position"),
        "GPRMC,123519,A,,,,,022.4,084.4,230394,003.1,W",
    ),
    ex(
        "RMC",
        Absent("speed"),
        "GPRMC,123519,A,4807.038,N,01131.000,E,,084.4,230394,003.1,W",
    ),
    ex(
        "RMC",
        Absent("course"),
        "GPRMC,123519,A,4807.038,N,01131.000,E,022.4,,230394,003.1,W",
    ),
    ex(
        "RMC",
        Absent("variation"),
        "GPRMC,123519,A,4807.038,N,01131.000,E,022.4,084.4,230394,,",
    ),
    ex(
        "RMC",
        Rejected(ParseError::OutOfRange(Field::Speed)),
        "GPRMC,123519,A,4807.038,N,01131.000,E,-1.0,084.4,230394,003.1,W",
    ),
    ex("GGA", Valid, GGA),
    ex(
        "GGA",
        Absent("time"),
        "GPGGA,,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,",
    ),
    ex(
        "GGA",
        Absent("position"),
        "GPGGA,123519,,,,,1,08,0.9,545.4,M,46.9,M,,",
    ),
    ex(
        "GGA",
        Absent("quality"),
        "GPGGA,123519,4807.038,N,01131.000,E,,08,0.9,545.4,M,46.9,M,,",
    ),
    ex(
        "GGA",
        Absent("satellites"),
        "GPGGA,123519,4807.038,N,01131.000,E,1,,0.9,545.4,M,46.9,M,,",
    ),
    ex(
        "GGA",
        Absent("hdop"),
        "GPGGA,123519,4807.038,N,01131.000,E,1,08,,545.4,M,46.9,M,,",
    ),
    ex(
        "GGA",
        Absent("altitude"),
        "GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,,,46.9,M,,",
    ),
    ex(
        "GGA",
        Absent("geoid_separation"),
        "GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,,,,",
    ),
    ex(
        "GGA",
        Rejected(ParseError::InvalidUnit(Field::Altitude)),
        "GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,F,46.9,M,,",
    ),
    ex("VTG", Valid, VTG),
    ex(
        "VTG",
        Absent("course_true"),
        "GPVTG,,T,034.4,M,005.5,N,010.2,K,A",
    ),
    ex(
        "VTG",
        Absent("course_magnetic"),
        "GPVTG,054.7,T,,M,005.5,N,010.2,K,A",
    ),
    ex("VTG", Absent("speed"), "GPVTG,054.7,T,034.4,M,,N,,K,A"),
    ex(
        "VTG",
        Rejected(ParseError::InconsistentSpeed),
        "GPVTG,054.7,T,034.4,M,005.0,N,009.5,K,A",
    ),
    ex("HDT", Valid, HDT),
    ex("HDT", Absent("heading"), "HEHDT,,T"),
    ex(
        "HDT",
        Rejected(ParseError::OutOfRange(Field::Heading)),
        "HEHDT,361.0,T",
    ),
    ex("DPT", Valid, DPT),
    ex("DPT", Absent("depth"), "SDDPT,,0.5"),
    ex("DPT", Absent("offset"), "SDDPT,10.5,"),
    ex(
        "DPT",
        Rejected(ParseError::OutOfRange(Field::Depth)),
        "SDDPT,-1.0,0.5",
    ),
    ex("DBT", Valid, DBT),
    ex("DBT", Absent("depth"), "SDDBT,,f,,M,,F"),
    ex(
        "DBT",
        Rejected(ParseError::OutOfRange(Field::Depth)),
        "SDDBT,,f,-1.0,M,,F",
    ),
];

/// Whether the named field of a decoded sentence is absent. Panics for a name it does not know,
/// so a new absent case needs a check here as well as an example.
fn is_absent(sentence: &Sentence, case: &str) -> bool {
    match (sentence, case) {
        (Sentence::Rmc(r), "time") => r.time.is_none(),
        (Sentence::Rmc(r), "date") => r.date.is_none(),
        (Sentence::Rmc(r), "position") => rmc_data(r).position.is_none(),
        (Sentence::Rmc(r), "speed") => rmc_data(r).speed_over_ground.is_none(),
        (Sentence::Rmc(r), "course") => rmc_data(r).course_over_ground.is_none(),
        (Sentence::Rmc(r), "variation") => rmc_data(r).magnetic_variation.is_none(),
        (Sentence::Gga(g), "time") => g.time.is_none(),
        (Sentence::Gga(g), "position") => g.position.is_none(),
        (Sentence::Gga(g), "quality") => g.quality.is_none(),
        (Sentence::Gga(g), "satellites") => g.satellites.is_none(),
        (Sentence::Gga(g), "hdop") => g.hdop.is_none(),
        (Sentence::Gga(g), "altitude") => g.altitude.is_none(),
        (Sentence::Gga(g), "geoid_separation") => g.geoid_separation.is_none(),
        (Sentence::Vtg(v), "course_true") => vtg_data(v).course_true.is_none(),
        (Sentence::Vtg(v), "course_magnetic") => vtg_data(v).course_magnetic.is_none(),
        (Sentence::Vtg(v), "speed") => vtg_data(v).speed_over_ground.is_none(),
        (Sentence::Hdt(h), "heading") => h.heading.is_none(),
        (Sentence::Dpt(d), "depth") => d.depth.is_none(),
        (Sentence::Dpt(d), "offset") => d.offset.is_none(),
        (Sentence::Dbt(d), "depth") => d.depth.is_none(),
        _ => panic!(
            "no absent-field check for {} / {case}",
            sentence.sentence_type()
        ),
    }
}

#[test]
fn every_supported_sentence_has_examples() {
    assert!(
        SUPPORTED.len() >= 6,
        "the table lost entries: {}",
        SUPPORTED.len()
    );

    // No duplicate entries, no example for a type that is not in the table.
    for (i, entry) in SUPPORTED.iter().enumerate() {
        assert!(
            SUPPORTED[i + 1..]
                .iter()
                .all(|e| e.sentence_type != entry.sentence_type),
            "{} is listed twice",
            entry.sentence_type
        );
    }
    for example in CORPUS {
        assert!(
            SUPPORTED
                .iter()
                .any(|e| e.sentence_type == example.sentence_type),
            "example for {} which is not in SUPPORTED: {}",
            example.sentence_type,
            example.body
        );
    }

    for entry in SUPPORTED {
        let own: Vec<&Example> = CORPUS
            .iter()
            .filter(|e| e.sentence_type == entry.sentence_type)
            .collect();

        assert!(
            own.iter().any(|e| matches!(e.kind, Valid)),
            "{}: no valid example",
            entry.sentence_type
        );
        assert!(
            own.iter().any(|e| matches!(e.kind, Rejected(_))),
            "{}: no rejected example",
            entry.sentence_type
        );
        for case in entry.absent_cases {
            assert!(
                own.iter()
                    .any(|e| matches!(e.kind, Absent(name) if name == *case)),
                "{}: no example with {case} absent",
                entry.sentence_type
            );
        }
        // An example may not name an absent case the table does not document.
        for e in &own {
            if let Absent(name) = e.kind {
                assert!(
                    entry.absent_cases.contains(&name),
                    "{}: example for undocumented absent case {name}",
                    entry.sentence_type
                );
            }
        }

        // `parse` handles the entry: valid and absent examples decode to this very type, absent
        // examples really have the field absent, rejected examples fail with the stated error.
        for e in own {
            let result = parse_body(e.body);
            match e.kind {
                Valid => {
                    let s = result.unwrap_or_else(|err| panic!("{}: {err:?}", e.body));
                    assert_eq!(s.sentence_type(), entry.sentence_type, "{}", e.body);
                }
                Absent(case) => {
                    let s = result.unwrap_or_else(|err| panic!("{}: {err:?}", e.body));
                    assert_eq!(s.sentence_type(), entry.sentence_type, "{}", e.body);
                    assert!(is_absent(&s, case), "{}: {case} should be absent", e.body);
                }
                Rejected(expected) => assert_eq!(result, Err(expected), "{}", e.body),
            }
        }
    }
}

// --- Cases found while implementing (criteria 16 to 19) ---------------------------------------
//
// The spec did not name these. Each fills a gap that would otherwise let a wrong value through or
// reject a right one, and each is a criterion in the spec.

#[test]
fn rmc_status_other_than_a_is_void() {
    // Only `A` says the data is good; an empty, lower-case or unknown status is not used.
    for status in ["V", "", "X", "a", "AA", "1"] {
        let r = rmc(&body("GPRMC", &RMC_FIELDS, &[(1, status)]));
        assert_eq!(r.status, Validity::Void, "status {status:?}");
        assert!(r.time.is_some() && r.date.is_some(), "status {status:?}");
    }
    assert!(matches!(rmc(RMC).status, Validity::Valid(_)));
}

#[test]
fn gga_whole_number_fields_and_hdop() {
    for (index, field) in [(5, Field::Quality), (6, Field::Satellites)] {
        let parse_with = |text: &str| parse_body(&body("GPGGA", &GGA_FIELDS, &[(index, text)]));
        // A sign, a fraction, an exponent or a space is not a whole number.
        for bad in ["1.5", "-1", "+1", "1e1", " 1", "1 "] {
            assert_eq!(
                parse_with(bad),
                Err(ParseError::InvalidNumber(field)),
                "{bad:?}"
            );
        }
        // More than a byte is rejected, never saturated.
        for big in ["256", "300", "9999999999"] {
            assert_eq!(
                parse_with(big),
                Err(ParseError::OutOfRange(field)),
                "{big:?}"
            );
        }
        assert!(parse_with("255").is_ok());
    }
    assert_eq!(
        parse_body(&body("GPGGA", &GGA_FIELDS, &[(7, "-0.9")])),
        Err(ParseError::OutOfRange(Field::Hdop))
    );
    assert_eq!(
        gga(&body("GPGGA", &GGA_FIELDS, &[(7, "0")])).hdop,
        Some(0.0)
    );
}

#[test]
fn gga_unit_letter_is_checked_even_when_the_value_is_empty() {
    assert_eq!(
        parse_body(&body("GPGGA", &GGA_FIELDS, &[(8, ""), (9, "F")])),
        Err(ParseError::InvalidUnit(Field::Altitude))
    );
    assert_eq!(
        parse_body(&body("GPGGA", &GGA_FIELDS, &[(10, ""), (11, "X")])),
        Err(ParseError::InvalidUnit(Field::GeoidSeparation))
    );
    // An empty value with an empty or the right letter is just absent.
    for letter in ["", "M"] {
        let g = gga(&body("GPGGA", &GGA_FIELDS, &[(8, ""), (9, letter)]));
        assert_eq!(g.altitude, None);
    }
}

#[test]
fn gga_no_fix_does_not_read_the_position_fields() {
    let g = gga(&body(
        "GPGGA",
        &GGA_FIELDS,
        &[(1, "garbage"), (2, "?"), (5, "0")],
    ));
    assert_eq!(g.quality, Some(FixQuality::NoFix));
    assert_eq!(g.position, None);
    // With a fix the same fields are an error.
    assert_eq!(
        parse_body(&body("GPGGA", &GGA_FIELDS, &[(1, "garbage"), (2, "?")])),
        Err(ParseError::InvalidNumber(Field::Latitude))
    );
}

#[test]
fn a_course_of_360_degrees_is_normalised_to_zero() {
    let r = rmc(&body("GPRMC", &RMC_FIELDS, &[(7, "360.0")]));
    assert_angle_deg(rmc_data(&r).course_over_ground, 0.0, "RMC course");
    let v = vtg(&body("GPVTG", &VTG_FIELDS, &[(0, "360"), (2, "360.00")]));
    let data = vtg_data(&v);
    assert_angle_deg(data.course_true, 0.0, "VTG true course");
    assert_angle_deg(data.course_magnetic, 0.0, "VTG magnetic course");
    assert_eq!(
        parse_body(&body("GPVTG", &VTG_FIELDS, &[(0, "360.1")])),
        Err(ParseError::OutOfRange(Field::Course))
    );
}

#[test]
fn magnetic_variation_is_zero_to_180_with_a_hemisphere() {
    let with = |value: &str, hemisphere: &str| {
        parse_body(&body("GPRMC", &RMC_FIELDS, &[(9, value), (10, hemisphere)]))
    };
    assert!(with("180.0", "W").is_ok());
    for (value, hemisphere, expected) in [
        (
            "180.1",
            "E",
            ParseError::OutOfRange(Field::MagneticVariation),
        ),
        (
            "-3.1",
            "W",
            ParseError::OutOfRange(Field::MagneticVariation),
        ),
        (
            "3.1",
            "",
            ParseError::InvalidHemisphere(Field::MagneticVariation),
        ),
        (
            "3.1",
            "N",
            ParseError::InvalidHemisphere(Field::MagneticVariation),
        ),
        (
            "3.1e0",
            "E",
            ParseError::InvalidNumber(Field::MagneticVariation),
        ),
    ] {
        assert_eq!(
            with(value, hemisphere),
            Err(expected),
            "{value} {hemisphere}"
        );
    }
    // An empty value is absent whatever the letter says.
    assert_eq!(
        rmc_data(&rmc(&body("GPRMC", &RMC_FIELDS, &[(9, ""), (10, "")]))).magnetic_variation,
        None
    );
}

#[test]
fn time_is_plain_digits() {
    // An exponent or a stray character in the fraction is rejected like one in any other number.
    for field in [
        "123519.5e1",
        "123519.0e-1",
        "123519.",
        "123519.+5",
        "123519. 5",
        "123519.5.5",
        "12 519",
        "+23519",
    ] {
        let b = body("GPRMC", &RMC_FIELDS, &[(0, field)]);
        assert_eq!(parse_body(&b), Err(ParseError::InvalidTime), "{field:?}");
    }
}

#[test]
fn addresses_are_upper_case_letters_and_digits() {
    for address in [
        "gprmc", "GPrmc", "gpRMC", "GP-MC", "GP MC", "G*RMC", "GP.MC",
    ] {
        let b = body(address, &RMC_FIELDS, &[]);
        assert_eq!(
            parse_body(&b),
            Err(ParseError::InvalidAddress),
            "{address:?}"
        );
    }
}

#[test]
fn proprietary_addresses_need_a_manufacturer_code() {
    for address in ["P", "PG", "PGR"] {
        assert_eq!(
            parse_body(&format!("{address},1")),
            Err(ParseError::InvalidAddress),
            "{address:?}"
        );
    }
    assert_eq!(
        parse_body("PGRM,1"),
        Ok(Sentence::Unsupported(Unsupported {
            talker: "P".to_string(),
            sentence_type: "GRM".to_string(),
        }))
    );
}

#[test]
fn unit_letters_are_checked_when_the_value_is_present() {
    // VTG: T, M, N and K.
    for (index, letter, field) in [
        (1, "M", Field::Course),
        (3, "T", Field::MagneticCourse),
        (5, "K", Field::Speed),
        (7, "N", Field::Speed),
        (1, "", Field::Course),
        (7, "", Field::Speed),
    ] {
        assert_eq!(
            parse_body(&body("GPVTG", &VTG_FIELDS, &[(index, letter)])),
            Err(ParseError::InvalidUnit(field)),
            "VTG field {index} = {letter:?}"
        );
    }
    // HDT: T.
    for letter in ["M", ""] {
        assert_eq!(
            parse_body(&format!("HEHDT,274.07,{letter}")),
            Err(ParseError::InvalidUnit(Field::Heading)),
            "HDT {letter:?}"
        );
    }
    // DBT: f, M and F.
    for (index, letter) in [(1, "M"), (3, "f"), (5, "M"), (1, ""), (3, "")] {
        assert_eq!(
            parse_body(&body("SDDBT", &DBT_FIELDS, &[(index, letter)])),
            Err(ParseError::InvalidUnit(Field::Depth)),
            "DBT field {index} = {letter:?}"
        );
    }
    // With the value empty, a missing letter is fine, and a wrong one is still wrong.
    assert_eq!(dbt("SDDBT,,,,,,").depth, None);
    assert_eq!(hdt("HEHDT,,").heading, None);
    assert_eq!(
        parse_body("SDDBT,,x,,,,"),
        Err(ParseError::InvalidUnit(Field::Depth))
    );
    // A void VTG is not read, so its letters do not matter.
    assert_eq!(
        vtg(&body("GPVTG", &VTG_FIELDS, &[(1, "X"), (8, "N")])).status,
        Validity::Void
    );
}

// --- Boundaries the mutation run showed were not pinned (criteria 3, 14 and 19) ---------------

#[test]
fn days_in_each_month_and_leap_years() {
    let date = |text: &str| parse_body(&body("GPRMC", &RMC_FIELDS, &[(8, text)])).map(|_| ());
    // Last valid day of every month in a non-leap year (2023), and one past it.
    for (month, last) in [
        (1, 31),
        (2, 28),
        (3, 31),
        (4, 30),
        (5, 31),
        (6, 30),
        (7, 31),
        (8, 31),
        (9, 30),
        (10, 31),
        (11, 30),
        (12, 31),
    ] {
        assert_eq!(
            date(&format!("{last:02}{month:02}23")),
            Ok(()),
            "{last}/{month}"
        );
        assert_eq!(
            date(&format!("{:02}{month:02}23", last + 1)),
            Err(ParseError::InvalidDate),
            "{}/{month}",
            last + 1
        );
    }
    // 29 February: a leap year (2024, 2000 and 1996) and a common one (2023, 2001).
    for year in ["24", "00", "96"] {
        assert_eq!(date(&format!("2902{year}")), Ok(()), "29 Feb {year}");
    }
    for year in ["23", "01", "97"] {
        assert_eq!(
            date(&format!("2902{year}")),
            Err(ParseError::InvalidDate),
            "29 Feb {year}"
        );
    }
    assert_eq!(date("300224"), Err(ParseError::InvalidDate));
    assert_eq!(date("010023"), Err(ParseError::InvalidDate));
    assert_eq!(date("011323"), Err(ParseError::InvalidDate));
    assert_eq!(date("000123"), Err(ParseError::InvalidDate));
}

#[test]
fn time_accepts_its_last_valid_value() {
    let time = |text: &str| parse_body(&body("GPRMC", &RMC_FIELDS, &[(0, text)])).map(|_| ());
    for ok in ["000000", "235959", "235959.999", "120000.0"] {
        assert_eq!(time(ok), Ok(()), "{ok}");
    }
    for bad in ["240000", "236000", "235960", "235960.0"] {
        assert_eq!(time(bad), Err(ParseError::InvalidTime), "{bad}");
    }
}

#[test]
fn a_negative_zero_is_read_as_zero() {
    // `-0` is a legal way to write zero, and it must not leave a sign bit behind.
    let g = gga(&body("GPGGA", &GGA_FIELDS, &[(7, "-0"), (8, "-0.0")]));
    for (value, what) in [(g.hdop, "HDOP"), (g.altitude, "altitude")] {
        let value = value.unwrap_or(f64::NAN);
        assert_eq!(value, 0.0, "{what}");
        assert!(value.is_sign_positive(), "{what} kept a negative sign");
    }
    let d = dpt("SDDPT,10.0,-0.0");
    assert!(d.offset.unwrap_or(f64::NAN).is_sign_positive());
}

#[test]
fn coordinate_digits_must_be_digits() {
    // Right length, wrong characters: the length check alone would let these through.
    for (latitude, longitude) in [("48x7.038", "01131.000"), ("4807.038", "0113a.000")] {
        let b = body("GPGGA", &GGA_FIELDS, &[(1, latitude), (3, longitude)]);
        assert!(
            matches!(parse_body(&b), Err(ParseError::InvalidNumber(_))),
            "{latitude} {longitude}"
        );
    }
}
