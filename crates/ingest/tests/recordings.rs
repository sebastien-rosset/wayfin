//! The decoders over recorded output of real devices: the gpsd project's test logs, committed in
//! `third-party-data/gpsd/` (see its README). Every sentence with a good checksum must decode, be of
//! a type that is not decoded, or be one of the rejections listed here with its reason.

#![allow(clippy::expect_used, clippy::panic)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::time::Duration;

use engine_api::Target;
use engine_api::{Content, Monotonic};
use ingest::mapping::ais::Said;
use ingest::mapping::{Origin, store_config};
use ingest::nmea0183::ais;
use ingest::nmea0183::ais::application::Application;
use ingest::nmea0183::message::{AisAssembler, Assembled};
use ingest::nmea0183::parse::{Sentence, Validity, parse};
use ingest::nmea0183::{tag, validate};
use ingest::receive::{Received, Sentences};
use navcore::contract;
use navcore::store::Store;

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
        (36_682, 2_793, 2_014, 406),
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

// SPEC-0066, criterion 13.
#[test]
fn a_recording_gives_a_target_for_each_station_that_says_something_about_itself() {
    let mut all = 0;
    for log in logs() {
        let bytes = std::fs::read(&log).expect("a readable log");
        let origin = Origin::new("log");
        let mut connection = Sentences::new(origin.clone());
        let mut store = Store::new(store_config(&[origin]));
        let mut assembler = AisAssembler::new(Default::default());
        let mut expected = BTreeSet::new();
        for line in bytes.split(|byte| *byte == b'\n') {
            if let Ok(Received::Ais(source, Said::Target { mmsi, report })) =
                connection.receive(Duration::ZERO, line)
            {
                store.apply_target(Monotonic::ZERO, mmsi, &source, *report);
            }
            // The same from the decoded messages, by the number of their type.
            let Ok(Ok(split)) = std::str::from_utf8(line).map(tag::split) else {
                continue;
            };
            let Ok(Sentence::Vdm(vdm)) = parse(split.sentence) else {
                continue;
            };
            let Assembled::Complete(frame) = assembler.push(Duration::ZERO, vdm) else {
                continue;
            };
            if frame.own || ais::decode(&frame.bits).is_err() {
                continue;
            }
            let number = frame.bits.unsigned(0, 6).expect("a type");
            let mmsi = frame.bits.unsigned(8, 30).expect("an MMSI");
            let beacon = matches!(mmsi / 1_000_000, 970 | 972 | 974);
            if matches!(number, 1..=5 | 9 | 11 | 18 | 19 | 21 | 24 | 27 | 28)
                || (number == 14 && beacon)
            {
                expected.insert(u32::try_from(mmsi).expect("30 bits"));
            }
        }
        store.tick(Monotonic::ZERO);
        let snapshot = store.cell().load();
        let found: BTreeSet<u32> = snapshot.targets().map(Target::mmsi).collect();
        assert_eq!(found, expected, "{}", log.display());
        assert_eq!(store.ignored(), 0);
        all += found.len();
    }
    assert!(all > 500, "{all} targets in the recordings");
}

// SPEC-0069, criterion 15: no recording has a device that steers, and the empty sentences must not look
// like one.
#[test]
fn the_empty_course_sentences_of_the_recordings_give_no_course() {
    let mut valid: BTreeMap<String, u64> = BTreeMap::new();
    let mut void: BTreeMap<String, u64> = BTreeMap::new();
    for log in logs() {
        let bytes = std::fs::read(&log).expect("a readable log");
        for line in bytes.split(|byte| *byte == b'\n') {
            // Each sentence alone, in a store of its own.
            let origin = Origin::new("log");
            let mut connection = Sentences::new(origin.clone());
            let Ok(Received::Course(sender, statement)) = connection.receive(Duration::ZERO, line)
            else {
                continue;
            };
            let kind = statement.source.as_str()[sender.as_str().len()..].to_owned();
            let counts = if statement.says.is_some() {
                &mut valid
            } else {
                &mut void
            };
            *counts.entry(kind).or_default() += 1;
            let mut store = Store::new(store_config(&[origin]));
            store.apply_course(Monotonic::ZERO, &sender, *statement);
            store.tick(Monotonic::ZERO);
            let found = store.cell().load().received_course(Monotonic::ZERO);
            assert_eq!(found, None, "{}", String::from_utf8_lossy(line));
        }
    }
    let counts = |counts: &BTreeMap<String, u64>| -> Vec<(String, u64)> {
        counts.iter().map(|(kind, n)| (kind.clone(), *n)).collect()
    };
    let expected = |list: &[(&str, u64)]| -> Vec<(String, u64)> {
        list.iter()
            .map(|(kind, n)| ((*kind).to_owned(), *n))
            .collect()
    };
    // The 45 RMB have a status that says valid, an arrival flag and nothing else.
    assert_eq!(
        counts(&valid),
        expected(&[("AAM", 147), ("BOD", 205), ("RMB", 45)])
    );
    assert_eq!(
        counts(&void),
        expected(&[("APB", 147), ("BWC", 11), ("RMB", 197), ("XTE", 160)])
    );
}

