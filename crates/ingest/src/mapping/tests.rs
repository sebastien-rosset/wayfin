//! Tests for SPEC-0031 (which sentence field fills which path of the store).
//!
//! [`cases`] is the table of the spec, transcribed by hand with an example sentence and its value for
//! each row; the values are literals with their unit conversions written out, never computed with the
//! code under test. The example bodies are those of `nmea0183/parse/tests.rs`.

use std::collections::{BTreeMap, BTreeSet};

use navcore::store::{Clock, Freshness, ManualClock, Monotonic, Quality, Snapshot, Store};
use proptest::prelude::*;

use super::*;
use crate::nmea0183::checksum;
use crate::nmea0183::parse::parse;

// --- The table of the spec, as data ---------------------------------------------------------------

const RMC: &str = "GPRMC,123519,A,4807.038,N,01131.000,E,022.4,084.4,230394,003.1,W";
const GGA: &str = "GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,";
const GLL: &str = "GPGLL,4807.038,N,01131.000,E,123519,A,A";
/// The GNS example with the differential age and station filled.
const GNS: &str = "GNGNS,123519.00,4807.038,N,01131.000,E,AD,12,0.9,545.4,46.9,2.5,0120";
const VTG: &str = "GPVTG,054.7,T,034.4,M,005.5,N,010.2,K,A";
const HDG: &str = "HCHDG,98.3,1.2,E,12.6,W";
const HDM: &str = "HCHDM,98.3,M";
const HDT: &str = "HEHDT,274.07,T";
const THS: &str = "GPTHS,338.0,A";
const VHW: &str = "IIVHW,054.7,T,034.4,M,05.5,N,10.2,K";
const ROT: &str = "HEROT,-11.2,A";
const RSA: &str = "ERRSA,-5.0,A,3.5,A";
const VLW: &str = "VWVLW,123.4,N,5.6,N,200.0,N,7.8,N";
const DPT: &str = "SDDPT,10.5,0.5";
const DBT: &str = "SDDBT,34.4,f,10.5,M,5.7,F";
const DBK: &str = "SDDBK,34.4,f,10.5,M,5.7,F";
const DBS: &str = "SDDBS,34.4,f,10.5,M,5.7,F";
const GSA: &str = "GPGSA,A,3,04,05,09,12,24,,,,,,,,2.1,1.2,1.7";
/// The apparent wind.
const MWV_R: &str = "WIMWV,045.0,R,12.5,N,A";
/// The true wind.
const MWV_T: &str = "WIMWV,120.0,T,10.0,N,A";
const MWD: &str = "IIMWD,270.0,T,262.5,M,12.5,N,6.4,M";
const VWR: &str = "IIVWR,075.0,R,12.5,N,6.4,M,23.2,K";
const VWT: &str = "IIVWT,75.0,R,1.0,N,0.51,M,1.85,K";
const MTW: &str = "IIMTW,18.5,C";
const MTA: &str = "WIMTA,21.5,C";
const MDA: &str = "WIMDA,29.92,I,1.013,B,21.5,C,18.2,C,65,,14.3,C,270,T,265,M,12.0,N,6.2,M";

/// Sentences that decode and have no row.
const WITHOUT_ROWS: [&str; 7] = [
    "GPZDA,123519.00,23,03,1994,00,00",
    "GPGST,123519.00,1.6,2.4,1.5,87.0,2.1,1.7,3.9",
    "ERRPM,S,1,740.0,50.0,A",
    "IIOSD,274.1,A,270.5,W,5.5,W,090.0,0.8,N",
    "ECAPB,A,A,0.25,L,N,V,V,087.5,T,MARK1,090.0,T,092.0,T",
    "GNTXT,01,01,02,u-blox AG - www.u-blox.com",
    // A type the decoder does not know.
    "GPXYZ,1,2,3",
];

/// Metres per second in a knot, radians in a degree, kelvin at 0 degrees Celsius.
const KN: f64 = 1852.0 / 3600.0;
const DEG: f64 = std::f64::consts::PI / 180.0;
const ZERO_C: f64 = 273.15;

/// What the store must be told about a path.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Want {
    Num(f64),
    /// Latitude and longitude in degrees.
    Pos(f64, f64),
    NoData,
}
use Want::{NoData, Num, Pos};

/// 48 degrees 07.038 minutes north, 11 degrees 31.000 minutes east.
const FIX: Want = Pos(48.0 + 7.038 / 60.0, 11.0 + 31.0 / 60.0);

const POSITION: &str = "navigation.position";
const ALTITUDE: &str = "navigation.gnss.antennaAltitude";

