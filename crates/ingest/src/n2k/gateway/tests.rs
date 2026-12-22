//! Tests for SPEC-0024 criteria 13 to 16 (the three gateway line formats).
//!
//! Written before the implementation: they fail against the stubs by design.

use std::time::Duration;

use proptest::prelude::*;

use super::*;
use crate::n2k::CanId;

fn ms(h: u64, m: u64, s: u64, milli: u64) -> Duration {
    Duration::from_millis(((h * 60 + m) * 60 + s) * 1000 + milli)
}

fn cid(raw: u32) -> CanId {
    CanId::new(raw).expect("an identifier")
}

// --- criterion 13: Yacht Devices RAW ------------------------------------------------------------

fn raw(line: &str) -> RawLine {
    parse_yacht_devices_raw(line).unwrap_or_else(|e| panic!("{line:?}: {e:?}"))
}

#[test]
fn a_raw_line_of_the_manual() {
    let l = raw("17:33:21.108 T 19F51323 01 02");
    assert_eq!(l.time, ms(17, 33, 21, 108));
    assert_eq!(l.direction, Direction::Transmitted);
    assert_eq!(l.frame.id(), cid(0x19F5_1323));
    assert_eq!(l.frame.data(), &[1, 2]);
    assert_eq!(l.frame.id().pgn(), 128_275);
    assert_eq!(l.frame.id().source(), 0x23);
}

#[test]
fn a_received_raw_line_with_eight_bytes() {
    let l = raw("00:00:00.000 R 15F80103 01 02 03 04 05 06 07 FF");
    assert_eq!(l.time, Duration::ZERO);
    assert_eq!(l.direction, Direction::Received);
    assert_eq!(l.frame.id(), cid(0x15F8_0103));
    assert_eq!(l.frame.data(), &[1, 2, 3, 4, 5, 6, 7, 0xFF]);
}

#[test]
fn raw_lines_end_with_a_line_end_or_not() {
    let base = "23:59:59.999 R 0DF50301 AB";
    for end in ["", "\r\n", "\n", "\r"] {
        let l = raw(&format!("{base}{end}"));
        assert_eq!(l.time, ms(23, 59, 59, 999));
        assert_eq!(l.frame.data(), &[0xAB]);
    }
}

#[test]
fn raw_lines_take_lower_case_and_short_identifiers() {
    let l = raw("01:02:03.004 R 1f513 aB cd");
    assert_eq!(l.frame.id(), cid(0x1F513));
    assert_eq!(l.frame.data(), &[0xAB, 0xCD]);
    let l = raw("01:02:03.004 R 0 00");
    assert_eq!(l.frame.id(), cid(0));
    assert_eq!(l.frame.data(), &[0]);
    let l = raw("01:02:03.004 R 1FFFFFFF 00");
    assert_eq!(l.frame.id(), cid(0x1FFF_FFFF));
}

#[test]
fn raw_lines_that_are_not_valid_are_errors() {
    for line in [
        "",
        "17:33:21.108",
        "17:33:21.108 R",
        "17:33:21.108 R 19F51323",
        "17:33:21.108 R 19F51323 ",
        "17:33:21.108 R 19F51323 01 02 03 04 05 06 07 08 09",
        "17:33:21.108 R 19F51323 1",
        "17:33:21.108 R 19F51323 012",
        "17:33:21.108 R 19F51323 0G",
        "17:33:21.108 X 19F51323 01",
        "17:33:21.108 r 19F51323 01",
        "17:33:21.108 RR 19F51323 01",
        "17:33:21.108 R 20000000 01",
        "17:33:21.108 R 019F51323 01",
        "17:33:21.108 R 19F5132G 01",
        "17:33:21.108 R  01",
        "24:00:00.000 R 19F51323 01",
        "12:60:00.000 R 19F51323 01",
        "12:00:60.000 R 19F51323 01",
        "12:00:00 R 19F51323 01",
        "12:00:00.1 R 19F51323 01",
        "12:00:00.1234 R 19F51323 01",
        "1:00:00.000 R 19F51323 01",
        "12-00-00.000 R 19F51323 01",
        "A173321.107 23FF7 1F513 0102",
        "!PDGY,127250,1,23,255,1.0,AQI=",
        "$GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,*47",
    ] {
        assert!(parse_yacht_devices_raw(line).is_err(), "{line:?}");
    }
}

