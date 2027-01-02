//! Tests for SPEC-0025 criteria 9 to 14 (the reader of a gateway connection).
//!
//! Written before the implementation: they fail against the stubs by design.

use std::time::Duration;

use proptest::prelude::*;

use super::*;
use crate::n2k::fast::Limits;
use crate::stream::frame::{Framing, LineFramer};

/// PGN 129029 (GNSS position data) is a fast packet; nothing else is, in these tests.
fn only_129029(pgn: u32) -> bool {
    pgn == 129_029
}

fn reader(format: GatewayFormat) -> GatewayReader {
    GatewayReader::new(format, Limits::default(), only_129029)
}

fn at(millis: u64) -> Duration {
    Duration::from_millis(millis)
}

fn ms(h: u64, m: u64, s: u64, milli: u64) -> Duration {
    Duration::from_millis(((h * 60 + m) * 60 + s) * 1000 + milli)
}

// Identifier 0DF80523: priority 3, PGN 0x1F805 (129029), source 0x23, checked by hand.
const FIRST: &str = "10:00:00.000 R 0DF80523 40 0A 01 02 03 04 05 06";
const SECOND: &str = "10:00:00.010 R 0DF80523 41 07 08 09 0A FF FF FF";
// PGN 128275 is not a fast packet in these tests: identifier 19F51323, priority 6, source 0x23.
const SINGLE: &str = "17:33:21.108 R 19F51323 01 02";

// --- criteria 9 and 10: Yacht Devices RAW -------------------------------------------------------

#[test]
fn a_single_frame_pgn_is_a_message_at_once() {
    let mut r = reader(GatewayFormat::YachtDevicesRaw);
    let m = r.line(at(5), SINGLE.as_bytes()).expect("a message");
    assert_eq!((m.pgn, m.priority, m.source), (128_275, 6, 0x23));
    assert_eq!(m.destination, None);
    assert_eq!(m.data, vec![1, 2]);
    assert_eq!(m.time, Some(ms(17, 33, 21, 108)));
    assert_eq!(r.counters().messages, 1);
    assert_eq!(r.counters().lines, 1);
}

#[test]
fn the_frames_of_a_fast_packet_give_one_message_with_the_last_frames_time() {
    let mut r = reader(GatewayFormat::YachtDevicesRaw);
    assert_eq!(r.line(at(0), FIRST.as_bytes()), None);
    assert_eq!(r.open(), 1);
    let m = r.line(at(10), SECOND.as_bytes()).expect("a message");
    assert_eq!((m.pgn, m.priority, m.source), (129_029, 3, 0x23));
    assert_eq!(m.data, (1..=10).collect::<Vec<u8>>());
    assert_eq!(m.time, Some(ms(10, 0, 0, 10)));
    assert_eq!(r.open(), 0);
    let c = r.counters();
    assert_eq!((c.lines, c.messages), (2, 1));
}

#[test]
fn the_assemblers_clock_is_the_arrival_time_not_the_gateways() {
    // The gateway's times are 10 ms apart; the lines arrived 5 s apart: the first frame expired.
    let mut r = reader(GatewayFormat::YachtDevicesRaw);
    assert_eq!(r.line(at(0), FIRST.as_bytes()), None);
    assert_eq!(r.line(at(5_000), SECOND.as_bytes()), None);
    assert_eq!(r.assembler_counters().expired, 1);
    // And the other way: the gateway's times are hours apart, the arrivals 10 ms.
    let mut r = reader(GatewayFormat::YachtDevicesRaw);
    let late = SECOND.replace("10:00:00.010", "23:00:00.000");
    assert_eq!(r.line(at(0), FIRST.as_bytes()), None);
    assert!(r.line(at(10), late.as_bytes()).is_some());
}

#[test]
fn a_transmitted_frame_is_counted_and_gives_nothing() {
    let mut r = reader(GatewayFormat::YachtDevicesRaw);
    let sent = SINGLE.replace(" R ", " T ");
    assert_eq!(r.line(at(0), sent.as_bytes()), None);
    let c = r.counters();
    assert_eq!((c.transmitted, c.messages, c.lines), (1, 0, 1));
    // A transmitted frame of a fast packet does not start or join a message either.
    let first = FIRST.replace(" R ", " T ");
    assert_eq!(r.line(at(1), first.as_bytes()), None);
    assert_eq!(r.open(), 0);
    assert_eq!(r.counters().transmitted, 2);
}

