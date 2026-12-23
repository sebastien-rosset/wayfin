//! Tests for SPEC-0051, criteria 1 and 2: one received line to the store's entries or a reason.

use proptest::prelude::*;

use super::*;
use crate::mapping::{Origin, entries};
use crate::nmea0183::checksum;
use crate::nmea0183::parse::{Sentence, parse};

const RMC: &str = "GPRMC,123519,A,4807.038,N,01131.000,E,022.4,084.4,230394,003.1,W";
const GLL: &str = "GPGLL,4807.038,N,01131.000,E,123519,A,A";
/// A void sentence: entries that say "no valid data", not a rejection.
const VOID_RMC: &str = "GPRMC,123519,V,,,,,,,230394,,";
const DPT: &str = "SDDPT,10.5,0.5";

fn sentence(body: &str) -> String {
    format!("${body}*{:02X}", checksum(body))
}

fn tag(content: &str) -> String {
    format!("\\{content}*{:02X}\\", checksum(content))
}

fn origin() -> Origin {
    Origin::new("gps1")
}

fn expected(body: &str) -> Vec<Entry> {
    let parsed = parse(&sentence(body)).expect("the example parses");
    let entries = entries(&parsed, &origin());
    assert!(!entries.is_empty(), "the example has rows");
    entries
}

#[test]
fn a_valid_sentence_gives_the_entries_of_its_connection() {
    for body in [RMC, GLL, VOID_RMC, DPT] {
        let got = receive(sentence(body).as_bytes(), &origin());
        assert_eq!(got, Ok(expected(body)), "{body}");
    }
    let got = receive(sentence(RMC).as_bytes(), &origin()).expect("entries");
    assert!(
        got.iter()
            .all(|e| e.source.as_str() == "nmea0183:gps1:GPRMC")
    );
}

#[test]
fn a_line_end_is_accepted() {
    let line = format!("{}\r\n", sentence(GLL));
    assert_eq!(receive(line.as_bytes(), &origin()), Ok(expected(GLL)));
}

#[test]
fn a_tag_block_good_or_bad_does_not_lose_a_good_sentence() {
    let blocks = [
        tag("c:1700000000,s:mux"),
        tag(""),
        "\\c:1700000000*00\\".to_owned(), // wrong block checksum
        "\\no-checksum\\".to_owned(),
        "\\zz*ZZ\\".to_owned(),
        "\\\\".to_owned(),
    ];
    for block in blocks {
        let line = format!("{block}{}", sentence(RMC));
        assert_eq!(
            receive(line.as_bytes(), &origin()),
            Ok(expected(RMC)),
            "{block}"
        );
    }
}

#[test]
fn bytes_that_are_not_utf8_are_not_text() {
    let mut line = sentence(RMC).into_bytes();
    line.insert(3, 0xFF);
    for bytes in [&line[..], &[0x80], &[0xC3], b"$GP\xfe\xff*00"] {
        assert_eq!(receive(bytes, &origin()), Err(Rejection::NotText));
    }
}

#[test]
fn a_broken_line_is_invalid() {
    let good = sentence(RMC);
    let wrong_checksum = format!("${RMC}*{:02X}", checksum(RMC) ^ 1);
    let cases = [
        String::new(),
        " ".to_owned(),
        "$".to_owned(),
        "*".to_owned(),
        "garbage".to_owned(),
        wrong_checksum,
        good[..good.len() - 1].to_owned(),
        format!("\\c:1700000000{good}"), // unterminated tag block
        format!("\\{}\\{good}", "a".repeat(500)), // tag block too long
        tag("c:1700000000"),             // a block and no sentence
        sentence("GPRMC,123519,A,xx,N,01131.000,E,022.4,084.4,230394,003.1,W"),
        sentence("GPRMC,1"),
        sentence("gprmc,1"),
        sentence("GPHDT,274.0é,T"),
        format!("$GPRMC,{}*00", "9".repeat(10_000)),
    ];
    for line in cases {
        assert_eq!(
            receive(line.as_bytes(), &origin()),
            Err(Rejection::Invalid),
            "{line:.80}"
        );
    }
}

#[test]
fn a_sentence_type_that_is_not_decoded_is_unsupported() {
    for body in ["GPXYZ,1,2,3", "PABCD,1,2"] {
        assert_eq!(
            receive(sentence(body).as_bytes(), &origin()),
            Err(Rejection::Unsupported),
            "{body}"
        );
    }
}

#[test]
fn a_decoded_sentence_that_fills_no_path_gives_no_values() {
    for body in ["GPZDA,123519.00,23,03,1994,00,00", "HEHDT,,T"] {
        assert_eq!(
            receive(sentence(body).as_bytes(), &origin()),
            Err(Rejection::NoValues),
            "{body}"
        );
    }
}