#[test]
fn raw_time_limits() {
    assert_eq!(raw("23:59:59.999 R 1 00").time, ms(23, 59, 59, 999));
    assert_eq!(raw("00:00:00.001 R 1 00").time, ms(0, 0, 0, 1));
    assert_eq!(raw("10:20:30.040 R 1 00").time, ms(10, 20, 30, 40));
    assert!(parse_yacht_devices_raw("23:59:60.000 R 1 00").is_err());
    assert!(parse_yacht_devices_raw("23:60:59.000 R 1 00").is_err());
}

#[test]
fn raw_lines_have_a_length_limit() {
    let mut line = String::from("17:33:21.108 R 19F51323 01");
    while line.len() < MAX_LINE_LEN {
        line.push(' ');
    }
    // Trailing spaces make it too long to say anything about.
    assert_eq!(
        parse_yacht_devices_raw(&format!("{line}x")),
        Err(LineError::TooLong)
    );
    assert_eq!(
        parse_yacht_devices_raw(&"x".repeat(5000)),
        Err(LineError::TooLong)
    );
}

// --- criterion 14: Actisense N2K ASCII ----------------------------------------------------------

fn ascii(line: &str) -> Message {
    parse_actisense_ascii(line).unwrap_or_else(|e| panic!("{line:?}: {e:?}"))
}

#[test]
fn an_actisense_line_of_the_knowledge_base() {
    let m = ascii("A173321.107 23FF7 1F513 012F3070002F30709F");
    assert_eq!(m.time, Some(ms(17, 33, 21, 107)));
    assert_eq!(m.source, 0x23);
    assert_eq!(m.destination, None);
    assert_eq!(m.priority, 7);
    assert_eq!(m.pgn, 0x1F513);
    assert_eq!(m.pgn, 128_275);
    assert_eq!(
        m.data,
        vec![0x01, 0x2F, 0x30, 0x70, 0x00, 0x2F, 0x30, 0x70, 0x9F]
    );
}

#[test]
fn an_addressed_actisense_line_has_its_destination() {
    let m = ascii("A000000.000 23056 0EA00 00EE00\r\n");
    assert_eq!(m.time, Some(Duration::ZERO));
    assert_eq!(m.source, 0x23);
    assert_eq!(m.destination, Some(5));
    assert_eq!(m.priority, 6);
    assert_eq!(m.pgn, 59_904);
    assert_eq!(m.data, vec![0x00, 0xEE, 0x00]);
}

#[test]
fn the_time_may_be_seconds_only() {
    let m = ascii("A235959 23FF7 1F513 0102");
    assert_eq!(m.time, Some(ms(23, 59, 59, 0)));
}

#[test]
fn the_top_bit_of_the_priority_nibble_is_ignored() {
    for (digit, expected) in [('0', 0), ('7', 7), ('8', 0), ('F', 7), ('f', 7), ('9', 1)] {
        let m = ascii(&format!("A000000.000 23FF{digit} 1F513 01"));
        assert_eq!(m.priority, expected, "{digit}");
    }
}

#[test]
fn only_the_low_18_bits_of_the_pgn_count() {
    assert_eq!(ascii("A000000.000 23FF7 7F513 01").pgn, 0x3F513);
    assert_eq!(ascii("A000000.000 23FF7 FFFFF 01").pgn, 0x3FFFF);
    assert_eq!(ascii("A000000.000 23FF7 00000 01").pgn, 0);
}

#[test]
fn the_destination_255_is_none_and_others_are_kept() {
    assert_eq!(ascii("A000000.000 23FF7 1F513 01").destination, None);
    assert_eq!(ascii("A000000.000 23007 0EA00 01").destination, Some(0));
    assert_eq!(ascii("A000000.000 23FE7 0EA00 01").destination, Some(0xFE));
}

