//! Tests for SPEC-0051, criteria 1 and 2, and SPEC-0066, criterion 10: one received line to what the
//! store is told, or a reason.

use proptest::prelude::*;

use super::*;

mod alerts;
mod datum;
mod maker;
mod radar;
mod routes;
mod sky;

use crate::mapping::source_prefixes;
use crate::mapping::statement::as_entry;
use crate::mapping::{Origin, entries};
use crate::nmea0183::checksum;
use crate::nmea0183::parse::{Sentence, parse};
use engine_api::DeviceSays;
use engine_api::Key;
use navcore::store::Store;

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

/// The public `receive`, with each statement as the entry it was made from.
fn receive(line: &[u8], origin: &Origin) -> Result<Vec<Entry>, Rejection> {
    super::receive(line, origin).map(|said| said.into_iter().map(as_entry).collect())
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
    for body in ["GPGST,123519.00,1.6,2.4,1.5,87.0,,,3.9", "HEHDT,,T"] {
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
    match gateway.receive(Duration::from_secs(1), line)? {
        Received::Values(said) => Ok(said.into_iter().map(as_entry).collect()),
        Received::Incomplete => Ok(Vec::new()),
        other => panic!("{other:?}"),
    }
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

// SPEC-0092 criterion 4.
#[test]
fn a_gateway_line_about_an_engine_gives_its_values() {
    let engine = b"17:33:21.108 R 09F20023 00 10 27 FF FF 00 FF FF";
    let entries = feed(&mut gateway(), engine).expect("entries");
    let paths: Vec<&str> = entries.iter().map(|e| e.key.path.as_str()).collect();
    assert_eq!(
        paths,
        [
            "propulsion.engine0.revolutions",
            "propulsion.engine0.drive.trimState"
        ]
    );
}

#[test]
fn a_gateway_line_that_gives_nothing_says_why() {
    let mut g = gateway();
    assert_eq!(feed(&mut g, &[0xff, 0xfe]), Err(Rejection::NotText));
    assert_eq!(feed(&mut g, b"$GPGLL,nonsense"), Err(Rejection::Invalid));
    assert_eq!(feed(&mut g, &[b'0'; 600]), Err(Rejection::Invalid));
    // PGN 126993 (heartbeat) has no row.
    let heartbeat = b"17:33:21.108 R 0DF01123 60 EA 00 FF FF FF FF FF";
    assert_eq!(feed(&mut g, heartbeat), Err(Rejection::Unsupported));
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
            let _ = gateway.receive(Duration::from_secs(1), &line);
        }
    }
}

// SPEC-0081 criterion 7.
#[test]
fn an_address_claim_gives_nothing_and_names_the_device() {
    let mut g = gateway();
    // 60928 from address 35, then a position from it.
    let claim = b"17:33:21.108 R 18EEFF23 01 00 60 22 00 8C 50 C0";
    let prefixes =
        ["35:", "35."].map(|device| format!("{}{device}", source_prefixes(&origin())[1]));
    assert_eq!(
        g.receive(Duration::from_secs(1), claim),
        Ok(Received::Withdraw(prefixes.to_vec()))
    );
    assert_eq!(feed(&mut g, claim), Ok(Vec::new()));
    let entries = feed(&mut g, RAPID.as_bytes()).expect("entries");
    let source = entries[0].source.as_str();
    assert!(source.ends_with(":nc0508c0022600001:129025"), "{source}");
}

// --- SPEC-0066: AIS sentences --------------------------------------------------------------------

/// The payload of an AIS message made of fields: each a value and its length in bits.
fn armored(fields: &[(i64, u32)]) -> String {
    let mut bits: Vec<bool> = fields
        .iter()
        .flat_map(|&(value, length)| (0..length).rev().map(move |i| value >> i & 1 == 1))
        .collect();
    while !bits.len().is_multiple_of(6) {
        bits.push(false);
    }
    bits.chunks(6)
        .map(|six| {
            six.iter()
                .fold(0u8, |value, bit| value << 1 | u8::from(*bit))
        })
        .map(|value| char::from(value + if value < 40 { 48 } else { 56 }))
        .collect()
}