/// What the spec says `receive` does, from the parts that already exist.
fn reference(line: &[u8]) -> Result<Vec<Entry>, Rejection> {
    let text = std::str::from_utf8(line).map_err(|_| Rejection::NotText)?;
    let split = crate::nmea0183::tag::split(text).map_err(|_| Rejection::Invalid)?;
    let parsed = parse(split.sentence).map_err(|_| Rejection::Invalid)?;
    if matches!(parsed, Sentence::Unsupported(_)) {
        return Err(Rejection::Unsupported);
    }
    let entries = entries(&parsed, &origin());
    if entries.is_empty() {
        Err(Rejection::NoValues)
    } else {
        Ok(entries)
    }
}

/// Lines near the valid ones: example bodies with bytes changed, with or without a tag block,
/// a right or wrong checksum.
fn near_lines() -> impl Strategy<Value = Vec<u8>> {
    let body = prop::sample::select(vec![RMC, GLL, VOID_RMC, DPT, "GPXYZ,1", "HEHDT,,T"]);
    let edits = prop::collection::vec((any::<prop::sample::Index>(), any::<u8>()), 0..3);
    let block = prop::sample::select(vec!["", "\\c:1*00\\", "\\s:a*", "\\"]);
    (body, edits, block, any::<bool>()).prop_map(|(body, edits, block, fix)| {
        let mut bytes = body.as_bytes().to_vec();
        for (index, byte) in edits {
            let index = index.index(bytes.len());
            bytes[index] = byte;
        }
        let sum = bytes.iter().fold(0u8, |a, b| a ^ b) ^ u8::from(!fix);
        let mut line = block.as_bytes().to_vec();
        line.push(b'$');
        line.extend(bytes);
        line.extend(format!("*{sum:02X}").bytes());
        line
    })
}

proptest! {
    #[test]
    fn any_bytes_never_panic_and_ok_is_never_empty(
        line in prop::collection::vec(any::<u8>(), 0..700)
    ) {
        let got = receive(&line, &origin());
        if let Ok(entries) = &got {
            prop_assert!(!entries.is_empty());
        }
        prop_assert_eq!(got.is_err(), reference(&line).is_err());
    }

    #[test]
    fn a_line_gives_the_entries_of_its_sentence_or_the_reason(line in near_lines()) {
        prop_assert_eq!(receive(&line, &origin()), reference(&line));
    }
}

// --- SPEC-0065, criteria 2 and 3: the lines of a gateway -------------------------------------------

/// A 129025 from address 35: 45 degrees north, 90 degrees west.
const RAPID: &str = "17:33:21.108 R 09F80123 80 74 D2 1A 00 17 5B CA";

fn gateway() -> Gateway {
    Gateway::new(origin(), GatewayFormat::YachtDevicesRaw)
}

fn feed(gateway: &mut Gateway, line: &[u8]) -> Result<Vec<Entry>, Rejection> {
    gateway.receive(std::time::Duration::from_secs(1), line)
}

#[test]
fn a_gateway_line_gives_the_entries_of_its_message() {
    let entries = feed(&mut gateway(), RAPID.as_bytes()).expect("entries");
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].key.path.as_str(), "navigation.position");
    let source = entries[0].source.as_str();
    assert!(
        source.starts_with("nmea2000:") && source.ends_with(":35:129025"),
        "{source}"
    );

    let mut actisense = Gateway::new(origin(), GatewayFormat::ActisenseAscii);
    let line = b"A173321.107 23FF2 1F801 8074D21A00175BCA";
    assert_eq!(feed(&mut actisense, line).expect("entries").len(), 1);
}

#[test]
fn a_gateway_line_that_gives_nothing_says_why() {
    let mut g = gateway();
    assert_eq!(feed(&mut g, &[0xff, 0xfe]), Err(Rejection::NotText));
    assert_eq!(feed(&mut g, b"$GPGLL,nonsense"), Err(Rejection::Invalid));
    assert_eq!(feed(&mut g, &[b'0'; 600]), Err(Rejection::Invalid));
    // PGN 127488 (engine, rapid) has no row.
    let engine = b"17:33:21.108 R 09F20023 00 10 27 FF FF FF FF FF";
    assert_eq!(feed(&mut g, engine), Err(Rejection::Unsupported));
    // A 129025 whose fields are all unknown.
    let unknown = b"17:33:21.108 R 09F80123 FF FF FF 7F FF FF FF 7F";
    assert_eq!(feed(&mut g, unknown), Err(Rejection::NoValues));
    // A transmitted frame and the first part of a fast packet are not faults.
    let sent = b"17:33:21.108 T 09F80123 80 74 D2 1A 00 17 5B CA";
    assert_eq!(feed(&mut g, sent), Ok(Vec::new()));
    let first = b"17:33:21.108 R 0DF80523 00 2B 01 02 03 04 05 06";
    assert_eq!(feed(&mut g, first), Ok(Vec::new()));
}

proptest! {
    #[test]
    fn a_gateway_never_panics(
        lines in prop::collection::vec(prop::collection::vec(any::<u8>(), 0..80), 0..20),
        format in 0..3_usize,
    ) {
        let format = [
            GatewayFormat::YachtDevicesRaw,
            GatewayFormat::ActisenseAscii,
            GatewayFormat::Ikonvert,
        ][format];
        let mut gateway = Gateway::new(origin(), format);
        for line in lines {
            let _ = feed(&mut gateway, &line);
        }
    }
}
