//! SPEC-0181, criteria 1, 2, 5, 6 and 9: what a receiver says about itself.

use std::time::Duration;

use engine_api::{Content, Record, SatelliteSystem, SkyReport, Statement, Value};

use super::{origin, sentence};
use crate::receive::{Received, Sentences};

fn statements(lines: &mut Sentences, body: &str) -> Vec<Statement> {
    match lines.receive(Duration::ZERO, sentence(body).as_bytes()) {
        Ok(received) => received.into_statements(&engine_api::SourceId::new("gps1")),
        other => panic!("{body}: {other:?}"),
    }
}

fn records(said: &[Statement]) -> Vec<Record> {
    said.iter()
        .filter_map(|s| match &s.content {
            Content::Record(record) => Some((**record).clone()),
            _ => None,
        })
        .collect()
}

fn error(body: &str) -> Vec<f64> {
    let said = statements(&mut Sentences::new(origin()), body);
    said.iter()
        .filter_map(|s| match &s.content {
            Content::Value {
                path,
                value: Value::Number(v),
                ..
            } if path.as_str() == "navigation.gnss.positionError" => Some(*v),
            _ => None,
        })
        .collect()
}

#[test]
fn the_position_error_of_a_gst_and_a_pgrme() {
    assert_eq!(error("GPGST,123519,1.0,2,1,0,3.0,4.0,9.0"), [5.0]);
    assert_eq!(error("PGRME,15.0,M,22.0,M,25.0,M"), [15.0]);
    let mut lines = Sentences::new(origin());
    let one = lines.receive(
        Duration::ZERO,
        sentence("GPGST,123519,1.0,2,1,0,3.0,,9.0").as_bytes(),
    );
    assert!(one.is_err(), "{one:?}");
}

#[test]
fn a_gsv_of_several_sentences_is_one_set() {
    let mut lines = Sentences::new(origin());
    let first = lines.receive(
        Duration::ZERO,
        sentence("GPGSV,2,1,05,01,40,083,46,02,17,308,41,12,07,344,39,14,22,228,45").as_bytes(),
    );
    assert_eq!(first, Ok(Received::Waiting));
    let said = statements(&mut lines, "GPGSV,2,2,05,40,05,120,");
    let Some(Record::Sky(SkyReport::InView { set, satellites })) = records(&said).pop() else {
        panic!("{said:?}");
    };
    assert_eq!(set, "GP");
    assert_eq!(satellites.len(), 5);
    assert_eq!(satellites[0].number, 1);
    assert_eq!(satellites[0].system, Some(SatelliteSystem::Gps));
    assert_eq!(satellites[0].snr_db, Some(46.0));
    assert_eq!(satellites[4].system, Some(SatelliteSystem::Sbas));
    assert_eq!(satellites[4].snr_db, None);
}

#[test]
fn a_gsa_names_the_satellites_used() {
    let said = statements(
        &mut Sentences::new(origin()),
        "GNGSA,A,3,70,71,,,,,,,,,,,1.8,1.0,1.5,2",
    );
    assert_eq!(
        records(&said),
        [Record::Sky(SkyReport::Used {
            system: Some(SatelliteSystem::Glonass),
            numbers: vec![70, 71],
        })]
    );
}

#[test]
fn a_txt_is_its_words() {
    let said = statements(&mut Sentences::new(origin()), "GPTXT,01,01,02,ANTSTATUS=OK");
    assert_eq!(
        records(&said),
        [Record::ReceiverText("ANTSTATUS=OK".to_owned())]
    );
}

// Criterion 5.
#[test]
fn a_lost_sentence_gives_no_half_list() {
    let mut lines = Sentences::new(origin());
    for body in [
        "GPGSV,3,1,09,01,40,083,46,02,17,308,41,12,07,344,39,14,22,228,45",
        "GPGSV,3,3,09,40,05,120,30",
    ] {
        let said = lines.receive(Duration::ZERO, sentence(body).as_bytes());
        let records = said.map(|r| records(&r.into_statements(&engine_api::SourceId::new("gps1"))));
        assert!(!matches!(&records, Ok(r) if !r.is_empty()), "{records:?}");
    }
}

// Without a system identifier the talker says whose numbers they are, and for `GN` their range.
#[test]
fn a_gsa_without_a_system_identifier() {
    let used = |body: &str| records(&statements(&mut Sentences::new(origin()), body));
    let of = |system, numbers: &[u16]| {
        Record::Sky(SkyReport::Used {
            system: Some(system),
            numbers: numbers.to_vec(),
        })
    };
    assert_eq!(
        used("GAGSA,A,3,05,09,,,,,,,,,,,1.8,1.0,1.5"),
        [of(SatelliteSystem::Galileo, &[5, 9])]
    );
    assert_eq!(
        used("GNGSA,A,3,70,71,,,,,,,,,,,1.8,1.0,1.5"),
        [of(SatelliteSystem::Glonass, &[70, 71])]
    );
    assert_eq!(
        used("GNGSA,A,3,03,40,70,,,,,,,,,,1.8,1.0,1.5"),
        [
            of(SatelliteSystem::Gps, &[3, 40]),
            of(SatelliteSystem::Glonass, &[70])
        ]
    );
}
