//! SPEC-0168, criteria 1 to 5: the local offset of PGN 129033.

use super::*;

const PATH: &str = "environment.time.timezoneOffset";

fn offset(minutes: f64) -> Payload {
    let mut p = Payload::new(129_033);
    p.set("localOffset", minutes * 60.0);
    p
}

fn said(p: &Payload) -> Option<Report> {
    reports(p).remove(PATH)
}

fn seconds(value: f64) -> Option<Report> {
    Some(Report::good(Value::Number(value)))
}

#[test]
fn an_offset_is_seconds_ahead_of_utc() {
    for (minutes, expected) in [
        (180.0, 10_800.0),
        (-210.0, -12_600.0),
        (0.0, 0.0),
        (840.0, 50_400.0),
        (-720.0, -43_200.0),
    ] {
        assert_eq!(said(&offset(minutes)), seconds(expected), "{minutes}");
    }
    let entries = entries(&offset(180.0).message(), &Origin::new("can0"));
    let entry = entries
        .iter()
        .find(|e| e.key.path.as_str() == PATH)
        .expect("an entry");
    assert!(
        entry.source.as_str().contains("can0"),
        "{}",
        entry.source.as_str()
    );
}

#[test]
fn an_offset_that_no_zone_has_is_no_entry_and_the_time_still_is() {
    for minutes in [841.0, -721.0, 1440.0, -1440.0] {
        let mut p = offset(minutes);
        p.set("date", 19_675.0).set("time", 80_000.5);
        assert_eq!(said(&p), None, "{minutes}");
        assert!(reports(&p).contains_key("navigation.datetime"));
    }
    // "Unknown", "out of range" and "reserved".
    for sentinel in [0x7fff, 0x7ffe, 0x7ffd] {
        let mut p = Payload::new(129_033);
        p.raw("localOffset", sentinel);
        assert_eq!(said(&p), None, "{sentinel:#x}");
    }
}

#[test]
fn an_offset_needs_no_date_or_time() {
    let p = offset(60.0);
    assert!(!reports(&p).contains_key("navigation.datetime"));
    assert_eq!(said(&p), seconds(3_600.0));
}

#[test]
fn it_is_fresh_as_long_as_the_date_and_time() {
    let row = ROWS
        .iter()
        .find(|row| row.path == PATH)
        .expect("a row of the offset");
    assert_eq!((row.pgn, row.timeout), (129_033, Duration::from_secs(5)));
}

#[test]
fn the_zone_of_a_zda_is_not_offered() {
    for zone in ["00,00", "02,00", "-05,30"] {
        let body = format!("GPZDA,123519.00,23,03,2026,{zone}");
        let framed = format!("${body}*{:02X}", crate::nmea0183::checksum(&body));
        let sentence = crate::nmea0183::parse::parse(&framed).expect("a ZDA");
        let entries = crate::mapping::entries(&sentence, &Origin::new("gps"));
        assert!(!entries.is_empty());
        assert!(entries.iter().all(|e| e.key.path.as_str() != PATH));
    }
}
