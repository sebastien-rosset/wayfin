//! Reading the expected values, comparing fields with them and editing GRIB2 bytes.

use std::collections::{HashMap, HashSet};

use super::super::{Field, Quantity, Refusal, Skip, read};

/// The tolerance of SPEC-0219 criterion 1, in the SI unit of the value (radians for directions)
/// and in degrees for positions.
pub const TOLERANCE: f64 = 0.000_01;

/// The bytes of a test file.
pub fn file(name: &str) -> Vec<u8> {
    let path = format!("{}/tests/grib2/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read(&path).unwrap_or_else(|error| panic!("{path}: {error}"))
}

/// What ecCodes reads in one message.
pub struct Expected {
    keys: HashMap<String, String>,
    /// Latitude, longitude (0..360) and value, in the file's scan order.
    pub points: Vec<(f64, f64, Option<f64>)>,
}

impl Expected {
    fn text(&self, key: &str) -> &str {
        &self.keys[key]
    }

    fn number(&self, key: &str) -> i64 {
        self.text(key).parse().unwrap()
    }

    pub fn quantity(&self) -> Option<Quantity> {
        let code = (
            self.number("discipline"),
            self.number("parameterCategory"),
            self.number("parameterNumber"),
        );
        Some(match code {
            (0, 2, 2) => Quantity::WindEastward,
            (0, 2, 3) => Quantity::WindNorthward,
            (0, 2, 22) => Quantity::Gust,
            (0, 3, 0 | 1) => Quantity::Pressure,
            (10, 0, 3) => Quantity::WaveHeight,
            (10, 0, 10) => Quantity::PrimaryWaveDirection,
            (10, 0, 14) => Quantity::MeanWaveDirection,
            (10, 0, 11) => Quantity::PrimaryWavePeriod,
            (10, 0, 15) => Quantity::MeanWavePeriod,
            (10, 0, 34) => Quantity::PeakWavePeriod,
            (0, 6, 1 | 192) => Quantity::CloudCover,
            (0, 1, 7) => Quantity::PrecipitationRate,
            // A rate at one time, or a total over an interval.
            (0, 1, 52) if self.text("stepRange").contains('-') => Quantity::Precipitation,
            (0, 1, 52) => Quantity::PrecipitationRate,
            (0, 1, 8) => Quantity::Precipitation,
            (0, 6, 3 | 193) => Quantity::LowCloud,
            (0, 6, 4 | 194) => Quantity::MiddleCloud,
            (0, 6, 5 | 195) => Quantity::HighCloud,
            (0, 19, 0) => Quantity::Visibility,
            (0, 1, 19) => Quantity::PrecipitationType,
            (0, 1, 33 | 192) => Quantity::RainFlag,
            (0, 1, 34 | 193) => Quantity::FreezingRainFlag,
            (0, 1, 35 | 194) => Quantity::IcePelletsFlag,
            (0, 1, 36 | 195) => Quantity::SnowFlag,
            _ => return None,
        })
    }

    fn run(&self) -> i64 {
        unix(self.number("dataDate"), self.number("dataTime"))
    }
}

/// Unix seconds of a `YYYYMMDD` date and an `HHMM` time.
pub fn unix(date: i64, time: i64) -> i64 {
    let (year, month, day) = (date / 10_000, date / 100 % 100, date % 100);
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let of_era = year.rem_euclid(400);
    let of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let day_of_era = of_era * 365 + of_era / 4 - of_era / 100 + of_year;
    let days = era * 146_097 + day_of_era - 719_468;
    days * 86_400 + time / 100 * 3_600 + time % 100 * 60
}

/// The messages of `NAME.expected`.
pub fn expected(name: &str) -> Vec<Expected> {
    let text = String::from_utf8(file(&format!("{name}.expected"))).unwrap();
    let mut messages: Vec<Expected> = Vec::new();
    for line in text.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        if words[0] == "message" {
            let keys = words[1..]
                .iter()
                .map(|word| word.split_once('=').unwrap())
                .map(|(key, value)| (key.to_owned(), value.to_owned()))
                .collect();
            messages.push(Expected {
                keys,
                points: Vec::new(),
            });
        } else {
            let value = (words[2] != "missing").then(|| words[2].parse().unwrap());
            messages.last_mut().unwrap().points.push((
                words[0].parse().unwrap(),
                words[1].parse().unwrap(),
                value,
            ));
        }
    }
    messages
}