#[test]
fn a_line_end_is_ignored() {
    let mut r = reader(GatewayFormat::YachtDevicesRaw);
    let line = format!("{SINGLE}\r\n");
    assert!(r.line(at(0), line.as_bytes()).is_some());
}

// --- criterion 12: Actisense and iKonvert -------------------------------------------------------

#[test]
fn an_actisense_line_is_a_message() {
    let mut r = reader(GatewayFormat::ActisenseAscii);
    let m = r
        .line(at(0), b"A173321.107 23FF7 1F513 012F3070002F30709F")
        .expect("a message");
    assert_eq!((m.pgn, m.source, m.priority), (128_275, 0x23, 7));
    assert_eq!(m.time, Some(ms(17, 33, 21, 107)));
    assert_eq!(r.counters().messages, 1);
}

#[test]
fn actisense_messages_do_not_go_through_the_assembler() {
    // A whole message of a fast PGN: the gateway has done the reassembly.
    let mut r = reader(GatewayFormat::ActisenseAscii);
    let m = r
        .line(at(0), b"A100000.000 23FF3 1F805 0102030405060708090A")
        .expect("a message");
    assert_eq!(m.pgn, 129_029);
    assert_eq!(m.data.len(), 10);
    assert_eq!(r.open(), 0);
}

#[test]
fn an_ikonvert_message_and_a_status_line() {
    let mut r = reader(GatewayFormat::Ikonvert);
    let m = r
        .line(at(0), b"!PDGY,127250,1,23,255,1234.567,AQIDBAUG")
        .expect("a message");
    assert_eq!((m.pgn, m.source), (127_250, 23));
    assert_eq!(r.line(at(1), b"$PDGY,000000,29,12,7,12345678,12,31"), None);
    assert_eq!(r.line(at(2), b"!PDGY,ACK,whatever"), None);
    let c = r.counters();
    assert_eq!((c.lines, c.messages, c.status), (3, 1, 2));
    assert_eq!((c.invalid, c.not_this_format), (0, 0));
}

// --- criterion 13: what is not used is counted --------------------------------------------------

#[test]
fn bytes_that_are_not_utf8_are_counted() {
    let mut r = reader(GatewayFormat::YachtDevicesRaw);
    assert_eq!(r.line(at(0), b"\xFF\xFE 12:00:00.000 R 1 00"), None);
    assert_eq!(r.line(at(0), &[0x80]), None);
    let c = r.counters();
    assert_eq!((c.lines, c.not_text), (2, 2));
}

#[test]
fn a_line_of_another_format_is_counted_as_such() {
    let mut r = reader(GatewayFormat::Ikonvert);
    assert_eq!(r.line(at(0), SINGLE.as_bytes()), None);
    let mut r2 = reader(GatewayFormat::ActisenseAscii);
    assert_eq!(r2.line(at(0), b"$GPGGA,1,2,3*00"), None);
    assert_eq!(r.counters().not_this_format, 1);
    assert_eq!(r2.counters().not_this_format, 1);
}

#[test]
fn a_line_with_a_bad_field_or_too_long_is_counted() {
    let mut r = reader(GatewayFormat::YachtDevicesRaw);
    assert_eq!(r.line(at(0), b"25:00:00.000 R 1 00"), None);
    assert_eq!(r.line(at(0), &[b'x'; 600]), None);
    let c = r.counters();
    assert_eq!((c.invalid, c.too_long, c.lines), (1, 1, 2));
    let mut r = reader(GatewayFormat::Ikonvert);
    assert_eq!(r.line(at(0), b"!PDGY,262144,1,23,255,1.0,AQ"), None);
    assert_eq!(r.counters().invalid, 1);
    let mut r = reader(GatewayFormat::ActisenseAscii);
    assert_eq!(r.line(at(0), b"A173321.107 23FF7 1F513 012"), None);
    assert_eq!(r.counters().invalid, 1);
}

