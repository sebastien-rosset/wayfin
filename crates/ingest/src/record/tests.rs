//! Tests for SPEC-0095, criteria 2 to 4.

use std::time::Duration;

use proptest::prelude::*;

use super::*;
use crate::n2k::candump::{CandumpLine, parse_candump};
use crate::n2k::fast::{Limits, split};
use crate::n2k::gateway::Direction;
use crate::n2k::pgn::is_fast;
use crate::n2k::stream::{GatewayFormat, GatewayReader};
use crate::n2k::{CanId, Message};
use crate::nmea0183::tag;

const AT: Duration = Duration::from_millis(1_700_000_000_250);

fn messages(format: GatewayFormat, lines: &[String]) -> Vec<Message> {
    let mut reader = GatewayReader::new(format, Limits::default(), is_fast);
    lines
        .iter()
        .filter_map(|line| reader.line(Duration::ZERO, line.as_bytes()))
        .map(|mut message| {
            message.time = None;
            message
        })
        .collect()
}

fn actisense(address: u32, pgn: u32, data: &[u8]) -> String {
    let hex: String = data.iter().map(|b| format!("{b:02X}")).collect();
    format!("A000001.000 {address:05X} {pgn:05X} {hex}")
}

#[test]
fn a_yacht_devices_frame_is_written_as_it_came() {
    let mut recorder = Candump::new(GatewayFormat::YachtDevicesRaw, None);
    let lines = recorder
        .lines(
            AT,
            "mast",
            b"00:00:01.000 R 09F80203 01 FC 10 27 00 00 FF FF",
        )
        .expect("a frame");
    assert_eq!(
        lines,
        ["(1700000000.250000) mast 09F80203#01FC10270000FFFF"]
    );
}

#[test]
fn a_transmitted_frame_is_marked() {
    let mut recorder = Candump::new(GatewayFormat::YachtDevicesRaw, None);
    let lines = recorder
        .lines(AT, "mast", b"00:00:01.000 T 09F80203 01 FC")
        .expect("a frame");
    assert!(lines[0].ends_with("#01FC T"), "{}", lines[0]);
    let Ok(CandumpLine::Frame(frame)) = parse_candump(&lines[0]) else {
        panic!("{}", lines[0]);
    };
    assert_eq!(frame.direction, Direction::Transmitted);
}

#[test]
fn a_candump_line_takes_the_connection_as_its_interface() {
    let mut recorder = Candump::new(GatewayFormat::Candump, Some("can1".to_owned()));
    let other = recorder.lines(AT, "bus", b"(1.000000) can0 09F80203#01FC");
    assert_eq!(other, Ok(Vec::new()));
    let lines = recorder
        .lines(AT, "bus", b"(1.000000) can1 09F80203#01FC")
        .expect("a frame");
    assert_eq!(lines, ["(1700000000.250000) bus 09F80203#01FC"]);
}

#[test]
fn whole_messages_are_split_into_fast_packets_and_read_back() {
    let data: Vec<u8> = (0..43).collect();
    // Priority 3, everyone, source 5: a fast packet and a single frame.
    let lines = [
        actisense(0x05FF3, 129029, &data),
        actisense(0x05FF3, 129029, &data),
        actisense(0x05FF2, 129026, &[1, 2, 3, 4, 5, 6, 7, 8]),
    ];
    let mut recorder = Candump::new(GatewayFormat::ActisenseAscii, None);
    let written: Vec<String> = lines
        .iter()
        .flat_map(|line| recorder.lines(AT, "gw", line.as_bytes()).expect("frames"))
        .collect();
    assert_eq!(written.len(), 7 + 7 + 1);
    assert_eq!(
        messages(GatewayFormat::Candump, &written),
        messages(GatewayFormat::ActisenseAscii, &lines)
    );
}

#[test]
fn an_ikonvert_message_is_split_and_read_back() {
    // Ten bytes, 0 to 9.
    let line = "!PDGY,129029,3,5,255,1.0,AAECAwQFBgcICQ==".to_owned();
    let mut recorder = Candump::new(GatewayFormat::Ikonvert, None);
    let written = recorder.lines(AT, "gw", line.as_bytes()).expect("frames");
    assert_eq!(written.len(), 2);
    assert_eq!(
        messages(GatewayFormat::Candump, &written),
        messages(GatewayFormat::Ikonvert, &[line])
    );
}

#[test]
fn the_sequence_of_fast_packets_counts_to_seven_and_starts_again() {
    let line = actisense(0x05FF3, 129029, &[0; 10]);
    let mut recorder = Candump::new(GatewayFormat::ActisenseAscii, None);
    let first: Vec<String> = (0..10)
        .map(|_| {
            let lines = recorder.lines(AT, "gw", line.as_bytes()).expect("frames");
            lines[0].split_once('#').expect("data").1[..2].to_owned()
        })
        .collect();
    assert_eq!(
        first,
        ["00", "20", "40", "60", "80", "A0", "C0", "E0", "00", "20"]
    );
}

