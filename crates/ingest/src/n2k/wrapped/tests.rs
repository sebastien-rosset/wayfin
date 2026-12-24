//! Tests for SPEC-0094 criteria 1 to 3.

use proptest::prelude::*;

use super::*;
use crate::nmea0183::checksum;

fn sentence(body: &str) -> String {
    format!("${body}*{:02X}", checksum(body))
}

#[test]
fn an_mxpgn_is_a_frame_with_its_data_in_wire_order() {
    // 129025 (position rapid), priority 2, 8 bytes, from 0x0B.
    let line = sentence("MXPGN,01F801,280B,0307A7B51F33F9E0");
    let Some(Ok(Wrapped::Frame(frame))) = parse_wrapped(&line) else {
        panic!("a frame");
    };
    assert_eq!(frame.id().raw(), 0x09F8_010B);
    assert_eq!(
        frame.data(),
        [0xE0, 0xF9, 0x33, 0x1F, 0xB5, 0xA7, 0x07, 0x03]
    );
}

#[test]
fn an_addressed_number_is_sent_to_everybody_and_a_sent_frame_says_so() {
    let line = sentence("MXPGN,00EE00,6805,0807060504030201");
    let Some(Ok(Wrapped::Frame(frame))) = parse_wrapped(&line) else {
        panic!("a frame");
    };
    assert_eq!(frame.id().raw(), 0x18EE_FF05);
    let sent = sentence("MXPGN,01F801,A80B,0307A7B51F33F9E0");
    assert_eq!(parse_wrapped(&sent), Some(Ok(Wrapped::Transmitted)));
}

#[test]
fn a_pcdin_is_a_whole_message() {
    let line = sentence("PCDIN,01F119,00000000,0F,2AAF00D1067414FF");
    let Some(Ok(Wrapped::Message(message))) = parse_wrapped(&line) else {
        panic!("a message");
    };
    assert_eq!((message.pgn, message.source), (127_257, 15));
    assert_eq!(message.data, [0x2A, 0xAF, 0, 0xD1, 6, 0x74, 0x14, 0xFF]);
    // The longest message there is, longer than an NMEA 0183 sentence.
    let line = sentence(&format!("PCDIN,01F805,00000000,24,{}", "AB".repeat(223)));
    assert!(matches!(parse_wrapped(&line), Some(Ok(Wrapped::Message(m))) if m.data.len() == 223));
}

#[test]
fn what_is_wrong_is_refused() {
    let bad_checksum = "$MXPGN,01F801,280B,0307A7B51F33F9E0*00".to_owned();
    let bodies = [
        "MXPGN,01F801,280B,0307A7B51F33F9",
        "MXPGN,01F801,200B,",
        "MXPGN,01F801,290B,0307A7B51F33F9E000",
        "MXPGN,1F801,280B,0307A7B51F33F9E0",
        "MXPGN,FFFFFF,280B,0307A7B51F33F9E0",
        "MXPGN,01F801,280B,0307A7B51F33F9EG",
        "MXPGN,01F801,280B,0307A7B51F33F9E0,1",
        "PCDIN,01F119,00000000,0F,",
        "PCDIN,01F119,00000000,0F,2AA",
        "PCDIN,01F119,00000000,0F",
        "PCDIN,01F119,00000000,100,2A",
    ];
    let long = format!("PCDIN,01F805,00000000,24,{}", "AB".repeat(224));
    for line in bodies.iter().map(|body| sentence(body)).chain([
        bad_checksum,
        sentence(&long),
        "$MXPGN,01F801".to_owned(),
    ]) {
        assert_eq!(
            parse_wrapped(&line),
            Some(Err(LineError::Invalid)),
            "{line}"
        );
    }
}

#[test]
fn other_sentences_are_not_these() {
    for line in ["$GPRMC,1", "$MXPGNX,1", "!AIVDM,1", "", "$"] {
        assert_eq!(parse_wrapped(line), None, "{line}");
    }
}

proptest! {
    #[test]
    fn no_line_panics(tail in "\\PC{0,600}", which in 0..2_usize) {
        let start = ["$MXPGN,", "$PCDIN,"][which];
        let _ = parse_wrapped(&format!("{start}{tail}"));
        let _ = parse_wrapped(&sentence(&format!("{}{tail}", &start[1..])));
    }
}