/// One row of the spec's table and what it reads in an example.
struct Case {
    body: &'static str,
    path: &'static str,
    timeout: u64,
    rank: u8,
    /// The fields that hold the value, counted from 0 after the address: empty, the row is absent.
    fields: &'static [usize],
    want: Want,
}

impl Case {
    fn sentence(&self) -> &'static str {
        &self.body[2..5]
    }
}

#[rustfmt::skip]
fn cases() -> Vec<Case> {
    let case = |body, path, timeout, rank, fields, want| Case { body, path, timeout, rank, fields, want };
    vec![
        // Position and motion over the ground.
        case(GGA, "navigation.position", 5, 1, &[1, 2, 3, 4], FIX),
        case(GNS, "navigation.position", 5, 2, &[1, 2, 3, 4], FIX),
        case(RMC, "navigation.position", 5, 3, &[2, 3, 4, 5], FIX),
        case(GLL, "navigation.position", 5, 4, &[0, 1, 2, 3], FIX),
        case(RMC, "navigation.speedOverGround", 5, 1, &[6], Num(22.4 * KN)),
        case(VTG, "navigation.speedOverGround", 5, 2, &[4, 6], Num(5.5 * KN)),
        case(RMC, "navigation.courseOverGroundTrue", 5, 1, &[7], Num(84.4 * DEG)),
        case(VTG, "navigation.courseOverGroundTrue", 5, 2, &[0], Num(54.7 * DEG)),
        case(VTG, "navigation.courseOverGroundMagnetic", 5, 1, &[2], Num(34.4 * DEG)),
        case(RMC, "navigation.magneticVariation", 5, 1, &[9], Num(-3.1 * DEG)),
        case(HDG, "navigation.magneticVariation", 5, 2, &[3], Num(-12.6 * DEG)),
        // GNSS quality.
        case(GGA, "navigation.gnss.satellites", 10, 1, &[6], Num(8.0)),
        case(GNS, "navigation.gnss.satellites", 10, 2, &[6], Num(12.0)),
        case(GGA, "navigation.gnss.horizontalDilution", 10, 1, &[7], Num(0.9)),
        case(GNS, "navigation.gnss.horizontalDilution", 10, 2, &[7], Num(0.9)),
        case(GSA, "navigation.gnss.positionDilution", 10, 1, &[14], Num(2.1)),
        case(GGA, "navigation.gnss.antennaAltitude", 10, 1, &[8], Num(545.4)),
        case(GNS, "navigation.gnss.antennaAltitude", 10, 2, &[8], Num(545.4)),
        case(GGA, "navigation.gnss.geoidalSeparation", 10, 1, &[10], Num(46.9)),
        case(GNS, "navigation.gnss.geoidalSeparation", 10, 2, &[9], Num(46.9)),
        case(GNS, "navigation.gnss.differentialAge", 10, 1, &[10], Num(2.5)),
        case(GNS, "navigation.gnss.differentialReference", 10, 1, &[11], Num(120.0)),
        // Heading, turn and rudder.
        case(THS, "navigation.headingTrue", 2, 1, &[0], Num(338.0 * DEG)),
        case(HDT, "navigation.headingTrue", 2, 2, &[0], Num(274.07 * DEG)),
        case(VHW, "navigation.headingTrue", 2, 3, &[0], Num(54.7 * DEG)),
        case(HDM, "navigation.headingMagnetic", 2, 1, &[0], Num(98.3 * DEG)),
        // The compass reads 98.3 and deviates 1.2 east.
        case(HDG, "navigation.headingMagnetic", 2, 2, &[0], Num(99.5 * DEG)),
        case(VHW, "navigation.headingMagnetic", 2, 3, &[2], Num(34.4 * DEG)),
        case(HDG, "navigation.magneticDeviation", 2, 1, &[1], Num(1.2 * DEG)),
        // Degrees per minute.
        case(ROT, "navigation.rateOfTurn", 2, 1, &[0], Num(-11.2 * DEG / 60.0)),
        case(RSA, "steering.rudderAngle", 2, 1, &[0], Num(-5.0 * DEG)),
        // Speed through the water and the log.
        case(VHW, "navigation.speedThroughWater", 2, 1, &[4, 6], Num(5.5 * KN)),
        case(VLW, "navigation.log", 30, 1, &[0], Num(123.4 * 1852.0)),
        case(VLW, "navigation.trip.log", 30, 1, &[2], Num(5.6 * 1852.0)),
        // Depth.
        case(DPT, "environment.depth.belowTransducer", 5, 1, &[0], Num(10.5)),
        case(DBT, "environment.depth.belowTransducer", 5, 2, &[0, 2, 4], Num(10.5)),
        case(DBK, "environment.depth.belowKeel", 5, 1, &[0, 2, 4], Num(10.5)),
        case(DBS, "environment.depth.belowSurface", 5, 1, &[0, 2, 4], Num(10.5)),
        // Wind.
        case(MWV_R, "environment.wind.angleApparent", 2, 1, &[0], Num(45.0 * DEG)),
        case(VWR, "environment.wind.angleApparent", 2, 2, &[0], Num(75.0 * DEG)),
        case(MWV_R, "environment.wind.speedApparent", 2, 1, &[2], Num(12.5 * KN)),
        case(VWR, "environment.wind.speedApparent", 2, 2, &[2, 4, 6], Num(12.5 * KN)),
        case(MWV_T, "environment.wind.angleTrueWater", 2, 1, &[0], Num(120.0 * DEG)),
        case(VWT, "environment.wind.angleTrueWater", 2, 2, &[0], Num(75.0 * DEG)),
        case(MWV_T, "environment.wind.speedTrue", 2, 1, &[2], Num(10.0 * KN)),
        case(VWT, "environment.wind.speedTrue", 2, 2, &[2, 4, 6], Num(1.0 * KN)),
        case(MWD, "environment.wind.directionTrue", 2, 1, &[0], Num(270.0 * DEG)),
        case(MDA, "environment.wind.directionTrue", 2, 2, &[12], Num(270.0 * DEG)),
        case(MWD, "environment.wind.directionMagnetic", 2, 1, &[2], Num(262.5 * DEG)),
        case(MDA, "environment.wind.directionMagnetic", 2, 2, &[14], Num(265.0 * DEG)),
        case(MWD, "environment.wind.speedTrue", 2, 3, &[4, 6], Num(12.5 * KN)),
        case(MDA, "environment.wind.speedTrue", 2, 4, &[16, 18], Num(12.0 * KN)),
        // Water, air and pressure.
        case(MTW, "environment.water.temperature", 60, 1, &[0], Num(18.5 + ZERO_C)),
        case(MDA, "environment.water.temperature", 60, 2, &[6], Num(18.2 + ZERO_C)),
        case(MTA, "environment.outside.temperature", 60, 1, &[0], Num(21.5 + ZERO_C)),
        case(MDA, "environment.outside.temperature", 60, 2, &[4], Num(21.5 + ZERO_C)),
        // Inches of mercury.
        case(MDA, "environment.outside.pressure", 60, 1, &[0, 2], Num(29.92 * 3386.389)),
        case(MDA, "environment.outside.relativeHumidity", 60, 1, &[8], Num(0.65)),
        case(MDA, "environment.outside.dewPointTemperature", 60, 1, &[10], Num(14.3 + ZERO_C)),
    ]
}