#[test]
fn white_space_in_the_payload_and_what_follows_it() {
    let m = ascii("A173321.107 23FF7 1F513 01 2F 30");
    assert_eq!(m.data, vec![0x01, 0x2F, 0x30]);
    // Anything that is not hex ends the payload.
    assert_eq!(ascii("A173321.107 23FF7 1F513 0102,extra").data, vec![1, 2]);
    assert_eq!(ascii("A173321.107 23FF7 1F513 0102 xyz").data, vec![1, 2]);
    assert_eq!(ascii("A173321.107 23FF7 1F513 0102\r\n").data, vec![1, 2]);
    // Lower case digits.
    assert_eq!(ascii("A173321.107 23ff7 1f513 ab").data, vec![0xAB]);
}

#[test]
fn payload_limits() {
    let line = |bytes: usize| format!("A173321.107 23FF7 1F513 {}", "AB".repeat(bytes));
    assert_eq!(ascii(&line(1)).data.len(), 1);
    assert_eq!(ascii(&line(223)).data.len(), 223);
    assert_eq!(parse_actisense_ascii(&line(224)), Err(LineError::Invalid));
}

#[test]
fn actisense_lines_that_are_not_valid_are_errors() {
    for line in [
        "A",
        "A173321.107",
        "A173321.107 23FF7",
        "A173321.107 23FF7 1F513",
        "A173321.107 23FF7 1F513 ",
        "A173321.107 23FF7 1F513 012",
        "A173321.107 23FF7 1F513 0102 3",
        "A173321.107 23FF7 1F513 xyz",
        "A173321.107 23FG7 1F513 01",
        "A173321.107 23FF 1F513 01",
        "A173321.107 23FF77 1F513 01",
        "A173321.107 23FF7 1F51 01",
        "A173321.107 23FF7 1F5133 01",
        "A173321.107 23FF7 1F51G 01",
        "A243321.107 23FF7 1F513 01",
        "A176021.107 23FF7 1F513 01",
        "A173360.107 23FF7 1F513 01",
        "A1733 23FF7 1F513 01",
        "A17332107 23FF7 1F513 01",
        "A173321.1070 23FF7 1F513 01",
        "A173321. 23FF7 1F513 01",
    ] {
        assert!(parse_actisense_ascii(line).is_err(), "{line:?}");
    }
}

#[test]
fn a_line_that_does_not_start_with_a_is_not_this_format() {
    for line in [
        "",
        "B173321.107 23FF7 1F513 01",
        "17:33:21.108 R 19F51323 01",
        "!PDGY,1,1,1,1,1,AQ",
    ] {
        assert_eq!(
            parse_actisense_ascii(line),
            Err(LineError::NotThisFormat),
            "{line:?}"
        );
    }
}

#[test]
fn actisense_lines_have_a_length_limit() {
    let line = format!("A173321.107 23FF7 1F513 01{}", " ".repeat(MAX_LINE_LEN));
    assert_eq!(parse_actisense_ascii(&line), Err(LineError::TooLong));
    // Exactly the limit is not too long.
    let exact = format!(
        "{}{}",
        "A173321.107 23FF7 1F513 01",
        " ".repeat(MAX_LINE_LEN - 26)
    );
    assert_eq!(exact.len(), MAX_LINE_LEN);
    assert!(parse_actisense_ascii(&exact).is_ok());
}

// --- criterion 15: iKonvert ---------------------------------------------------------------------

fn ik(line: &str) -> Message {
    match parse_ikonvert(line).unwrap_or_else(|e| panic!("{line:?}: {e:?}")) {
        IkonvertLine::Message(m) => m,
        other => panic!("{line:?}: expected a message, got {other:?}"),
    }
}

#[test]
fn an_ikonvert_message() {
    let m = ik("!PDGY,127250,1,23,255,1234.567,AQIDBAUG");
    assert_eq!(m.pgn, 127_250);
    assert_eq!(m.priority, 1);
    assert_eq!(m.source, 23);
    assert_eq!(m.destination, None);
    assert_eq!(m.time, Some(ms(0, 20, 34, 567)));
    assert_eq!(m.data, vec![1, 2, 3, 4, 5, 6]);
}

#[test]
fn an_addressed_ikonvert_message() {
    let m = ik("!PDGY,59904,6,35,5,0.5,AO4A\r\n");
    assert_eq!(
        (m.pgn, m.priority, m.source, m.destination),
        (59_904, 6, 35, Some(5))
    );
    assert_eq!(m.time, Some(ms(0, 0, 0, 500)));
    assert_eq!(m.data, vec![0x00, 0xEE, 0x00]);
}