/// A type 1 at this place, making 10 knots to the east, with every other field not available.
fn position_report(mmsi: i64, latitude: f64, longitude: f64) -> String {
    let raw = |degrees: f64| (degrees * 600_000.0).round() as i64;
    armored(&[
        (1, 6),
        (0, 2),
        (mmsi, 30),
        (0, 4),
        (-128, 8),
        (100, 10),
        (0, 1),
        (raw(longitude), 28),
        (raw(latitude), 27),
        (900, 12),
        (511, 9),
        (7, 6),
        (0, 25),
    ])
}

/// A type 5 with this name and nothing else, 424 bits: two sentences of 62 and 9 characters.
fn static_data(mmsi: i64, name: &str) -> String {
    let mut fields = vec![(5, 6), (0, 2), (mmsi, 30), (0, 2), (0, 30), (0, 42)];
    fields.extend((0..20).map(|i| {
        let letter = name.as_bytes().get(i).copied().unwrap_or(b'@');
        (i64::from(letter % 64), 6)
    }));
    fields.push((0, 60));
    fields.extend([(0, 60), (0, 60), (0, 12)]);
    armored(&fields)
}

/// The two sentences of a [`static_data`] payload, without their line ends.
fn two_sentences(payload: &str, sequence: u8) -> [String; 2] {
    let (first, second) = payload.split_at(60);
    [
        ais(&format!("AIVDM,2,1,{sequence},A,{first},0")),
        ais(&format!("AIVDM,2,2,{sequence},A,{second},2")),
    ]
}

fn ais(body: &str) -> String {
    format!("!{body}*{:02X}", checksum(body))
}

fn sentences() -> Sentences {
    Sentences::new(origin())
}

const SHIP: i64 = 211_000_001;

fn at(seconds: u64) -> Duration {
    Duration::from_secs(seconds)
}

fn target(received: Result<Received, Rejection>) -> (String, u32, engine_api::TargetReport) {
    match received {
        Ok(Received::Ais(source, Said::Target { mmsi, report })) => {
            (source.as_str().to_owned(), mmsi, *report)
        }
        other => panic!("no target: {other:?}"),
    }
}

#[test]
fn a_sentence_that_is_not_ais_gives_the_entries_of_receive() {
    let mut connection = sentences();
    for body in [RMC, GLL, VOID_RMC, DPT, "GPXYZ,1", "HEHDT,,T"] {
        let line = sentence(body);
        assert_eq!(
            connection.receive(at(0), line.as_bytes()),
            super::receive(line.as_bytes(), &origin()).map(Received::Values),
        );
    }
}

#[test]
fn an_ais_message_of_one_sentence_gives_a_target_report() {
    let payload = position_report(SHIP, 53.5, 9.9);
    let line = ais(&format!("AIVDM,1,1,,A,{payload},0"));
    let (source, mmsi, report) = target(sentences().receive(at(0), line.as_bytes()));
    assert_eq!(
        (source.as_str(), mmsi),
        ("nmea0183:gps1:AIVDM", 211_000_001)
    );
    let position = report.motion.expect("a motion").motion.position;
    let position = position.expect("a position");
    assert!((position.latitude_degrees() - 53.5).abs() < 1e-6);
    // The same from the own transponder.
    let line = ais(&format!("AIVDO,1,1,,A,{payload},0"));
    let received = sentences().receive(at(0), line.as_bytes());
    let source = SourceId::new("nmea0183:gps1:AIVDO");
    assert_eq!(
        received,
        Ok(Received::Ais(source, Said::OwnMmsi(211_000_001)))
    );
}

// SPEC-0069.
#[test]
fn a_course_sentence_gives_a_statement_of_its_sender() {
    let body = "GPRMB,A,0.30,R,WPT0,WPT1,4807.04,N,12217.34,W,2.5,075.0,3.2,V,A";
    for (body, valid) in [
        (body.to_owned(), true),
        (body.replace("RMB,A", "RMB,V"), false),
    ] {
        let received = sentences().receive(at(0), sentence(&body).as_bytes());
        let Ok(Received::Course(sender, statement)) = received else {
            panic!("no statement: {received:?}");
        };
        assert_eq!(sender, SourceId::new("nmea0183:gps1:GP"));
        assert_eq!(statement.says.is_some(), valid);
    }
}