#[test]
fn no_frames_carry_an_empty_or_too_long_fast_packet() {
    let mut message = Message {
        pgn: 129029,
        priority: 3,
        source: 5,
        destination: None,
        time: None,
        data: Vec::new(),
    };
    assert_eq!(split(&message, is_fast, 0), None);
    message.data = vec![0; 224];
    assert_eq!(split(&message, is_fast, 0), None);
    message.data = vec![0; 223];
    assert_eq!(split(&message, is_fast, 0).map(|f| f.len()), Some(32));
}

#[test]
fn a_binary_ngt1_frame_is_split_and_read_back() {
    // Received, priority 3, PGN 129029, to every device from 5, a time, ten bytes and the checksum.
    let mut frame = vec![0x93, 21, 3, 0x05, 0xF8, 0x01, 255, 5, 0, 0, 0, 0, 10];
    frame.extend(0..10);
    let sum = frame.iter().fold(0u8, |sum, b| sum.wrapping_add(*b));
    frame.push(0u8.wrapping_sub(sum));
    let mut recorder = Candump::new(GatewayFormat::ActisenseBinary, None);
    let written = recorder.lines(AT, "gw", &frame).expect("frames");
    assert_eq!(written.len(), 2);
    let read = messages(GatewayFormat::Candump, &written);
    assert_eq!(read.len(), 1);
    assert_eq!(read[0].pgn, 129029);
    assert_eq!(read[0].source, 5);
    assert_eq!(read[0].data, (0..10).collect::<Vec<u8>>());
}

#[test]
fn a_message_too_long_for_its_group_is_counted_as_unrecorded() {
    let mut recorder = Candump::new(GatewayFormat::ActisenseAscii, None);
    // A single-frame group with more than 8 bytes cannot be read back.
    let line = actisense(0x05FF2, 129026, &[0; 12]);
    assert_eq!(recorder.lines(AT, "gw", line.as_bytes()), Err(Unrecorded));
}

#[test]
fn a_line_that_is_no_frame_writes_nothing() {
    let mut recorder = Candump::new(GatewayFormat::YachtDevicesRaw, None);
    assert_eq!(recorder.lines(AT, "gw", b"rubbish"), Ok(Vec::new()));
    assert_eq!(recorder.lines(AT, "gw", &[0xff, 0xfe]), Ok(Vec::new()));
}

#[test]
fn a_sentence_is_written_after_a_tag_block_with_time_and_connection() {
    let sentence = b"$GPGLL,4807.038,N,01131.000,E,123519,A*00";
    let written = tagged(AT, "gps", None, sentence);
    assert!(written.ends_with(sentence), "bad checksums are kept");
    let text = std::str::from_utf8(&written).expect("text");
    let split = tag::split(text).expect("a tag block");
    let block = split.tag.expect("a block").expect("a good block");
    assert_eq!(block.source.as_deref(), Some("gps"));
    assert_eq!(
        block.time,
        Some(tag::TagTime::Milliseconds(1_700_000_000_250))
    );
}

#[test]
fn a_line_with_a_tag_block_gets_no_second_one() {
    let line = b"\\s:other,c:1*00\\$GPGLL,A*00";
    assert_eq!(tagged(AT, "gps", None, line), line);
}

proptest! {
    #[test]
    fn any_line_is_taken_without_panic(line in proptest::collection::vec(any::<u8>(), 0..600)) {
        for format in [
            GatewayFormat::YachtDevicesRaw,
            GatewayFormat::ActisenseAscii,
            GatewayFormat::Ikonvert,
            GatewayFormat::Candump,
            GatewayFormat::ActisenseBinary,
        ] {
            let _ = Candump::new(format, None).lines(AT, "x", &line);
        }
        prop_assert!(tagged(AT, "x", None, &line).ends_with(&line));
    }

    #[test]
    fn any_message_that_is_written_reads_back(
        data in proptest::collection::vec(any::<u8>(), 1..224),
        source in 0u8..252,
    ) {
        let address = u32::from(source) << 12 | 0x0FF3;
        let line = actisense(address, 129029, &data);
        let mut recorder = Candump::new(GatewayFormat::ActisenseAscii, None);
        let written = recorder.lines(AT, "gw", line.as_bytes()).expect("frames");
        let read = messages(GatewayFormat::Candump, &written);
        prop_assert_eq!(read.len(), 1);
        prop_assert_eq!(&read[0].data, &data);
        prop_assert_eq!(read[0].source, source);
        let _ = CanId::new(0);
    }
}

// SPEC-0107 criterion 6.
#[test]
fn a_raw_binary_frame_is_written_as_it_is_and_a_sent_one_is_not() {
    let frame = |command: u8| {
        let mut bytes = vec![command, 8, 0, 0, 0x09, 0x1A, 0xF1, 0x19, 0xAB, 0xCD];
        let sum = bytes.iter().fold(0u8, |sum, b| sum.wrapping_add(*b));
        bytes.push(sum.wrapping_neg());
        bytes
    };
    let mut recorder = Candump::new(GatewayFormat::ActisenseBinary, None);
    assert_eq!(
        recorder.lines(AT, "gw", &frame(0x95)),
        Ok(vec!["(1700000000.250000) gw 19F11A09#ABCD".to_owned()])
    );
    assert_eq!(recorder.lines(AT, "gw", &frame(0x96)), Ok(Vec::new()));
}