#[test]
fn base64_with_and_without_padding() {
    assert_eq!(ik("!PDGY,1,0,0,255,0,AQ==").data, vec![1]);
    assert_eq!(ik("!PDGY,1,0,0,255,0,AQ").data, vec![1]);
    assert_eq!(ik("!PDGY,1,0,0,255,0,AQI=").data, vec![1, 2]);
    assert_eq!(ik("!PDGY,1,0,0,255,0,AQI").data, vec![1, 2]);
    assert_eq!(ik("!PDGY,1,0,0,255,0,AQID").data, vec![1, 2, 3]);
    // Every character of the alphabet: bytes 0x00 0x10 0x83 0x10 0x51 0x87 ... of RFC 4648 (A to /).
    assert_eq!(
        ik("!PDGY,1,0,0,255,0,ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/")
            .data,
        vec![
            0x00, 0x10, 0x83, 0x10, 0x51, 0x87, 0x20, 0x92, 0x8B, 0x30, 0xD3, 0x8F, 0x41, 0x14,
            0x93, 0x51, 0x55, 0x97, 0x61, 0x96, 0x9B, 0x71, 0xD7, 0x9F, 0x82, 0x18, 0xA3, 0x92,
            0x59, 0xA7, 0xA2, 0x9A, 0xAB, 0xB2, 0xDB, 0xAF, 0xC3, 0x1C, 0xB3, 0xD3, 0x5D, 0xB7,
            0xE3, 0x9E, 0xBB, 0xF3, 0xDF, 0xBF
        ]
    );
}

#[test]
fn a_checksum_at_the_end_is_removed_and_not_checked() {
    assert_eq!(ik("!PDGY,1,0,0,255,0,AQI=*00").data, vec![1, 2]);
    assert_eq!(ik("!PDGY,1,0,0,255,0,AQI=*7F\r\n").data, vec![1, 2]);
}

#[test]
fn ikonvert_number_limits() {
    assert_eq!(ik("!PDGY,0,0,0,0,0,AQ").pgn, 0);
    assert_eq!(ik("!PDGY,262143,7,251,254,99999.999,AQ").pgn, 0x3FFFF);
    let m = ik("!PDGY,262143,7,251,254,99999.999,AQ");
    assert_eq!((m.priority, m.source, m.destination), (7, 251, Some(254)));
    assert_eq!(m.time, Some(Duration::from_millis(99_999_999)));
    assert_eq!(
        ik("!PDGY,1,0,0,255,12,AQ").time,
        Some(Duration::from_secs(12))
    );
    assert_eq!(
        ik("!PDGY,1,0,0,255,0.001,AQ").time,
        Some(Duration::from_millis(1))
    );
    assert_eq!(
        ik("!PDGY,1,0,0,255,0.05,AQ").time,
        Some(Duration::from_millis(50))
    );
}

#[test]
fn ikonvert_fields_out_of_range_are_errors() {
    // A numeric first field is a message and must be valid.
    for line in [
        "!PDGY,262144,1,23,255,1.0,AQ",
        "!PDGY,1000000,1,23,255,1.0,AQ",
        "!PDGY,127250,8,23,255,1.0,AQ",
        "!PDGY,127250,1,252,255,1.0,AQ",
        "!PDGY,127250,1,23,256,1.0,AQ",
        "!PDGY,127250,1,23,255,100000.0,AQ",
        "!PDGY,127250,1,23,255,-1.0,AQ",
        "!PDGY,127250,1,23,255,1.2345,AQ",
        "!PDGY,127250,1,23,255,abc,AQ",
        "!PDGY,127250,1,23,255,,AQ",
        "!PDGY,127250,1,23,255,1.0,",
        "!PDGY,127250,1,23,255,1.0",
        "!PDGY,127250,1,23,255,AQ",
        "!PDGY,127250,1,23,255,1.0,A!Q=",
        "!PDGY,127250,1,23,255,1.0,AQ=",
        "!PDGY,127250,1,23,255,1.0,AQ===",
        "!PDGY,127250,1,23,255,1.0,A",
        "!PDGY,127250,1,23,255,1.0,AQ,AQ",
        "!PDGY,127250,,23,255,1.0,AQ",
        "!PDGY,127250,1,2 3,255,1.0,AQ",
        "!PDGY,127250,+1,23,255,1.0,AQ",
    ] {
        assert_eq!(parse_ikonvert(line), Err(LineError::Invalid), "{line:?}");
    }
}