// Criterion 10.
#[test]
fn a_message_of_two_sentences_is_whole_with_the_second() {
    let mut connection = sentences();
    let [first, second] = two_sentences(&static_data(SHIP, "ANNA"), 3);
    let waiting = connection.receive(at(0), first.as_bytes());
    assert_eq!(waiting, Ok(Received::Waiting));
    // Other sentences may come between.
    assert!(connection.receive(at(1), sentence(RMC).as_bytes()).is_ok());
    let (_, mmsi, report) = target(connection.receive(at(3), second.as_bytes()));
    assert_eq!(mmsi, 211_000_001);
    assert_eq!(report.name, Some(Some("ANNA".into())));
    assert_eq!(connection.incomplete(), 0);
}

// Criterion 10.
#[test]
fn a_message_that_lacks_a_sentence_gives_nothing_and_is_counted() {
    let [first, second] = two_sentences(&static_data(SHIP, "ANNA"), 3);
    let mut connection = sentences();
    // The second alone.
    let alone = connection.receive(at(0), second.as_bytes());
    assert_eq!(alone, Err(Rejection::Invalid));
    assert_eq!(connection.incomplete(), 0, "that is one more invalid line");
    // The first alone: it waits 3 s.
    assert!(connection.receive(at(0), first.as_bytes()).is_ok());
    connection.expire(at(3));
    assert_eq!(connection.incomplete(), 0);
    connection.expire(at(4));
    assert_eq!(connection.incomplete(), 1);
    // The first again and again.
    assert!(connection.receive(at(5), first.as_bytes()).is_ok());
    assert!(connection.receive(at(6), first.as_bytes()).is_ok());
    assert_eq!(connection.incomplete(), 2);
    // The first twice in a message, by its number.
    let again = second.replace("AIVDM,2,2", "AIVDM,3,2");
    let again = ais(again
        .trim_start_matches('!')
        .split('*')
        .next()
        .expect("a body"));
    let broken = connection.receive(at(7), again.as_bytes());
    assert_eq!(broken, Err(Rejection::Invalid));
    assert_eq!(connection.incomplete(), 3);
    // More messages at once than the limit.
    for sequence in 0..17 {
        let first = ais(&format!(
            "AIVDM,2,1,{},{},55,0",
            sequence % 9,
            if sequence < 9 { "A" } else { "B" }
        ));
        let _ = connection.receive(at(8), first.as_bytes());
    }
    assert!(connection.incomplete() > 3);
}

#[test]
fn a_payload_that_does_not_decode_is_invalid() {
    let mut connection = sentences();
    // A type 1 of 12 bits, and a payload with a padding of its own length.
    for body in ["AIVDM,1,1,,A,15,0", "AIVDM,1,1,,A,,0"] {
        let received = connection.receive(at(0), ais(body).as_bytes());
        assert_eq!(received, Err(Rejection::Invalid), "{body}");
    }
}

proptest! {
    #[test]
    fn a_connection_never_panics(
        lines in prop::collection::vec((near_lines(), any::<u32>()), 0..20),
    ) {
        let mut connection = sentences();
        for (line, time) in lines {
            let _ = connection.receive(Duration::from_millis(time.into()), &line);
            connection.expire(Duration::from_millis(time.into()));
        }
    }
}

// ---- the course of a device (SPEC-0085)

