//! The decoders over recorded output of real devices: the gpsd project's test logs, committed in
//! `third-party-data/gpsd/` (see its README). Every sentence with a good checksum must decode, be of
//! a type that is not decoded, or be one of the rejections listed here with its reason.

#![allow(clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;

use ingest::nmea0183::ais;
use ingest::nmea0183::message::{AisAssembler, Assembled};
use ingest::nmea0183::parse::{Sentence, Validity, parse};
use ingest::nmea0183::{tag, validate};

/// What is rejected on purpose: the sentence type, the error, how many, and why.
const REJECTED: &[(&str, &str, u64, &str)] = &[
    (
        "GSA",
        "FieldCount { found: 6 }",
        1,
        "a sentence cut off after the fix mode",
    ),
    (
        "AIS type 4",
        "OutOfRange(Year)",
        1,
        "gpsd's test case of a base station report with the year 10196",
    ),
    (
        "GGA",
        "InvalidTime",
        1,
        "a damaged line whose checksum happens to match",
    ),
    (
        "GSV",
        "FieldCount { found: 9 }",
        1,
        "a sentence cut off inside a satellite",
    ),
    (
        "RFT",
        "InvalidAddress",
        8,
        "SiRF's PSRFTXT, a vendor text with no comma after the address; no value to read",
    ),
    (
        "RMC",
        "InvalidDate",
        1,
        "a damaged date whose checksum happens to match",
    ),
    (
        "AIS type 24",
        "OutOfRange(PartNumber)",
        69,
        "a static data report has parts A and B only; these name another",
    ),
];

#[derive(Default)]
struct Tally {
    decoded: u64,
    not_decoded_types: u64,
    ais_messages: u64,
    /// RMC sentences read as carrying no data, so that a change which voids live ones shows.
    void_rmc: u64,
    rejected: BTreeMap<(String, String), (u64, String)>,
}

impl Tally {
    fn reject(&mut self, kind: &str, error: String, line: &str) {
        let entry = self
            .rejected
            .entry((kind.to_owned(), error))
            .or_insert_with(|| (0, line.to_owned()));
        entry.0 += 1;
    }
}

fn logs() -> Vec<PathBuf> {
    let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../third-party-data/gpsd/gpsd-logs/test/daemon");
    let mut logs: Vec<PathBuf> = std::fs::read_dir(&folder)
        .unwrap_or_else(|error| panic!("{}: {error}", folder.display()))
        .map(|entry| entry.expect("a readable folder").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "log"))
        .collect();
    logs.sort();
    // AIS sentences of every message type, collected by the same project.
    logs.push(folder.join("../sample.aivdm"));
    logs
}

fn run() -> Tally {
    let mut tally = Tally::default();
    for log in logs() {
        let bytes = std::fs::read(&log).expect("a readable log");
        // One receiver per log, so fragments of one never complete another's message.
        let mut ais_messages = AisAssembler::new(Default::default());
        for raw in bytes.split(|byte| *byte == b'\n') {
            // Binary protocols share some of these logs.
            let Ok(line) = std::str::from_utf8(raw) else {
                continue;
            };
            let line = line.trim_end();
            let Ok(split) = tag::split(line) else {
                continue;
            };
            let sentence = split.sentence;
            if !sentence.starts_with(['$', '!']) || validate(sentence).is_err() {
                continue;
            }
            let kind = sentence.get(3..6).unwrap_or_default();
            match parse(sentence) {
                Ok(Sentence::Unsupported(_)) => tally.not_decoded_types += 1,
                Ok(Sentence::Vdm(vdm)) => {
                    tally.decoded += 1;
                    if let Assembled::Complete(frame) = ais_messages.push(Duration::ZERO, vdm) {
                        match ais::decode(&frame.bits) {
                            Ok(_) => tally.ais_messages += 1,
                            Err(error) => {
                                let number = frame.bits.unsigned(0, 6).unwrap_or_default();
                                tally.reject(
                                    &format!("AIS type {number}"),
                                    format!("{error:?}"),
                                    sentence,
                                );
                            }
                        }
                    }
                }
                Ok(Sentence::Rmc(rmc)) => {
                    tally.decoded += 1;
                    tally.void_rmc += u64::from(matches!(rmc.status, Validity::Void));
                }
                Ok(_) => tally.decoded += 1,
                Err(error) => tally.reject(kind, format!("{error:?}"), sentence),
            }
        }
    }
    tally
}

#[test]
fn recorded_sentences_decode_or_are_rejected_for_a_known_reason() {
    let tally = run();
    let found: BTreeMap<(String, String), u64> = tally
        .rejected
        .iter()
        .map(|(key, (count, _))| (key.clone(), *count))
        .collect();
    let expected: BTreeMap<(String, String), u64> = REJECTED
        .iter()
        .map(|(kind, error, count, _)| (((*kind).to_owned(), (*error).to_owned()), *count))
        .collect();
    assert_eq!(found, expected, "first of each: {:#?}", tally.rejected);
    assert_eq!(
        (
            tally.decoded,
            tally.not_decoded_types,
            tally.ais_messages,
            tally.void_rmc
        ),
        (36_497, 2_978, 2_014, 406),
        "a change here says a sentence is now read differently: check it, then update the counts"
    );
}

#[test]
fn every_message_type_of_the_recommendation_is_decoded() {
    let mut seen = std::collections::BTreeSet::new();
    for log in logs() {
        let bytes = std::fs::read(&log).expect("a readable log");
        let mut assembler = AisAssembler::new(Default::default());
        for line in String::from_utf8_lossy(&bytes).lines() {
            let Ok(split) = tag::split(line.trim_end()) else {
                continue;
            };
            let Ok(Sentence::Vdm(vdm)) = parse(split.sentence) else {
                continue;
            };
            let Assembled::Complete(frame) = assembler.push(Duration::ZERO, vdm) else {
                continue;
            };
            if let Ok(message) = ais::decode(&frame.bits) {
                let number = frame.bits.unsigned(0, 6).unwrap_or_default();
                assert_eq!(
                    matches!(message, ais::AisMessage::Other(_)),
                    !(1..=27).contains(&number),
                    "type {number}"
                );
                seen.insert(number);
            }
        }
    }
    let missing: Vec<u64> = (1..=27).filter(|number| !seen.contains(number)).collect();
    // No recording has a type 11; it has type 4's layout and its unit tests.
    assert_eq!(missing, [11], "types no recording exercises");
}