#[test]
fn every_line_is_accounted_for() {
    let mut r = reader(GatewayFormat::YachtDevicesRaw);
    let lines: [&[u8]; 8] = [
        SINGLE.as_bytes(),
        b"17:33:21.108 T 19F51323 01 02",
        FIRST.as_bytes(),
        b"10:00:00.020 R 0DF80523 45 01 02 03 04 05 06 07", // out of sequence: rejected
        b"\xFF",
        b"nonsense",
        b"A173321.107 23FF7 1F513 01",
        SECOND.as_bytes(), // the first was dropped by the stray frame: an orphan
    ];
    for (i, line) in lines.iter().enumerate() {
        r.line(at(i as u64), line);
    }
    let c = r.counters();
    let a = r.assembler_counters();
    assert_eq!(c.lines, 8);
    let held_or_rejected = 1 /* FIRST pending */ + a.out_of_order + a.orphans + a.invalid;
    let used = c.messages + c.status + c.transmitted + held_or_rejected;
    let refused = c.not_text + c.not_this_format + c.too_long + c.invalid;
    assert_eq!(used + refused, c.lines, "{c:?} {a:?}");
}

#[test]
fn counters_start_at_zero() {
    let r = reader(GatewayFormat::Ikonvert);
    assert_eq!(r.counters(), StreamCounters::default());
    assert_eq!(r.open(), 0);
}

// --- criterion 14: no panics --------------------------------------------------------------------

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1024))]

    #[test]
    fn no_line_panics_and_the_bounds_hold(
        lines in prop::collection::vec(prop::collection::vec(any::<u8>(), 0..600), 0..40),
        format in prop::sample::select(vec![
            GatewayFormat::YachtDevicesRaw,
            GatewayFormat::ActisenseAscii,
            GatewayFormat::Ikonvert,
        ]),
    ) {
        let mut r = reader(format);
        for (i, line) in lines.iter().enumerate() {
            if let Some(m) = r.line(at(i as u64 * 3), line) {
                prop_assert!(m.data.len() <= crate::n2k::transport::MAX_TRANSPORT_LEN);
            }
            prop_assert!(r.open() <= Limits::default().max_messages);
        }
        prop_assert_eq!(r.counters().lines, lines.len() as u64);
    }

    #[test]
    fn lines_that_look_like_raw_frames_never_panic(
        lines in prop::collection::vec("[0-9]{2}:[0-9]{2}:[0-9]{2}\\.[0-9]{3} [RT] [0-9A-F]{1,8}( [0-9A-F]{2}){0,9}", 0..40),
    ) {
        let mut r = reader(GatewayFormat::YachtDevicesRaw);
        for (i, line) in lines.iter().enumerate() {
            let _ = r.line(at(i as u64), line.as_bytes());
        }
        prop_assert!(r.open() <= Limits::default().max_messages);
    }
}

// --- SPEC-0087, criteria 6 and 9: candump --------------------------------------------------------

#[test]
fn candump_frames_are_reassembled_like_gateway_frames() {
    let mut r = reader(GatewayFormat::Candump);
    assert_eq!(
        r.line(at(0), b"(100.000000) can0 0DF80523#400A010203040506"),
        None
    );
    let m = r
        .line(at(10), b"(100.010000) can0 0DF80523#410708090AFFFFFF")
        .expect("a message");
    assert_eq!((m.pgn, m.priority, m.source), (129_029, 3, 0x23));
    assert_eq!(m.data, (1..=10).collect::<Vec<u8>>());
    assert_eq!(m.time, Some(Duration::from_millis(100_010)));
    let m = r
        .line(at(20), b"  can0  19F51323   [2]  01 02")
        .expect("a message");
    assert_eq!((m.pgn, m.time), (128_275, None));
}

#[test]
fn candump_lines_that_give_no_message_are_counted() {
    let mut r = reader(GatewayFormat::Candump);
    for line in [
        "# candump -L can0",
        "(1.000000) can0 6C0#00",
        "(1.000000) can0 19F51323#01 T",
        "(1.000000) can0 19F51323#0",
        "hello",
    ] {
        assert_eq!(r.line(at(0), line.as_bytes()), None, "{line}");
    }
    let c = r.counters();
    assert_eq!(
        (
            c.lines,
            c.status,
            c.transmitted,
            c.invalid,
            c.not_this_format
        ),
        (5, 2, 1, 1, 1)
    );
}

// Criterion 14.
#[test]
fn a_named_interface_is_the_only_one_read() {
    let lines = [
        "(1.000000) can0 19F51323#AA",
        "(1.000000) can1 19F51323#BB",
        "<0x19f51323> [1] cc",
    ];
    let mut r = reader(GatewayFormat::Candump).with_interface("can1");
    let data: Vec<Vec<u8>> = lines
        .iter()
        .filter_map(|line| r.line(at(0), line.as_bytes()))
        .map(|message| message.data)
        .collect();
    assert_eq!(data, [vec![0xBB]]);
    assert_eq!(r.counters().status, 2);
    // Without it, the two buses are one.
    let mut r = reader(GatewayFormat::Candump);
    let all = lines
        .iter()
        .filter_map(|line| r.line(at(0), line.as_bytes()))
        .count();
    assert_eq!(all, 3);
}