// --- Helpers --------------------------------------------------------------------------------------

fn sentence(body: &str) -> Sentence {
    parse(&format!("${body}*{:02X}", checksum(body)))
        .unwrap_or_else(|error| panic!("{body} does not parse: {error:?}"))
}

/// The entries of a body that arrived on `gps1`.
fn entries_of(body: &str) -> Vec<Entry> {
    entries(&sentence(body), &Origin::new("gps1"))
}

/// The body with the given fields (counted from 0 after the address) replaced.
fn with_fields(body: &str, fields: &[usize], text: &str) -> String {
    let mut parts: Vec<&str> = body.split(',').collect();
    for &field in fields {
        parts[field + 1] = text;
    }
    parts.join(",")
}

/// The distinct example bodies of the table.
fn bodies() -> BTreeSet<&'static str> {
    cases().iter().map(|case| case.body).collect()
}

/// What the table says an example body gives.
fn wants(body: &str) -> Vec<(&'static str, Want)> {
    cases()
        .iter()
        .filter(|case| case.body == body)
        .map(|case| (case.path, case.want))
        .collect()
}

/// "No valid data" on every row of a sentence type.
fn all_no_data(sentence: &str) -> Vec<(&'static str, Want)> {
    cases()
        .iter()
        .filter(|case| case.sentence() == sentence)
        .map(|case| (case.path, NoData))
        .collect()
}