// SPEC-0156, criteria 1, 5 and 11.

const HOUR: i64 = 3_600_000;

#[test]
fn the_time_of_a_candump_line_is_moved() {
    let line = b"(1700000000.000250) gps 09F80102#0102 T";
    assert_eq!(
        retimed(line, HOUR).expect("moved"),
        b"(1700003600.000250) gps 09F80102#0102 T"
    );
}

#[test]
fn the_time_of_the_recorders_tag_block_is_moved() {
    let line = tagged(AT, "gps", None, b"$GPGLL,x*00");
    assert_eq!(
        retimed(&line, HOUR).expect("moved"),
        tagged(AT + Duration::from_secs(3600), "gps", None, b"$GPGLL,x*00")
    );
}

#[test]
fn a_tag_block_of_another_form_is_left() {
    for line in [
        &b"\\s:ais,c:1700000000250,n:1*33\\$GPGLL"[..],
        b"\\c:1700000000250*5F\\$GPGLL",
        b"\\s:gps,c:1700000000250*00\\$GPGLL",
        b"$GPGLL",
    ] {
        assert_eq!(retimed(line, HOUR), None, "{line:?}");
    }
}

proptest! {
    #[test]
    fn any_bytes_are_retimed_without_a_panic(
        line in proptest::collection::vec(any::<u8>(), 0..100),
        shift in any::<i64>(),
    ) {
        let _ = retimed(&line, shift);
    }
}

// SPEC-0095, criterion 14.
#[test]
fn the_tag_block_of_a_line_with_a_sender_carries_its_address_and_is_retimed() {
    for address in ["10.0.0.7", "fe80::1"] {
        let from = Some(address.parse().expect("an address"));
        let written = tagged(AT, "wifi", from, b"$GPGLL,x*00");
        let text = std::str::from_utf8(&written).expect("text");
        let block = tag::split(text).expect("a tag block").tag;
        assert_eq!(block.expect("a block").expect("good").address, from);
        assert_eq!(
            retimed(&written, 3_600_000).expect("moved"),
            tagged(AT + Duration::from_secs(3600), "wifi", from, b"$GPGLL,x*00")
        );
    }
}

// SPEC-0107, criterion 6: a recording keeps a joined message, as a transfer of the transport protocol.
#[test]
fn a_joined_message_is_recorded_as_a_transfer_and_read_back() {
    for destination in [255, 7] {
        let data: Vec<u8> = (0..300u32).map(|n| (n % 251) as u8).collect();
        let length = u16::try_from(13 + data.len()).expect("short").to_le_bytes();
        // PGN 65240 (PF 0xFE) to everybody, or PGN 61184 (PF 0xEF) to one device.
        let (ps, pf) = if destination == 255 {
            (0xD8, 0xFE)
        } else {
            (0x00, 0xEF)
        };
        let mut frame = vec![0xD0, length[0], length[1], destination, 5, ps, pf, 6 << 2];
        frame.extend([0; 5]);
        frame.extend_from_slice(&data);
        let sum = frame.iter().fold(0u8, |sum, b| sum.wrapping_add(*b));
        frame.push(0u8.wrapping_sub(sum));
        let mut recorder = Candump::new(GatewayFormat::ActisenseBinary, None);
        let written = recorder.lines(AT, "gw", &frame).expect("frames");
        assert_eq!(written.len(), 1 + 300usize.div_ceil(7));
        let read = messages(GatewayFormat::Candump, &written);
        assert_eq!(read.len(), 1, "{destination}");
        assert_eq!(read[0].source, 5);
        assert_eq!(read[0].data, data);
        assert_eq!(
            read[0].destination,
            (destination != 255).then_some(destination)
        );
    }
}

// SPEC-0095, criterion 14: a line with a tag block of its own says its sender too.
#[test]
fn a_tag_block_of_its_own_gets_the_senders_address() {
    let from = Some("10.0.0.7".parse().expect("an address"));
    let block = |content: &str| format!("\\{content}*{:02X}\\$GPGLL,A*00", checksum(content));
    let written = tagged(AT, "wifi", from, block("s:other").as_bytes());
    assert_eq!(written, block("s:other,a:10.0.0.7").as_bytes());
    // Kept as it is: a wrong checksum, an address already, and a block that would get too long.
    let long = format!("s:{}", "x".repeat(150));
    for kept in [
        "\\s:other*00\\$GPGLL,A*00".to_owned(),
        block("a:10.0.0.9"),
        block(&long),
    ] {
        assert_eq!(tagged(AT, "wifi", from, kept.as_bytes()), kept.as_bytes());
    }
}
