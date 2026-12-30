//! SPEC-0215, criteria 1, 2, 4 and 5.

use super::*;

const DEG: f64 = std::f64::consts::PI / 180.0;
const KN: f64 = 1852.0 / 3600.0;

fn line(body: &str) -> Result<Sentence, ParseError> {
    let sum = body.bytes().fold(0, |sum, byte| sum ^ byte);
    parse(&format!("${body}*{sum:02X}"))
}

fn read(datagram: &str) -> SeaTalk {
    match line(&format!("STALK,{datagram}")) {
        Ok(Sentence::SeaTalk(read)) => read,
        other => panic!("{datagram}: {other:?}"),
    }
}

fn near(value: Option<f64>, want: f64) {
    let value = value.expect("a value");
    assert!((value - want).abs() < 1e-9, "{value} is not {want}");
}

// Criterion 1.
#[test]
fn each_command_of_the_table() {
    // 0x0064 tenths of feet.
    near(read("00,02,00,64,00").depth, 10.0 * 0.3048);
    // The top bit is no part of the depth.
    near(read("00,02,00,64,80").depth, 10.0 * 0.3048);
    // 0x0050 halves is 40 degrees, 0x0290 is 328, which is to port.
    near(read("10,01,00,50").wind_angle, 40.0 * DEG);
    near(read("10,01,02,90").wind_angle, -32.0 * DEG);
    near(read("11,01,0C,05").wind_speed, 12.5 * KN);
    near(read("20,01,41,00").speed_through_water, 6.5 * KN);
    near(
        read("21,02,10,27,01").trip,
        f64::from(10_000 + 65_536) / 100.0 * 1852.0,
    );
    near(read("22,02,39,30,00").log, 1234.5 * 1852.0);
    let both = read("25,14,39,30,10,27,00");
    near(both.log, f64::from(12_345 + 65_536) / 10.0 * 1852.0);
    near(both.trip, 100.0 * 1852.0);
    near(read("26,04,8A,02,00,00,40").speed_through_water, 6.5 * KN);
    near(read("27,01,2C,01").water_temperature, 20.0 + 273.15);
    near(read("52,01,41,00").speed_over_ground, 6.5 * KN);
    // 2 * 90 + 5 * 2 + 1.5.
    near(read("53,E0,05").course_magnetic, 191.5 * DEG);
    let pilot = read("84,56,0A,00,00,00,FE,00,00");
    // U = 5: 1 * 90 + 10 * 2 + 1.
    near(pilot.heading_magnetic, 111.0 * DEG);
    near(pilot.rudder, -2.0 * DEG);
    let short = read("9C,C1,05,0A");
    // U = 12: 0 * 90 + 5 * 2 + 2.
    near(short.heading_magnetic, 12.0 * DEG);
    near(short.rudder, 10.0 * DEG);
    near(read("99,00,05").variation, -5.0 * DEG);
    near(read("99,00,FB").variation, 5.0 * DEG);
}

// Criterion 1: the other wrapper, and bytes of one digit.
#[test]
fn both_wrappers_are_read_alike() {
    let other = line("PSMDST,20,1,41,0").expect("read");
    assert_eq!(other, line("STALK,20,01,41,00").expect("read"));
    assert_eq!(other.sentence_type(), "ALK");
    assert_eq!(other.talker(), "ST");
}

// Criterion 2.
#[test]
fn what_is_flagged_says_nothing() {
    let defective = read("00,02,04,64,00");
    assert!(defective.depth_void);
    assert_eq!(defective.depth, None);
    assert_eq!(read("11,01,8C,05").wind_speed, None);
    assert_eq!(read("26,04,8A,02,00,00,00").speed_through_water, None);
}

// Criterion 2: a byte that is left empty.
#[test]
fn an_empty_byte_gives_no_value() {
    assert_eq!(read("20,01,,00").speed_through_water, None);
    assert_eq!(read("00,02,,64,00").depth, None);
}

// Criterion 4.
#[test]
fn other_commands_and_bad_datagrams() {
    for body in [
        "STALK,50,02,00,00,00",
        "PSMDST,86,21,01,FE",
        "GPALK,20,01,41,00",
    ] {
        assert!(matches!(line(body), Ok(Sentence::Unsupported(_))), "{body}");
    }
    for body in [
        "STALK",
        "STALK,20",
        "STALK,20,01,41",
        "STALK,20,01,41,00,00",
        "STALK,20,02,41,00,00",
        "STALK,20,01,4G,00",
        "STALK,20,01,041,00",
        "STALK,,01,41,00",
        "STALK,20,01,+1,00",
    ] {
        assert!(line(body).is_err(), "{body}");
    }
    // Half degrees beyond a full circle.
    assert!(line("STALK,10,01,02,D0").is_err());
}

// Criterion 5: every command with every attribute and a few fillings.
#[test]
fn any_datagram_is_read_or_refused() {
    for command in 0..=255_u8 {
        for attribute in 0..=255_u8 {
            for fill in ["00", "FF", "7F"] {
                let data = vec![fill; usize::from(attribute & 0x0F) + 1].join(",");
                let _ = line(&format!("STALK,{command:02X},{attribute:02X},{data}"));
            }
        }
    }
}

// Criterion 1: a heading with no half degrees.
#[test]
fn a_whole_heading() {
    // U = 1: 1 * 90 + 5 * 2.
    near(read("9C,11,05,00").heading_magnetic, 100.0 * DEG);
}

// Criterion 4: every byte of the longest datagram is read.
#[test]
fn the_last_byte_of_the_longest_datagram() {
    let longest = |last: &str| format!("STALK,50,0F{},{last}", ",00".repeat(15));
    assert!(matches!(line(&longest("00")), Ok(Sentence::Unsupported(_))));
    assert!(line(&longest("4G")).is_err());
}

// Criterion 1: the trip of 25 has four bits above its two bytes.
#[test]
fn a_long_trip_beside_the_log() {
    near(
        read("25,04,00,00,10,27,01").trip,
        f64::from(10_000 + 65_536) / 100.0 * 1852.0,
    );
}