/// `wants` with "no valid data" for the position and the altitude, which are one fix.
fn without_fix(mut wants: Vec<(&'static str, Want)>) -> Vec<(&'static str, Want)> {
    for (path, want) in &mut wants {
        if [POSITION, ALTITUDE].contains(path) {
            *want = NoData;
        }
    }
    wants
}

fn close(actual: f64, expected: f64) -> bool {
    (actual - expected).abs() <= 1e-9 * expected.abs().max(1.0)
}

fn agrees(report: &Report, want: Want) -> bool {
    match (report, want) {
        (Report::NoValidData, NoData) => true,
        (Report::Value { value, quality }, want) if *quality == Quality::Good => {
            match (value, want) {
                (Value::Number(number), Num(expected)) => close(*number, expected),
                (Value::Position(p), Pos(latitude, longitude)) => {
                    close(p.latitude_degrees(), latitude) && close(p.longitude_degrees(), longitude)
                }
                _ => false,
            }
        }
        _ => false,
    }
}

/// Asserts that a body gives exactly these entries, in any order.
fn assert_entries(body: &str, mut expected: Vec<(&str, Want)>) {
    let mut actual = entries_of(body);
    actual.sort_by(|a, b| a.key.cmp(&b.key));
    expected.sort_by_key(|(path, _)| *path);
    let paths = |entries: &[Entry]| -> Vec<String> {
        let text = |entry: &Entry| entry.key.path.as_str().to_owned();
        entries.iter().map(text).collect()
    };
    let expected_paths: Vec<&str> = expected.iter().map(|(path, _)| *path).collect();
    assert_eq!(paths(&actual), expected_paths, "the paths of {body}");
    for (entry, (path, want)) in actual.iter().zip(expected) {
        assert!(
            agrees(&entry.report, want),
            "{body}, {path}: got {:?}, expected {want:?}",
            entry.report
        );
    }
}

/// A store built from `store_config`, with its clock.
struct Rig {
    clock: ManualClock,
    store: Store,
}

impl Rig {
    fn new(origins: &[&str]) -> Self {
        let origins: Vec<Origin> = origins.iter().map(|name| Origin::new(name)).collect();
        Self {
            clock: ManualClock::new(),
            store: Store::new(store_config(&origins)),
        }
    }

    /// Applies a sentence now.
    fn receive(&mut self, origin: &str, body: &str) {
        for entry in entries(&sentence(body), &Origin::new(origin)) {
            self.store
                .apply(self.clock.now(), &entry.key, &entry.source, entry.report);
        }
    }

    /// Moves the clock to a time, ticks and returns the snapshot.
    fn tick_at(&mut self, millis: u64) -> Arc<Snapshot> {
        self.clock.set(Monotonic::from_millis(millis));
        self.store.tick(self.clock.now());
        self.store.cell().load()
    }
}

fn own(path: &str) -> Key {
    Key::own(path).expect("a valid path")
}

/// The source whose position is selected after these sentences arrived, in this order, at one time.
fn selected(origins: &[&str], arrivals: &[(&str, &str)]) -> Option<String> {
    let mut rig = Rig::new(origins);
    for (origin, body) in arrivals {
        rig.receive(origin, body);
    }
    let snapshot = rig.tick_at(0);
    assert_eq!(
        snapshot.sources(&own(POSITION), Monotonic::ZERO).len(),
        arrivals.len(),
        "every source is kept as a reading, selected or not: {arrivals:?}"
    );
    let source = snapshot.selected(&own(POSITION));
    source.map(|source| source.as_str().to_owned())
}

// --- The table ------------------------------------------------------------------------------------

// Criterion 1.
#[test]
fn the_table_is_well_formed() {
    assert!(!ROWS.is_empty(), "the table has rows");
    let mut seen = BTreeSet::new();
    let mut by_path: BTreeMap<&str, Vec<&Row>> = BTreeMap::new();
    for row in ROWS {
        assert!(Key::own(row.path).is_ok(), "not a path: {row:?}");
        assert!(!row.timeout.is_zero(), "no timeout: {row:?}");
        assert!(!row.field.is_empty(), "no field: {row:?}");
        assert!(
            seen.insert((row.sentence, row.field, row.path)),
            "twice in the table: {row:?}"
        );
        // A supported type may reject an empty sentence, but it is never `Unsupported`.
        let body = format!("GP{},", row.sentence);
        let parsed = parse(&format!("${body}*{:02X}", checksum(&body)));
        assert!(
            row.sentence.len() == 3 && !matches!(parsed, Ok(Sentence::Unsupported(_))),
            "not a supported sentence: {row:?}"
        );
        by_path.entry(row.path).or_default().push(row);
    }
    for (path, rows) in by_path {
        let mut ranks: Vec<usize> = rows.iter().map(|row| usize::from(row.rank)).collect();
        ranks.sort_unstable();
        let expected: Vec<usize> = (1..=rows.len()).collect();
        assert_eq!(ranks, expected, "the ranks of {path}");
        assert!(
            rows.iter().all(|row| row.timeout == rows[0].timeout),
            "the rows of {path} do not have one timeout"
        );
    }
}

// Criterion 12: a row without a case, or a case without a row, fails here.
#[test]
fn every_row_is_covered_by_a_test_case() {
    let mut rows: Vec<_> = ROWS
        .iter()
        .map(|row| (row.sentence, row.path, row.timeout, row.rank))
        .collect();
    let mut expected: Vec<_> = cases()
        .iter()
        .map(|case| {
            let timeout = Duration::from_secs(case.timeout);
            (case.sentence(), case.path, timeout, case.rank)
        })
        .collect();
    rows.sort_unstable();
    expected.sort_unstable();
    assert_eq!(rows, expected);
}

// --- Entries --------------------------------------------------------------------------------------

// Criterion 2.
#[test]
fn every_row_fills_its_path_from_an_example_sentence() {
    for body in bodies() {
        assert_entries(body, wants(body));
    }
}

// Criterion 3. The values are left in the void sentences, so a leak would show.
#[test]
fn a_void_sentence_gives_no_valid_data_on_every_row() {
    for body in [
        with_fields(RMC, &[1], "V"),
        with_fields(VTG, &[8], "N"),
        with_fields(GLL, &[5], "V"),
        with_fields(GNS, &[5], "N"),
        with_fields(GNS, &[5], ""),
        // Not a defined mode.
        with_fields(GNS, &[5], "X"),
        with_fields(THS, &[1], "V"),
        with_fields(ROT, &[1], "V"),
        // A void MWV that names no reference voids all four of its rows (criterion 19 for the others).
        with_fields(MWV_T, &[1, 4], ""),
        with_fields(with_fields(MWV_T, &[1], "X").as_str(), &[4], "V"),
    ] {
        assert_entries(&body, all_no_data(&body[2..5]));
    }
}

// Criterion 4.
#[test]
fn a_mode_that_is_not_live_gives_no_valid_data() {
    let rmc = format!("{RMC},A");
    // The example, the example with a mode, the mode's field and the live letters. An empty mode is
    // the sentence of an older device; a THS has no mode of a differential or a precise fix.
    for (example, body, mode, live) in [
        (GLL, GLL, 6, "ADFPR"),
        (RMC, rmc.as_str(), 11, "ADFPR"),
        (VTG, VTG, 8, "ADFPR"),
        (THS, THS, 1, "A"),
    ] {
        for letter in ('A'..='Z').map(String::from) {
            let edited = with_fields(body, &[mode], &letter);
            if live.contains(&letter) {
                assert_entries(&edited, wants(example));
            } else {
                assert_entries(&edited, all_no_data(&body[2..5]));
            }
        }
    }
    for (body, mode) in [(GLL, 6), (VTG, 8)] {
        assert_entries(&with_fields(body, &[mode], ""), wants(body));
    }
    assert_entries(&with_fields(THS, &[1], ""), all_no_data("THS"));
}

// Criterion 5.
#[test]
fn a_gns_with_several_modes() {
    let gns = |modes| with_fields(GNS, &[5], modes);
    for modes in ["AN", "DA", "NA", "NNR", "FP"] {
        assert_entries(&gns(modes), wants(GNS));
    }
    // One system that is simulated, estimated, manual or undefined voids the position and the altitude.
    for modes in ["AS", "EN", "SA", "AE", "MA", "AX", "NM", "ANNS"] {
        assert_entries(&gns(modes), without_fix(wants(GNS)));
    }
    // No system says its data is good: the sentence is void, so every row is.
    for modes in ["NN", "NX"] {
        assert_entries(&gns(modes), all_no_data("GNS"));
    }
}

// Criterion 6, for each row of the table.
#[test]
fn an_absent_field_gives_no_entry() {
    for case in cases() {
        let mut others = wants(case.body);
        others.retain(|(path, _)| *path != case.path);
        if case.path == "navigation.magneticDeviation" {
            // The heading of a compass that sends no deviation is taken as it is (criterion 17).
            for (path, want) in &mut others {
                if *path == "navigation.headingMagnetic" {
                    *want = Num(98.3 * DEG);
                }
            }
        }
        assert_entries(&with_fields(case.body, case.fields, ""), others);
    }
}

// Criterion 7.
#[test]
fn the_wind_reference_picks_the_paths() {
    let mwv = |reference| with_fields(MWV_R, &[1], reference);
    let (angle, speed) = (Num(45.0 * DEG), Num(12.5 * KN));
    assert_entries(
        &mwv("R"),
        vec![
            ("environment.wind.angleApparent", angle),
            ("environment.wind.speedApparent", speed),
        ],
    );
    assert_entries(
        &mwv("T"),
        vec![
            ("environment.wind.angleTrueWater", angle),
            ("environment.wind.speedTrue", speed),
        ],
    );
    assert_entries(&mwv(""), vec![]);
}

// Criterion 8.
#[test]
fn the_source_and_the_key_of_an_entry() {
    for (connection, body, source) in [
        ("gps1", RMC, "nmea0183:gps1:GPRMC"),
        ("gps2", GNS, "nmea0183:gps2:GNGNS"),
        ("a:b", MDA, "nmea0183:a:b:WIMDA"),
    ] {
        let found = entries(&sentence(body), &Origin::new(connection));
        assert_eq!(found.len(), wants(body).len(), "{body}");
        for entry in found {
            assert_eq!(entry.source, SourceId::new(source));
            let path = entry.key.path.as_str();
            assert_eq!(entry.key, own(path), "the own vessel");
            assert!(wants(body).iter().any(|(expected, _)| *expected == path));
        }
    }
    for body in WITHOUT_ROWS {
        assert_eq!(entries_of(body), [], "{body}");
    }
}

// Criterion 13.
#[test]
fn a_gga_quality_that_is_not_live_gives_no_valid_position() {
    for quality in ["1", "2", "4", "5"] {
        assert_entries(&with_fields(GGA, &[5], quality), wants(GGA));
    }
    for quality in ["0", "6", "7", "8", "3", "9", "255", ""] {
        assert_entries(&with_fields(GGA, &[5], quality), without_fix(wants(GGA)));
    }
}

// Criterion 15.
#[test]
fn a_wind_angle_has_one_range_whatever_the_sentence() {
    for (reference, relative, path) in [
        ("R", VWR, "environment.wind.angleApparent"),
        ("T", VWT, "environment.wind.angleTrueWater"),
    ] {
        let angle = |body: &str| {
            let found = entries_of(body);
            let entry = found.iter().find(|entry| entry.key == own(path));
            entry.unwrap_or_else(|| panic!("no angle: {body}")).report
        };
        for (sent, expected) in [
            ("0.0", 0.0),
            ("90.0", 90.0),
            ("180.0", 180.0),
            ("180.5", -179.5),
            ("315.0", -45.0),
            ("359.0", -1.0),
        ] {
            let report = angle(&with_fields(
                &with_fields(MWV_R, &[1], reference),
                &[0],
                sent,
            ));
            assert!(agrees(&report, Num(expected * DEG)), "{sent}: {report:?}");
        }
        let port = with_fields(&with_fields(relative, &[0], "45.0"), &[1], "L");
        assert!(agrees(&angle(&port), Num(-45.0 * DEG)), "{port}");
    }
}

// Criterion 16. A receiver that lost its fix sends empty fields.
#[test]
fn an_empty_position_that_is_not_live_gives_no_valid_data() {
    for (body, position, mode, letter) in [
        (GGA, [1, 2, 3, 4], 5, "0"),
        (GGA, [1, 2, 3, 4], 5, "6"),
        (GLL, [0, 1, 2, 3], 6, "E"),
        (GNS, [1, 2, 3, 4], 5, "EN"),
    ] {
        let edited = with_fields(&with_fields(body, &position, ""), &[mode], letter);
        assert_entries(&edited, without_fix(wants(body)));
    }
}

// Criterion 17. The first field of an HDG is the compass reading, not yet the magnetic heading.
#[test]
fn an_hdg_heading_is_corrected_for_deviation() {
    for (fields, expected) in [
        ("98.3,10.0,E,12.6,W", 108.3),
        ("98.3,10.0,W,12.6,W", 88.3),
        ("98.3,,,12.6,W", 98.3),
        // Across north, both ways, and exactly north.
        ("355.0,10.0,E,,", 5.0),
        ("5.0,10.0,W,,", 355.0),
        ("350.0,10.0,E,,", 0.0),
    ] {
        let found = entries_of(&format!("HCHDG,{fields}"));
        let key = own("navigation.headingMagnetic");
        let entry = found.iter().find(|entry| entry.key == key);
        let report = entry.expect("a heading").report;
        assert!(agrees(&report, Num(expected * DEG)), "{fields}: {report:?}");
    }
}

// Criterion 18.
#[test]
fn a_gsa_without_a_fix_gives_no_valid_dilution() {
    for fix in ["2", "3"] {
        assert_entries(&with_fields(GSA, &[1], fix), wants(GSA));
    }
    for fix in ["1", ""] {
        assert_entries(&with_fields(GSA, &[1], fix), all_no_data("GSA"));
    }
}

// Criterion 19. A void MWV speaks only of its own reference.
#[test]
fn a_void_wind_voids_only_its_reference() {
    for (body, paths) in [
        (
            MWV_R,
            [
                "environment.wind.angleApparent",
                "environment.wind.speedApparent",
            ],
        ),
        (
            MWV_T,
            [
                "environment.wind.angleTrueWater",
                "environment.wind.speedTrue",
            ],
        ),
    ] {
        let void = with_fields(body, &[4], "V");
        assert_entries(&void, paths.map(|path| (path, NoData)).to_vec());
    }
}

// Criterion 19, in the store: an instrument without boat speed sends a void true wind every time.
#[test]
fn a_void_true_wind_does_not_blink_the_apparent_wind() {
    let path = own("environment.wind.angleApparent");
    let void_true = with_fields(MWV_T, &[0, 2, 4], "");
    let void_true = with_fields(&void_true, &[4], "V");
    let mut rig = Rig::new(&["gps1"]);
    for millis in (0..5000).step_by(500) {
        rig.clock.set(Monotonic::from_millis(millis));
        rig.receive(
            "gps1",
            if millis % 1000 == 0 {
                MWV_R
            } else {
                &void_true
            },
        );
        let snapshot = rig.tick_at(millis);
        let now = Monotonic::from_millis(millis);
        assert!(snapshot.get(&path, now).is_some(), "at {millis} ms");
    }
    // A void apparent wind still fails it at once.
    rig.receive("gps1", &with_fields(MWV_R, &[4], "V"));
    let snapshot = rig.tick_at(5000);
    assert!(snapshot.get(&path, Monotonic::from_millis(5000)).is_none());
}

// Criterion 20.
#[test]
fn an_invalid_rudder_gives_no_valid_data() {
    for body in [
        with_fields(RSA, &[1], "V"),
        with_fields(RSA, &[1], ""),
        with_fields(with_fields(RSA, &[0], "").as_str(), &[1], "V"),
    ] {
        assert_entries(&body, all_no_data("RSA"));
    }
    // The other rudder's status is not this one's.
    assert_entries(&with_fields(RSA, &[3], "V"), wants(RSA));
    // No sensor at all is an absent field.
    assert_entries(&with_fields(RSA, &[0, 1], ""), vec![]);
}

// Criterion 11.
proptest! {
    #[test]
    fn no_sentence_makes_entries_panic(
        body in prop::sample::select(
            bodies().into_iter().chain(WITHOUT_ROWS).collect::<Vec<_>>()
        ),
        // One field in five is blanked: more would mostly give sentences that do not parse.
        blanked in prop::collection::vec(prop::bool::weighted(0.2), 24),
    ) {
        let has_rows = !WITHOUT_ROWS.contains(&body);
        prop_assert_eq!(!entries_of(body).is_empty(), has_rows, "{} as it is", body);

        let count = body.split(',').count() - 1;
        let fields: Vec<usize> = (0..count).filter(|&field| blanked[field]).collect();
        let edited = with_fields(body, &fields, "");
        // A value without its unit is an error of the parser, not a sentence.
        if let Ok(parsed) = parse(&format!("${edited}*{:02X}", checksum(&edited))) {
            for entry in entries(&parsed, &Origin::new("gps1")) {
                let path = entry.key.path.as_str();
                prop_assert!(
                    ROWS.iter().any(|row| row.sentence == &body[2..5] && row.path == path),
                    "{} gave {}, which is not in its rows", edited, path
                );
            }
        }
    }
}

// --- With the store -------------------------------------------------------------------------------

// Criterion 10. The timeouts are seen through a store: fresh at the timeout, stale just after it.
#[test]
fn the_store_config_has_the_timeouts_of_the_table() {
    let mut timeouts: BTreeMap<&str, u64> = cases()
        .iter()
        .map(|case| (case.path, case.timeout))
        .collect();
    assert_eq!(timeouts[POSITION], 5);
    assert_eq!(timeouts["environment.wind.angleApparent"], 2);
    assert_eq!(timeouts["environment.water.temperature"], 60);
    // A path with no row has the default of the store.
    timeouts.insert("environment.inside.temperature", 5);

    let mut rig = Rig::new(&["gps1"]);
    let source = SourceId::new("any");
    for path in timeouts.keys() {
        let report = Report::good(Value::Number(1.0));
        rig.store
            .apply(Monotonic::ZERO, &own(path), &source, report);
    }
    let snapshot = rig.tick_at(0);
    for (path, seconds) in timeouts {
        let freshness = |millis| {
            let sources = snapshot.sources(&own(path), Monotonic::from_millis(millis));
            let reading = sources[0].reading.as_ref().expect("a reading");
            reading.freshness
        };
        assert_eq!(freshness(seconds * 1000), Freshness::Fresh, "{path}");
        assert_eq!(freshness(seconds * 1000 + 1), Freshness::Stale, "{path}");
    }
}

// Criterion 9.
#[test]
fn two_sentences_for_one_quantity_fail_over_in_the_store() {
    // 49 degrees 16.45 minutes north, 123 degrees 11.12 minutes west.
    let gll = "GPGLL,4916.450,N,12311.120,W,123519,A,A";
    let gll_fix = Pos(49.0 + 16.45 / 60.0, -(123.0 + 11.12 / 60.0));
    let mut rig = Rig::new(&["gps1"]);
    // Both every second; the RMC is silent after 3 s and back at 12 s. It is stale after 8 s, and has
    // been back for the failback time (5 s) at 17 s.
    for millis in (0..=20_000).step_by(100) {
        rig.clock.set(Monotonic::from_millis(millis));
        if millis % 1000 == 0 {
            rig.receive("gps1", gll);
            if millis <= 3000 || millis >= 12_000 {
                rig.receive("gps1", RMC);
            }
        }
        let snapshot = rig.tick_at(millis);
        let now = Monotonic::from_millis(millis);
        let (source, fix) = if millis <= 8000 || millis >= 17_000 {
            ("nmea0183:gps1:GPRMC", FIX)
        } else {
            ("nmea0183:gps1:GPGLL", gll_fix)
        };
        let reading = snapshot.get(&own(POSITION), now);
        let reading = reading.unwrap_or_else(|| panic!("no position at {millis} ms"));
        assert_eq!(reading.source, SourceId::new(source), "at {millis} ms");
        assert!(agrees(&Report::good(reading.value), fix), "at {millis} ms");
        assert_eq!(reading.freshness, Freshness::Fresh, "at {millis} ms");
        assert_eq!(snapshot.sources(&own(POSITION), now).len(), 2);
    }
}

// Criterion 14.
#[test]
fn any_talker_is_selected_by_the_rank_of_its_type() {
    let gprmc = RMC;
    let gnrmc = RMC.replacen("GP", "GN", 1);
    let iirmc = RMC.replacen("GP", "II", 1);
    let (gnrmc, iirmc) = (gnrmc.as_str(), iirmc.as_str());
    let source = |name: &str| Some(format!("nmea0183:{name}"));
    let both = ["gps1", "gps2"];

    // Any talker.
    assert_eq!(selected(&both, &[("gps1", gprmc)]), source("gps1:GPRMC"));
    assert_eq!(selected(&both, &[("gps1", gnrmc)]), source("gps1:GNRMC"));
    assert_eq!(selected(&both, &[("gps2", iirmc)]), source("gps2:IIRMC"));

    // The rank of the type, not the order of arrival, whoever the talker is.
    let arrivals = [("gps1", GLL), ("gps1", iirmc), ("gps1", GNS), ("gps1", GGA)];
    assert_eq!(selected(&both, &arrivals[..1]), source("gps1:GPGLL"));
    assert_eq!(selected(&both, &arrivals[..2]), source("gps1:IIRMC"));
    assert_eq!(selected(&both, &arrivals[..3]), source("gps1:GNGNS"));
    assert_eq!(selected(&both, &arrivals), source("gps1:GPGGA"));

    // Two talkers of one type: the first to arrive.
    let arrivals = [("gps1", gnrmc), ("gps1", gprmc)];
    assert_eq!(selected(&both, &arrivals), source("gps1:GNRMC"));
    let arrivals = [("gps1", gprmc), ("gps1", gnrmc)];
    assert_eq!(selected(&both, &arrivals), source("gps1:GPRMC"));

    // One rank on two connections: the connection given first, whatever arrives first.
    let arrivals = [("gps2", gprmc), ("gps1", gnrmc)];
    assert_eq!(selected(&both, &arrivals), source("gps1:GNRMC"));
    let reversed = ["gps2", "gps1"];
    assert_eq!(selected(&reversed, &arrivals), source("gps2:GPRMC"));

    // The rank comes before the connection: all of rank 1, then all of rank 2.
    let arrivals = [("gps1", GNS), ("gps1", gprmc), ("gps2", GGA)];
    assert_eq!(selected(&both, &arrivals), source("gps2:GPGGA"));

    // A connection that was not given is kept (`selected` checks it) and never selected.
    assert_eq!(selected(&["gps1"], &[("gps2", GGA)]), None);
    let arrivals = [("gps2", GGA), ("gps1", GLL)];
    assert_eq!(selected(&["gps1"], &arrivals), source("gps1:GPGLL"));

    // A name that starts another name, or has a `:`, is not mistaken for it.
    for (given, other) in [("gps", "gps1"), ("gps1", "gps"), ("a", "a:b"), ("a:b", "a")] {
        assert_eq!(selected(&[given], &[(other, GGA)]), None, "{given}");
        let arrivals = [(other, GGA), (given, GLL)];
        let expected = source(&format!("{given}:GPGLL"));
        assert_eq!(selected(&[given], &arrivals), expected);
        let arrivals = [(other, GGA), (given, GGA)];
        let expected = source(&format!("{given}:GPGGA"));
        assert_eq!(selected(&[given, other], &arrivals), expected);
    }
}