#[test]
fn candump_messages_keep_the_order_of_the_file() {
    let mut r = reader(GatewayFormat::Candump);
    let data: Vec<Vec<u8>> = ["AA", "BB", "BB"]
        .iter()
        .map(|byte| format!("(1.000000) can0 19F51323#{byte}"))
        .filter_map(|line| r.line(at(0), line.as_bytes()))
        .map(|message| message.data)
        .collect();
    assert_eq!(data, [vec![0xAA], vec![0xBB], vec![0xBB]]);
}

// --- SPEC-0096 criteria 2 and 3: NGT-1 frames ----------------------------------------------------

/// A frame as the framer gives it: command, length, body and checksum.
fn ngt1(command: u8, body: &[u8]) -> Vec<u8> {
    let mut frame = vec![command, u8::try_from(body.len()).expect("short")];
    frame.extend_from_slice(body);
    let sum = frame.iter().fold(0u8, |sum, b| sum.wrapping_add(*b));
    frame.push(sum.wrapping_neg());
    frame
}

/// A received 129025 from address 127, priority 2, to everybody.
const NGT1_BODY: [u8; 19] = [
    2, 0x01, 0xF8, 0x01, 0xFF, 0x7F, 0xAF, 0x3A, 0x0A, 0x09, 8, 0xE7, 0x15, 0xB3, 0x22, 0xC3, 0x18,
    0x59, 0x0D,
];

fn ngt1_reader() -> GatewayReader {
    GatewayReader::new(GatewayFormat::ActisenseBinary, Limits::default(), |_| false)
}

#[test]
fn a_received_ngt1_frame_is_its_message() {
    let mut reader = ngt1_reader();
    let message = reader
        .line(Duration::ZERO, &ngt1(0x93, &NGT1_BODY))
        .expect("a message");
    assert_eq!(
        (
            message.pgn,
            message.priority,
            message.source,
            message.destination
        ),
        (129_025, 2, 127, None)
    );
    assert_eq!(message.data, NGT1_BODY[11..]);
    let mut addressed = NGT1_BODY;
    addressed[4] = 35;
    let message = reader
        .line(Duration::ZERO, &ngt1(0x93, &addressed))
        .expect("a message");
    assert_eq!(message.destination, Some(35));
}

#[test]
fn ngt1_frames_that_are_no_received_message_are_counted() {
    let mut reader = ngt1_reader();
    for frame in [ngt1(0xA0, &[1, 2, 3]), ngt1(0x94, &NGT1_BODY)] {
        assert_eq!(reader.line(Duration::ZERO, &frame), None);
    }
    let counters = reader.counters();
    assert_eq!(
        (counters.status, counters.transmitted, counters.invalid),
        (1, 1, 0)
    );
}

#[test]
fn a_wrong_ngt1_frame_is_invalid() {
    let good = ngt1(0x93, &NGT1_BODY);
    let mut wrong_sum = good.clone();
    *wrong_sum.last_mut().expect("a checksum") ^= 1;
    let mut wrong_count = NGT1_BODY;
    wrong_count[10] = 9;
    let mut wrong_priority = NGT1_BODY;
    wrong_priority[0] = 8;
    let mut wrong_pgn = NGT1_BODY;
    wrong_pgn[3] = 4;
    let bad = [
        Vec::new(),
        vec![0x93],
        good[..good.len() - 1].to_vec(),
        wrong_sum,
        ngt1(0x93, &NGT1_BODY[..10]),
        ngt1(0x93, &wrong_count),
        ngt1(0x93, &wrong_priority),
        ngt1(0x93, &wrong_pgn),
    ];
    let count = bad.len() as u64;
    let mut reader = ngt1_reader();
    for frame in bad {
        assert_eq!(reader.line(Duration::ZERO, &frame), None, "{frame:?}");
    }
    assert_eq!(reader.counters().invalid, count);
}