/// An Actisense ASCII line for `pgn` from address 0x23, with each field set to a raw number.
fn actisense(pgn: u32, len: usize, codes: &[(&str, u64)]) -> String {
    let definition = &crate::n2k::pgn::definitions(pgn)[0];
    let mut data = vec![0u8; len];
    for (id, code) in codes {
        let f = definition
            .fields
            .iter()
            .find(|f| f.id == *id)
            .unwrap_or_else(|| panic!("no field {id}"));
        for bit in 0..usize::from(f.bit_length) {
            if (code >> bit) & 1 == 1 {
                let at = usize::from(f.bit_offset) + bit;
                data[at / 8] |= 1 << (at % 8);
            }
        }
    }
    let hex: String = data.iter().map(|b| format!("{b:02X}")).collect();
    format!("A173321.107 23FF3 {pgn:05X} {hex}")
}

#[test]
fn a_gateway_names_the_destination_and_says_the_time_to_go() {
    let mut gateway = Gateway::new(origin(), GatewayFormat::ActisenseAscii);
    let mut read = |line: String| gateway.receive(Duration::from_secs(1), line.as_bytes());
    // 48 degrees north, 122 west, in units of 1e-7 degrees.
    let (latitude, longitude) = (480_000_000_u32, (-1_220_000_000_i32) as u32);
    // The list: route name "R", then waypoint 2, "Alki", at that place.
    let mut data = vec![0, 0, 1, 0, 0, 0, 0, 0, 0, 3, 1, b'R', 0xFF, 2, 0, 6, 1];
    data.extend_from_slice(b"Alki");
    data.extend_from_slice(&latitude.to_le_bytes());
    data.extend_from_slice(&longitude.to_le_bytes());
    let hex: String = data.iter().map(|b| format!("{b:02X}")).collect();
    assert_eq!(
        read(format!("A173321.107 23FF3 1F905 {hex}")),
        Err(Rejection::Unsupported)
    );
    // A fix at noon, and an arrival 100 s after it.
    assert!(
        read(actisense(
            129_029,
            43,
            &[("date", 20_000), ("time", 432_000_000), ("method", 1)],
        ))
        .is_ok()
    );
    let line = actisense(
        129_284,
        34,
        &[
            ("etaDate", 20_000),
            ("etaTime", 433_000_000),
            ("destinationWaypointNumber", 2),
            ("destinationLatitude", u64::from(latitude)),
            ("destinationLongitude", u64::from(longitude)),
        ],
    );
    let Ok(Received::Course(_, statement)) = read(line) else {
        panic!("a course");
    };
    let says = statement.says.expect("valid");
    assert_eq!(says.destination.as_deref(), Some("Alki"));
    assert_eq!(says.time_to_go.map(|(_, s)| s), Some(100.0));
}

#[test]
fn a_gateway_gives_the_course_of_its_device() {
    let mut gateway = Gateway::new(origin(), GatewayFormat::ActisenseAscii);
    let mut read = |line: String| gateway.receive(Duration::from_secs(1), line.as_bytes());
    // 100 m right of the track, in units of 0.01 m.
    let line = actisense(129_283, 8, &[("xte", 10_000)]);
    let Ok(Received::Course(sender, statement)) = read(line) else {
        panic!("a course");
    };
    assert_eq!(
        sender.as_str(),
        format!("nmea2000:{}:35", origin().as_str())
    );
    assert_eq!(
        statement.source.as_str(),
        format!("{}:129283", sender.as_str())
    );
    let says = statement.says.expect("valid");
    assert_eq!(says.cross_track_error.map(|(_, e)| e.distance), Some(100.0));
    let line = actisense(129_284, 34, &[("distanceToWaypoint", 185_200)]);
    let Ok(Received::Course(sender_again, statement)) = read(line) else {
        panic!("a course");
    };
    assert_eq!(sender_again, sender);
    let says = statement.says.expect("valid");
    assert_eq!(says.range.and_then(|(_, r)| r.distance), Some(1852.0));
    // The route and waypoint list is a plan, not what the boat does now.
    assert_eq!(
        read(actisense(129_285, 16, &[])),
        Err(Rejection::Unsupported)
    );
}

// ---- NMEA 2000 inside NMEA 0183 sentences (SPEC-0094 criterion 4)

fn wrapped(body: &str) -> String {
    format!("${body}*{:02X}", crate::nmea0183::checksum(body))
}