#[test]
fn a_first_field_that_is_not_a_number_is_not_a_message() {
    for line in [
        "!PDGY,-1,1,23,255,1.0,AQ",
        "!PDGY,,1,23,255,1.0,AQ",
        "!PDGY,12a,1,23,255,1.0,AQ",
    ] {
        assert_eq!(parse_ikonvert(line), Ok(IkonvertLine::Other), "{line:?}");
    }
}

#[test]
fn ikonvert_payload_limits() {
    let line = |bytes: usize| {
        let data = vec![0xABu8; bytes];
        let mut text = String::new();
        // 0xAB 0xAB 0xAB is "q6ur"; the rest is built from the same bytes.
        for chunk in data.chunks(3) {
            match chunk.len() {
                3 => text.push_str("q6ur"),
                2 => text.push_str("q6s="),
                _ => text.push_str("qw=="),
            }
        }
        format!("!PDGY,1,0,0,255,0,{text}")
    };
    assert_eq!(ik(&line(1)).data, vec![0xAB]);
    assert_eq!(ik(&line(2)).data, vec![0xAB; 2]);
    assert_eq!(ik(&line(3)).data, vec![0xAB; 3]);
    assert_eq!(ik(&line(223)).data, vec![0xAB; 223]);
    assert_eq!(parse_ikonvert(&line(224)), Err(LineError::Invalid));
}

#[test]
fn the_other_pdgy_sentences_are_not_errors() {
    for line in [
        "$PDGY,000000,29,12,7,12345678,12,31",
        "$PDGY,000000,,,,,,,",
        "$PDGY,ACK,N2NET_RESET",
        "$PDGY,NAK,PGN_NOT_IN_TX_LIST",
        "$PDGY,ShowRXTable,59904,60928",
        "$PDGY,N2NET_NAME,23,SOMETHING\r\n",
        "$PDGY",
        "!PDGY,ACK,whatever",
        "!PDGY",
        "!PDGY,",
    ] {
        assert_eq!(parse_ikonvert(line), Ok(IkonvertLine::Other), "{line:?}");
    }
}

#[test]
fn the_transmit_form_is_not_a_message_from_the_network() {
    // `!PDGY,<pgn>,<dst>,<data>` starts with a number and has too few fields for a message.
    assert_eq!(
        parse_ikonvert("!PDGY,127250,255,AQIDBA"),
        Err(LineError::Invalid)
    );
}

#[test]
fn a_line_that_is_not_a_pdgy_sentence_is_not_this_format() {
    for line in [
        "",
        "$GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,*47",
        "!AIVDM,1,1,,B,177KQJ5000G?tO`K>RA1wUbN0TKH,0*5C",
        "A173321.107 23FF7 1F513 01",
        "17:33:21.108 R 19F51323 01",
        "PDGY,1,2",
        "$pdgy,000000",
        " !PDGY,1,0,0,255,0,AQ",
        "$PDG",
    ] {
        assert_eq!(
            parse_ikonvert(line),
            Err(LineError::NotThisFormat),
            "{line:?}"
        );
    }
}

#[test]
fn ikonvert_lines_have_a_length_limit() {
    let line = format!("!PDGY,1,0,0,255,0,{}", "AQID".repeat(200));
    assert_eq!(parse_ikonvert(&line), Err(LineError::TooLong));
    assert_eq!(
        parse_ikonvert(&"x".repeat(MAX_LINE_LEN + 1)),
        Err(LineError::TooLong)
    );
}

#[test]
fn a_line_of_exactly_the_limit_is_not_too_long() {
    let line = "x".repeat(MAX_LINE_LEN);
    assert_eq!(parse_yacht_devices_raw(&line), Err(LineError::Invalid));
    assert_eq!(parse_actisense_ascii(&line), Err(LineError::NotThisFormat));
    assert_eq!(parse_ikonvert(&line), Err(LineError::NotThisFormat));
    let line = "x".repeat(MAX_LINE_LEN + 1);
    assert_eq!(parse_yacht_devices_raw(&line), Err(LineError::TooLong));
    assert_eq!(parse_actisense_ascii(&line), Err(LineError::TooLong));
    assert_eq!(parse_ikonvert(&line), Err(LineError::TooLong));
}