#[test]
fn ngt1_messages_are_counted_and_the_limits_are_inclusive() {
    let mut reader = ngt1_reader();
    let with = |count: u8| {
        let mut body = NGT1_BODY[..10].to_vec();
        body[0] = 7;
        body.push(count);
        body.extend(std::iter::repeat_n(0, usize::from(count)));
        ngt1(0x93, &body)
    };
    let longest = reader.line(Duration::ZERO, &with(223)).expect("a message");
    assert_eq!((longest.priority, longest.data.len()), (7, 223));
    assert!(reader.line(Duration::ZERO, &with(8)).is_some());
    assert_eq!(reader.line(Duration::ZERO, &with(224)), None);
    let counters = reader.counters();
    assert_eq!(
        (counters.lines, counters.messages, counters.invalid),
        (3, 2, 1)
    );
}

// --- SPEC-0107: Actisense's other binary frames -------------------------------------------------

/// The bytes with the checksum that makes them add up to zero.
fn summed(mut frame: Vec<u8>) -> Vec<u8> {
    let sum = frame.iter().fold(0u8, |sum, b| sum.wrapping_add(*b));
    frame.push(sum.wrapping_neg());
    frame
}

/// A `0xD0` frame: `dppr` is the byte with the data page and the priority.
fn n2k(command: u8, [destination, source, ps, pf, dppr]: [u8; 5], data: &[u8]) -> Vec<u8> {
    let length = u16::try_from(13 + data.len()).expect("short").to_le_bytes();
    let mut frame = vec![
        command,
        length[0],
        length[1],
        destination,
        source,
        ps,
        pf,
        dppr,
    ];
    // Control, then the time.
    frame.extend([0xE1, 0x18, 0xE4, 0x19, 0x00]);
    frame.extend_from_slice(data);
    summed(frame)
}

/// A `0x95` frame.
fn raw(command: u8, id: u32, data: &[u8]) -> Vec<u8> {
    let mut frame = vec![
        command,
        u8::try_from(6 + data.len()).expect("short"),
        0xC7,
        0xB0,
    ];
    frame.extend(id.to_le_bytes());
    frame.extend_from_slice(data);
    summed(frame)
}

fn binary_reader(is_fast: fn(u32) -> bool) -> GatewayReader {
    GatewayReader::new(GatewayFormat::ActisenseBinary, Limits::default(), is_fast)
}

// Criterion 1.
#[test]
fn an_n2k_frame_is_its_message() {
    let mut reader = binary_reader(|_| false);
    // PGN 129025 (0x1F801): data page 1, PF 0xF8, PS 0x01; priority 2.
    let broadcast = n2k(0xD0, [255, 11, 0x01, 0xF8, 0x09], &[1, 2, 3, 4, 5, 6, 7, 8]);
    let message = reader.line(Duration::ZERO, &broadcast).expect("a message");
    assert_eq!(
        (
            message.pgn,
            message.priority,
            message.source,
            message.destination
        ),
        (129_025, 2, 11, None)
    );
    assert_eq!(message.data, [1, 2, 3, 4, 5, 6, 7, 8]);
    // PGN 59904, a PDU1 group: the PGN's low byte is zero whatever the PS byte says.
    let addressed = n2k(0xD0, [35, 11, 35, 0xEA, 0x18], &[0, 0xEE, 0]);
    let message = reader.line(Duration::ZERO, &addressed).expect("a message");
    assert_eq!(
        (message.pgn, message.priority, message.destination),
        (59_904, 6, Some(35))
    );
}

// Criterion 2.
#[test]
fn raw_frames_are_assembled() {
    let mut reader = binary_reader(|pgn| pgn == 129_029);
    let single = raw(0x95, 0x19F1_1A09, &[1, 2, 3, 4, 5, 6, 7, 8]);
    let message = reader.line(Duration::ZERO, &single).expect("a message");
    assert_eq!(
        (message.pgn, message.priority, message.source),
        (127_258, 6, 9)
    );
    assert_eq!(message.data, [1, 2, 3, 4, 5, 6, 7, 8]);
    let first = raw(0x95, 0x0DF8_0523, &[0x20, 10, 0, 1, 2, 3, 4, 5]);
    let second = raw(0x95, 0x0DF8_0523, &[0x21, 6, 7, 8, 9]);
    assert_eq!(reader.line(Duration::ZERO, &first), None);
    let message = reader.line(Duration::ZERO, &second).expect("a message");
    assert_eq!((message.pgn, message.source), (129_029, 0x23));
    assert_eq!(message.data, (0..10).collect::<Vec<u8>>());
}