#[test]
fn an_nmea0183_connection_reads_the_nmea2000_it_carries() {
    let mut lines = sentences();
    for line in [
        wrapped("MXPGN,01F801,280B,0307A7B51F33F9E0"),
        format!(
            "\\s:mux*1D\\{}",
            wrapped("PCDIN,01F801,00000000,0B,E0F9331FB5A70703")
        ),
    ] {
        let received = lines.receive(Duration::from_secs(1), line.as_bytes());
        let Ok(Received::Values(said)) = received else {
            panic!("{line}: {received:?}");
        };
        let entries: Vec<Entry> = said.into_iter().map(as_entry).collect();
        assert_eq!(entries[0].key.path.as_str(), "navigation.position");
        let source = entries[0].source.as_str();
        assert!(
            source.starts_with("nmea2000:") && source.ends_with(":11:129025"),
            "{source}"
        );
    }
    // A sent frame is nothing, and a broken sentence is refused.
    let sent = wrapped("MXPGN,01F801,A80B,0307A7B51F33F9E0");
    assert_eq!(
        lines.receive(Duration::ZERO, sent.as_bytes()),
        Ok(Received::Incomplete)
    );
    assert_eq!(
        lines.receive(Duration::ZERO, b"$PCDIN,01F801*00"),
        Err(Rejection::Invalid)
    );
}

/// The messages of one device, as (PGN, payload in hexadecimal): its address claim, a position, a cross
/// track error and an AIS position report.
const TRAFFIC: [(u32, &str); 4] = [
    (60_928, "01006022008C50C0"),
    (129_025, "E0F9331FB5A70703"),
    (129_283, "0000D0070000FFFF"),
    (
        129_038,
        "0140420F00E0F9331FB5A70703FCFFFFFFFFFFFFFFFFFFFFFFFFFFFF",
    ),
];

#[test]
fn a_carried_message_gives_what_a_gateway_line_of_it_gives() {
    let mut gateway = Gateway::new(origin(), GatewayFormat::ActisenseAscii);
    let mut lines = sentences();
    for (pgn, data) in TRAFFIC {
        let line = format!("A000001.000 23FF6 {pgn:05X} {data}");
        let expected = gateway.receive(at(1), line.as_bytes());
        let carried = wrapped(&format!("PCDIN,{pgn:06X},00000000,23,{data}"));
        let got = lines.receive(at(1), carried.as_bytes());
        assert_eq!(got, expected, "{pgn}");
        assert!(
            matches!(
                got,
                Ok(Received::Withdraw(_)
                    | Received::Values(_)
                    | Received::Course(..)
                    | Received::Ais(..))
            ),
            "{pgn}: {got:?}"
        );
    }
}

#[test]
fn the_frames_of_a_fast_packet_give_its_message_once() {
    let (pgn, data) = TRAFFIC[3];
    let bytes: Vec<u8> = (0..data.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&data[i..i + 2], 16).expect("hex"))
        .collect();
    let mut frames = vec![[vec![0, 28], bytes[..6].to_vec()].concat()];
    for (number, chunk) in bytes[6..].chunks(7).enumerate() {
        let mut frame = [
            vec![u8::try_from(number + 1).expect("small")],
            chunk.to_vec(),
        ]
        .concat();
        frame.resize(8, 0xFF);
        frames.push(frame);
    }
    let mut lines = sentences();
    let mut got: Vec<_> = frames
        .iter()
        .map(|frame| {
            let reversed: String = frame.iter().rev().map(|b| format!("{b:02X}")).collect();
            let line = wrapped(&format!("MXPGN,{pgn:06X},2823,{reversed}"));
            lines.receive(at(1), line.as_bytes())
        })
        .collect();
    let last = got.pop().expect("frames");
    assert!(
        got.iter().all(|r| *r == Ok(Received::Incomplete)),
        "{got:?}"
    );
    let whole = wrapped(&format!("PCDIN,{pgn:06X},00000000,23,{data}"));
    assert_eq!(last, sentences().receive(at(1), whole.as_bytes()));
}