/// SPEC-0070, criterion 10: by form (6 or 8), area and function, how many messages of the recordings
/// have a content that is read, how many stay as sent, and why.
const APPLICATIONS: &[(u8, u16, u8, u64, u64, &str)] = &[
    (6, 0, 29, 0, 2, "a number for tests"),
    (6, 1, 2, 0, 6, "a question between machines"),
    (6, 1, 12, 0, 1, "too short"),
    (6, 1, 14, 0, 1, "too short"),
    (6, 1, 16, 1, 0, ""),
    (6, 1, 18, 0, 3, "too short"),
    (6, 1, 28, 1, 0, ""),
    (6, 1, 30, 1, 0, ""),
    (6, 1, 32, 0, 2, "too short"),
    (6, 1, 40, 3, 0, ""),
    (6, 200, 3, 0, 1, "no public description"),
    (6, 200, 55, 49, 0, ""),
    (6, 232, 1, 0, 4, "no public description"),
    (6, 235, 10, 7, 0, ""),
    (6, 669, 11, 0, 1, "no public description"),
    (8, 1, 11, 10, 0, ""),
    (8, 1, 16, 0, 2, "hundreds of bits more than the message has"),
    (8, 1, 27, 2, 0, ""),
    (8, 1, 31, 19, 0, ""),
    (8, 200, 10, 51, 1, "256 bits more than the message has"),
    (8, 211, 1, 0, 4, "no public description"),
    (8, 366, 56, 0, 4, "encrypted"),
    (8, 366, 57, 0, 1, "no public description"),
    (8, 367, 33, 0, 1, "no public description"),
    (8, 415, 1, 0, 3, "no public description"),
];

/// Every binary message of the recordings.
fn binary_messages() -> Vec<ais::Binary> {
    let mut found = Vec::new();
    for log in logs() {
        let bytes = std::fs::read(&log).expect("a readable log");
        let mut messages = AisAssembler::new(Default::default());
        for raw in bytes.split(|byte| *byte == b'\n') {
            let Ok(line) = std::str::from_utf8(raw) else {
                continue;
            };
            let Ok(split) = tag::split(line.trim_end()) else {
                continue;
            };
            let Ok(Sentence::Vdm(vdm)) = parse(split.sentence) else {
                continue;
            };
            if let Assembled::Complete(frame) = messages.push(Duration::ZERO, vdm)
                && let Ok(ais::AisMessage::Binary(message)) = ais::decode(&frame.bits)
            {
                found.push(message);
            }
        }
    }
    found
}

// A station off Estonia sends zeros for what it does not measure: that is no -60 degrees.
#[test]
fn a_recorded_station_that_sends_zeros_has_no_weather() {
    let found: Vec<_> = binary_messages()
        .iter()
        .filter(|message| message.header.mmsi.0 == 2_766_080)
        .filter_map(|message| match message.content()? {
            Application::Weather(weather) => Some(weather),
            _ => None,
        })
        .collect();
    assert_eq!(found.len(), 1);
    let weather = &found[0];
    assert!(weather.position.is_some() && weather.time.day == Some(20));
    assert_eq!(weather.air_temperature, None);
    assert_eq!(weather.pressure, None);
    assert_eq!(weather.wind.speed, None);
}

#[test]
fn the_application_messages_of_the_recordings_are_read_or_listed() {
    let mut counts: BTreeMap<(u8, u16, u8), (u64, u64)> = BTreeMap::new();
    for message in binary_messages() {
        let form = if message.addressed.is_some() { 6 } else { 8 };
        let count = counts
            .entry((form, message.area_code, message.function))
            .or_default();
        match message.content() {
            Some(_) => count.0 += 1,
            None => count.1 += 1,
        }
    }
    let expected = APPLICATIONS
        .iter()
        .map(|(form, area, function, read, sent, _)| ((*form, *area, *function), (*read, *sent)))
        .collect();
    assert_eq!(counts, expected);
}

/// SPEC-0138, criterion 8: what the recordings lose to the contracts.
#[test]
fn every_value_of_the_recordings_keeps_the_contract_of_its_path() {
    let mut outside: BTreeMap<String, u64> = BTreeMap::new();
    let mut values = 0_u64;
    for log in logs() {
        let bytes = std::fs::read(&log).expect("a readable log");
        let mut connection = Sentences::new(Origin::new("log"));
        for line in bytes.split(|byte| *byte == b'\n') {
            let received = connection.receive(Duration::ZERO, line.trim_ascii_end());
            let Ok(Received::Values(said)) = received else {
                continue;
            };
            for statement in said {
                if let Content::Value { path, value, .. } = statement.content {
                    values += 1;
                    if !contract::of(path.as_str()).is_some_and(|c| c.admits(&value)) {
                        *outside.entry(path.as_str().to_owned()).or_default() += 1;
                    }
                }
            }
        }
    }
    assert_eq!(outside, BTreeMap::new());
    assert!(values > 50_000, "{values}");
}