// Criterion 3.
#[test]
fn the_binary_frames_mix_on_one_connection() {
    let mut reader = binary_reader(|_| false);
    for frame in [
        ngt1(0x93, &NGT1_BODY),
        raw(0x95, 0x19F1_1A09, &[1; 8]),
        n2k(0xD0, [255, 11, 0x01, 0xF8, 0x09], &[1; 8]),
    ] {
        assert!(reader.line(Duration::ZERO, &frame).is_some(), "{frame:?}");
    }
    assert_eq!(reader.counters().messages, 3);
}

// Criterion 4.
#[test]
fn sent_binary_frames_are_counted_and_not_delivered() {
    let mut reader = binary_reader(|_| false);
    for frame in [
        raw(0x96, 0x19F1_1A09, &[1; 8]),
        n2k(0xD1, [255, 11, 0x01, 0xF8, 0x09], &[1; 8]),
        summed(vec![0xA1, 1, 0]),
    ] {
        assert_eq!(reader.line(Duration::ZERO, &frame), None, "{frame:?}");
    }
    let counters = reader.counters();
    assert_eq!(
        (counters.transmitted, counters.status, counters.invalid),
        (2, 1, 0)
    );
}

// Criterion 5.
#[test]
fn wrong_binary_frames_are_invalid() {
    let good_n2k = n2k(0xD0, [255, 11, 0x01, 0xF8, 0x09], &[1; 8]);
    let good_raw = raw(0x95, 0x19F1_1A09, &[1; 8]);
    let mut wrong_sum = good_raw.clone();
    *wrong_sum.last_mut().expect("a checksum") ^= 1;
    let relength = |frame: &[u8], at: usize, by: u8| {
        let mut body = frame[..frame.len() - 1].to_vec();
        body[at] = body[at].wrapping_add(by);
        summed(body)
    };
    let bad = [
        good_n2k[..good_n2k.len() - 1].to_vec(),
        wrong_sum,
        relength(&good_n2k, 1, 1),
        relength(&good_raw, 1, 1),
        // A header cut short.
        summed(vec![0xD0, 7, 0, 255, 11, 1, 0xF8]),
        summed(vec![0x95, 5, 0, 0, 0x09, 0x1A, 0xF1]),
        // An identifier of 30 bits, nine data bytes, 1786 data bytes.
        raw(0x95, 0x2000_0000, &[1; 8]),
        raw(0x95, 0x19F1_1A09, &[1; 9]),
        n2k(0xD0, [255, 11, 0x01, 0xF8, 0x09], &[0; 1786]),
    ];
    let count = bad.len() as u64;
    let mut reader = binary_reader(|_| false);
    for frame in bad {
        assert_eq!(reader.line(Duration::ZERO, &frame), None, "{frame:?}");
    }
    assert_eq!(reader.counters().invalid, count);
    // The limits are inclusive.
    let longest = n2k(0xD0, [255, 11, 0x01, 0xF8, 0x09], &[0; 1785]);
    assert!(reader.line(Duration::ZERO, &longest).is_some());
    assert!(
        reader
            .line(Duration::ZERO, &raw(0x95, 0x1FFF_FFFF, &[]))
            .is_some()
    );
}

// SPEC-0107, criteria 1 and 5: a message the gateway joined from a transport protocol transfer.
#[test]
fn a_joined_message_is_read_whole_from_a_split_stream() {
    let data: Vec<u8> = (0..1785u32).map(|n| (n % 251) as u8).collect();
    let frame = n2k(0xD0, [255, 11, 0x01, 0xF8, 0x09], &data);
    let mut wire = vec![0x10, 0x02];
    for byte in &frame {
        wire.extend(std::iter::repeat_n(
            *byte,
            if *byte == 0x10 { 2 } else { 1 },
        ));
    }
    wire.extend([0x10, 0x03]);
    let mut framer = LineFramer::with_framing(Framing::ActisenseBinary);
    let mut frames: Vec<Vec<u8>> = Vec::new();
    for piece in wire.chunks(97) {
        framer.push(piece, |frame| frames.push(frame.to_vec()));
    }
    let mut reader = binary_reader(|_| false);
    let message = reader
        .line(Duration::ZERO, &frames[0])
        .expect("the message");
    assert_eq!(message.data, data);
}