// SPEC-0094 Decision 2, SPEC-0169: the carried 129025 has a better rank than the GLL.
#[test]
fn the_position_carried_ranks_before_a_gll_of_the_same_connection() {
    let mut store = Store::new(crate::mapping::store_config(&[origin()]));
    let mut lines = sentences();
    let gll = sentence("GPGLL,4807.038,N,01131.000,E,123519,A,A");
    let carried = wrapped("MXPGN,01F801,280B,0307A7B51F33F9E0");
    for line in [carried, gll] {
        let Ok(Received::Values(entries)) = lines.receive(at(1), line.as_bytes()) else {
            panic!("{line}");
        };
        for statement in entries {
            store.apply_statement(Monotonic::from_millis(1000), statement);
        }
    }
    store.tick(Monotonic::from_millis(1000));
    let key = Key::own("navigation.position").expect("a path");
    let reading = store
        .cell()
        .load()
        .get(&key, Monotonic::from_millis(1000))
        .expect("a position");
    assert!(
        reading.source.as_str().starts_with("nmea2000:"),
        "{reading:?}"
    );
}

// SPEC-0111, criterion 7: an ALR with no alarm number or condition says nothing.
#[test]
fn an_alr_says_its_alarm_or_nothing() {
    let mut sentences = Sentences::new(Origin::new("gps"));
    let mut receive = |body: &str| {
        let sum = body.bytes().fold(0_u8, |sum, byte| sum ^ byte);
        let line = format!("${body}*{sum:02X}");
        sentences.receive(Duration::ZERO, line.as_bytes())
    };
    let Ok(Received::Alert(report)) = receive("IIALR,123519,051,A,A,Bilge") else {
        panic!("an alert");
    };
    assert_eq!(
        (report.device.as_str(), report.number),
        ("nmea0183:gps:II", 51)
    );
    let acknowledged = |says: &DeviceSays| {
        matches!(
            says,
            DeviceSays::Active {
                acknowledged: true,
                ..
            }
        )
    };
    assert!(acknowledged(&report.says));
    let Ok(Received::Alert(report)) = receive("IIALR,123519,051,A,V,Bilge") else {
        panic!("an alert");
    };
    assert!(!acknowledged(&report.says));
    for body in ["IIALR,123519,,A,V,Bilge", "IIALR,123519,051,,V,Bilge"] {
        assert_eq!(receive(body), Err(Rejection::NoValues), "{body}");
    }
}

// SPEC-0162, criteria 1 and 2: each record is a statement, with its subject and its source.
#[test]
fn every_kind_of_record_is_a_statement() {
    use engine_api::{Content, Context, Record, SourceId};

    let connection = SourceId::new("bus");
    let of = |received: Received| received.into_statements(&connection);
    let kinds = |line: &str| {
        let line = sentence(line);
        let received = Sentences::new(Origin::new("bus"))
            .receive(std::time::Duration::ZERO, line.as_bytes())
            .expect("read");
        of(received)
            .into_iter()
            .filter_map(|statement| match statement.content {
                Content::Record(record) => Some((statement.subject, statement.source, *record)),
                _ => None,
            })
            .collect::<Vec<_>>()
    };

    let said = kinds("IIALR,123519,051,A,V,Bilge");
    assert!(matches!(
        said.as_slice(),
        [(Context::SelfVessel, _, Record::DeviceAlert(_))]
    ));
    assert!(of(Received::Waiting).is_empty());
    assert!(of(Received::Incomplete).is_empty());
    assert!(of(Received::Withdraw(vec!["a".to_owned()])).is_empty());

    let ship = Said::Target {
        mmsi: 211_000_001,
        report: Box::default(),
    };
    let station = of(Received::Ais(connection.clone(), ship));
    let station = station.first().expect("a statement");
    let name = "urn:mrn:imo:mmsi:211000001";
    assert_eq!(station.subject, Context::Other(name.into()));
    assert!(matches!(
        &station.content,
        Content::Record(record) if matches!(**record, Record::Station { mmsi: 211_000_001, .. })
    ));
    assert!(of(Received::Ais(connection.clone(), Said::Nothing)).is_empty());
}