/// All fields of bytes that must be read.
pub fn fields(bytes: &[u8]) -> Vec<Field> {
    let forecast = read(bytes).expect("the file is read");
    forecast
        .fields()
        .collect::<Result<Vec<_>, _>>()
        .expect("every field is decoded")
}

/// Why bytes are refused, by `read` or by the first field that cannot be decoded.
pub fn refusal(bytes: &[u8]) -> Option<Refusal> {
    match read(bytes) {
        Err(refusal) => Some(refusal),
        Ok(forecast) => forecast.fields().find_map(Result::err),
    }
}

/// The report of what was skipped is exactly `counts`, in any order.
pub fn assert_skipped(bytes: &[u8], counts: &[(Skip, usize)]) {
    let forecast = read(bytes).expect("the file is read");
    let skipped = forecast.skipped();
    assert_eq!(skipped.len(), counts.len(), "{skipped:?}, not {counts:?}");
    for count in counts {
        assert!(skipped.contains(count), "{skipped:?}, not {counts:?}");
    }
}

/// The difference of two longitudes in degrees, in -180..180.
fn turn(a: f64, b: f64) -> f64 {
    (a - b + 180.0).rem_euclid(360.0) - 180.0
}

/// The index in `values` of the point at a position, checked against `Grid::position`.
pub fn index_at(field: &Field, latitude: f64, longitude: f64) -> usize {
    let grid = field.grid;
    let south = grid.south.degrees();
    let west = grid.west.degrees();
    let row = ((latitude - south) / grid.latitude_step.degrees()).round();
    let mut east = (longitude - west).rem_euclid(360.0);
    if east > 360.0 - TOLERANCE {
        east = 0.0;
    }
    let column = (east / grid.longitude_step.degrees()).round();
    assert!(
        row >= 0.0 && column >= 0.0,
        "({latitude}, {longitude}) is outside {grid:?}"
    );
    let (row, column) = (row as usize, column as usize);
    let position = grid
        .position(row, column)
        .unwrap_or_else(|| panic!("no point at row {row}, column {column} of {grid:?}"));
    assert!(
        (position.latitude_degrees() - latitude).abs() <= TOLERANCE
            && turn(position.longitude_degrees(), longitude).abs() <= TOLERANCE,
        "({latitude}, {longitude}) is not a point of {grid:?}: {position:?}"
    );
    row * grid.columns + column
}

/// The field holds exactly these values at these positions.
pub fn assert_points(field: &Field, points: &[(f64, f64, Option<f64>)]) {
    let grid = field.grid;
    assert!(
        grid.latitude_step.degrees() > 0.0,
        "{grid:?} goes south to north"
    );
    assert!(
        grid.longitude_step.degrees() > 0.0,
        "{grid:?} goes west to east"
    );
    assert!((-180.0..180.0).contains(&grid.west.degrees()), "{grid:?}");
    assert_eq!(grid.rows * grid.columns, points.len(), "{grid:?}");
    assert_eq!(field.values.len(), points.len());
    let direction = matches!(
        field.quantity,
        Quantity::PrimaryWaveDirection | Quantity::MeanWaveDirection
    );
    let mut seen = HashSet::new();
    for &(latitude, longitude, value) in points {
        let index = index_at(field, latitude, longitude);
        assert!(
            seen.insert(index),
            "two points at ({latitude}, {longitude})"
        );
        let got = field.values[index].map(f64::from);
        let want = value.map(|v| if direction { v.to_radians() } else { v });
        match (got, want) {
            (None, None) => {}
            (Some(got), Some(want)) => assert!(
                // Kilometres of visibility are kept as f32, which is coarser than the tolerance.
                (got - want).abs() <= TOLERANCE
                    || (field.quantity == Quantity::Visibility && got as f32 == want as f32),
                "{:?} at ({latitude}, {longitude}): {got}, not {want}",
                field.quantity
            ),
            _ => panic!(
                "{:?} at ({latitude}, {longitude}): {got:?}, not {want:?}",
                field.quantity
            ),
        }
    }
}