#[test]
fn each_separator_of_a_raw_time_is_checked_on_its_own() {
    for time in [
        "12-00:00.000",
        "12:00-00.000",
        "12:00:00-000",
        "12:00:00:000",
        "12 00:00.000",
    ] {
        let line = format!("{time} R 19F51323 01");
        assert_eq!(
            parse_yacht_devices_raw(&line),
            Err(LineError::Invalid),
            "{line:?}"
        );
    }
}

#[test]
fn the_digits_of_every_byte_have_their_own_place() {
    // A nibble swapped or merged with an exclusive or would still give a value; these do not.
    assert_eq!(raw("00:00:00.000 R 1 F0").frame.data(), &[0xF0]);
    assert_eq!(raw("00:00:00.000 R 1 0F").frame.data(), &[0x0F]);
    assert_eq!(raw("00:00:00.000 R 1 A5").frame.data(), &[0xA5]);
    assert_eq!(ascii("A000000.000 23FF7 1F513 5A").data, vec![0x5A]);
    assert_eq!(ascii("A000000.000 23FF7 1F513 F0").data, vec![0xF0]);
    assert_eq!(ik("!PDGY,1,0,0,255,0,+/8=").data, vec![0xFB, 0xFF]);
    assert_eq!(ik("!PDGY,1,0,0,255,0,/+8=").data, vec![0xFF, 0xEF]);
}

// --- criterion 17: no panics --------------------------------------------------------------------

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1024))]

    #[test]
    fn no_line_panics(line in "\\PC{0,600}") {
        let _ = parse_yacht_devices_raw(&line);
        let _ = parse_actisense_ascii(&line);
        let _ = parse_ikonvert(&line);
    }

    #[test]
    fn lines_that_look_like_lines_never_panic(
        line in "[ARTrt!$PDGY0-9A-Fa-f:.,*=/+ \r\n]{0,200}",
    ) {
        let _ = parse_yacht_devices_raw(&line);
        let _ = parse_actisense_ascii(&line);
        let _ = parse_ikonvert(&line);
    }

    #[test]
    fn a_frame_written_as_a_raw_line_is_read_back(
        raw_id in 0u32..=CanId::MAX,
        data in prop::collection::vec(any::<u8>(), 1..=8),
        hours in 0u64..24, minutes in 0u64..60, seconds in 0u64..60, milli in 0u64..1000,
        sent in any::<bool>(),
    ) {
        let hex: Vec<String> = data.iter().map(|b| format!("{b:02X}")).collect();
        let line = format!(
            "{hours:02}:{minutes:02}:{seconds:02}.{milli:03} {} {raw_id:08X} {}",
            if sent { 'T' } else { 'R' },
            hex.join(" ")
        );
        let l = parse_yacht_devices_raw(&line).expect("a valid line");
        prop_assert_eq!(l.time, ms(hours, minutes, seconds, milli));
        prop_assert_eq!(l.direction, if sent { Direction::Transmitted } else { Direction::Received });
        prop_assert_eq!(l.frame.id().raw(), raw_id);
        prop_assert_eq!(l.frame.data(), data.as_slice());
    }

    #[test]
    fn a_message_written_as_an_actisense_line_is_read_back(
        source in any::<u8>(),
        dest in any::<u8>(),
        priority in 0u8..8,
        pgn in 0u32..0x40000,
        data in prop::collection::vec(any::<u8>(), 1..=223),
    ) {
        let hex: String = data.iter().map(|b| format!("{b:02X}")).collect();
        let line = format!("A010203.004 {source:02X}{dest:02X}{priority:X} {pgn:05X} {hex}");
        let m = parse_actisense_ascii(&line).expect("a valid line");
        prop_assert_eq!(m.source, source);
        prop_assert_eq!(m.destination, (dest != 255).then_some(dest));
        prop_assert_eq!(m.priority, priority);
        prop_assert_eq!(m.pgn, pgn);
        prop_assert_eq!(m.data, data);
    }
}