/// The field is the one ecCodes reads: identity, times, positions and values.
pub fn assert_field(field: &Field, expected: &Expected) {
    assert_eq!(Some(field.quantity), expected.quantity());
    assert_eq!(i64::from(field.identity.centre), expected.number("centre"));
    assert_eq!(
        i64::from(field.identity.process),
        expected.number("generatingProcessIdentifier")
    );
    assert_eq!(field.identity.run, expected.run());
    let member = expected.text("perturbationNumber");
    assert_eq!(field.identity.member, member.parse().ok());
    assert_eq!(
        field.valid,
        unix(
            expected.number("validityDate"),
            expected.number("validityTime")
        )
    );
    let start = expected
        .text("stepRange")
        .split_once('-')
        .map(|(start, _)| expected.run() + start.parse::<i64>().unwrap() * 3_600);
    assert_eq!(field.interval_start, start);
    // Most cloud cover is in percent in the file, and a part of the sky here.
    let percent = matches!(
        field.quantity,
        Quantity::CloudCover | Quantity::LowCloud | Quantity::MiddleCloud | Quantity::HighCloud
    ) && matches!(expected.number("parameterNumber"), 1 | 3 | 4 | 5);
    // Code table 4.201, as SPEC-0355 puts its codes together.
    let kind = |code: f64| match code as u8 {
        0 => 0.0,
        1 | 2 | 11 => 1.0,
        3 | 12 => 2.0,
        5 | 6 => 3.0,
        4 | 7 => 4.0,
        _ => 5.0,
    };
    let coded = field.quantity == Quantity::PrecipitationType;
    let points: Vec<_> = expected
        .points
        .iter()
        .map(|&(latitude, longitude, value)| {
            let value = value.map(|v| {
                if percent {
                    (v / 100.0).clamp(0.0, 1.0)
                } else if coded {
                    kind(v)
                } else {
                    v
                }
            });
            (latitude, longitude, value)
        })
        .collect();
    assert_points(field, &points);
}

/// `NAME.grib2` gives the fields of the messages of `NAME.expected` that have a quantity.
pub fn assert_file(name: &str) {
    let got = fields(&file(&format!("{name}.grib2")));
    let all = expected(name);
    let want: Vec<&Expected> = all.iter().filter(|m| m.quantity().is_some()).collect();
    assert_eq!(got.len(), want.len(), "{name}");
    for (field, message) in got.iter().zip(want) {
        assert_field(field, message);
    }
}

/// The messages of a file.
pub fn messages(mut bytes: &[u8]) -> Vec<Vec<u8>> {
    let mut messages = Vec::new();
    while !bytes.is_empty() {
        let length = u64::from_be_bytes(bytes[8..16].try_into().unwrap()) as usize;
        messages.push(bytes[..length].to_vec());
        bytes = &bytes[length..];
    }
    messages
}

/// Message `index` of a test file.
pub fn message(name: &str, index: usize) -> Vec<u8> {
    messages(&file(&format!("{name}.grib2")))[index].clone()
}

/// The sections of a message between section 0 and the end marker.
pub fn sections(message: &[u8]) -> Vec<Vec<u8>> {
    let mut sections = Vec::new();
    let mut at = 16;
    while at + 4 < message.len() {
        let length = u32::from_be_bytes(message[at..at + 4].try_into().unwrap()) as usize;
        sections.push(message[at..at + length].to_vec());
        at += length;
    }
    sections
}

/// The section with this number.
pub fn section(message: &[u8], number: u8) -> Vec<u8> {
    sections(message)
        .into_iter()
        .find(|s| s[4] == number)
        .unwrap()
}

/// A message of these sections, with the section lengths and the total length set from them.
pub fn assemble(discipline: u8, sections: &[Vec<u8>]) -> Vec<u8> {
    let mut body = Vec::new();
    for section in sections {
        let mut section = section.clone();
        let length = section.len() as u32;
        section[..4].copy_from_slice(&length.to_be_bytes());
        body.extend(section);
    }
    body.extend(b"7777");
    let mut message = b"GRIB\0\0".to_vec();
    message.extend([discipline, 2]);
    message.extend((16 + body.len() as u64).to_be_bytes());
    message.extend(body);
    message
}

/// Where the first section with this number starts.
pub fn offset(message: &[u8], number: u8) -> usize {
    let mut at = 16;
    while message[at + 4] != number {
        at += u32::from_be_bytes(message[at..at + 4].try_into().unwrap()) as usize;
    }
    at
}

/// The message with bytes of one section replaced; `at` counts from the section's first byte.
pub fn patch(message: &[u8], number: u8, at: usize, bytes: &[u8]) -> Vec<u8> {
    let mut message = message.to_vec();
    let start = offset(&message, number) + at;
    message[start..start + bytes.len()].copy_from_slice(bytes);
    message
}

/// A signed number as GRIB2 writes it: a sign bit and a magnitude.
pub fn signed(value: i64) -> [u8; 4] {
    let sign = if value < 0 { 0x8000_0000 } else { 0 };
    (value.unsigned_abs() as u32 | sign).to_be_bytes()
}

/// A section 3 of a regular grid; angles in microdegrees, `from` and `to` as (latitude, longitude)
/// of the first and last point.
pub fn grid_section(
    columns: u32,
    rows: u32,
    from: (i64, i64),
    to: (i64, i64),
    step: (u32, u32),
    scan: u8,
) -> Vec<u8> {
    let mut s = section(&message("lone-u", 0), 3);
    s[6..10].copy_from_slice(&columns.wrapping_mul(rows).to_be_bytes());
    s[30..34].copy_from_slice(&columns.to_be_bytes());
    s[34..38].copy_from_slice(&rows.to_be_bytes());
    s[46..50].copy_from_slice(&signed(from.0));
    s[50..54].copy_from_slice(&signed(from.1));
    s[55..59].copy_from_slice(&signed(to.0));
    s[59..63].copy_from_slice(&signed(to.1));
    s[63..67].copy_from_slice(&step.0.to_be_bytes());
    s[67..71].copy_from_slice(&step.1.to_be_bytes());
    s[71] = scan;
    s
}

/// A pressure message on the grid of `grid`, simple packed with no scaling: value `k` of the data
/// is `values[k]`. With no values the field is constant zero (0 bits a value).
pub fn pressure_on(grid: Vec<u8>, values: &[u16]) -> Vec<u8> {
    let template = message("gfs-atmos", 3);
    let points = u32::from_be_bytes(grid[6..10].try_into().unwrap());
    let mut five = vec![0, 0, 0, 0, 5];
    five.extend(points.to_be_bytes());
    five.extend([0, 0]); // template 5.0
    five.extend([0; 8]); // reference 0, binary and decimal scale 0
    five.extend([if values.is_empty() { 0 } else { 16 }, 0]);
    let six = vec![0, 0, 0, 0, 6, 255];
    let mut seven = vec![0, 0, 0, 0, 7];
    seven.extend(values.iter().flat_map(|v| v.to_be_bytes()));
    assemble(
        0,
        &[
            section(&template, 1),
            grid,
            section(&template, 4),
            five,
            six,
            seven,
        ],
    )
}
