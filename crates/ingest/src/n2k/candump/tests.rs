//! Tests for SPEC-0087 criteria 1 to 5 and 9 to 11. The sample lines are of the shapes of the public
//! recordings.

use std::time::Duration;

use proptest::prelude::*;

use super::*;
use crate::n2k::CanId;

fn frame(id: u32, data: &[u8]) -> Frame {
    Frame::new(CanId::new(id).expect("an identifier"), data).expect("a frame")
}

fn read(line: &str) -> CandumpFrame<'_> {
    match parse_candump(line) {
        Ok(CandumpLine::Frame(frame)) => frame,
        other => panic!("{line}: {other:?}"),
    }
}

fn micros(seconds: u64, micros: u64) -> Duration {
    Duration::from_secs(seconds) + Duration::from_micros(micros)
}

#[test]
fn a_log_line_is_read() {
    let line = read("(1676903040.575159) can0 15FD0817#010104857AFFFFFF");
    assert_eq!(line.time, Some(micros(1_676_903_040, 575_159)));
    assert_eq!(line.interface, Some("can0"));
    assert_eq!(line.direction, Direction::Received);
    assert_eq!(
        line.frame,
        frame(0x15FD_0817, &[1, 1, 4, 0x85, 0x7A, 0xFF, 0xFF, 0xFF])
    );
    assert_eq!(
        read("(000.5) slcan0 09f8027f#0aBc\r\n").frame,
        frame(0x09F8_027F, &[0x0A, 0xBC])
    );
    assert_eq!(
        read("(1.000000) can0 09F8027F#").frame,
        frame(0x09F8_027F, &[])
    );
    // Eight bytes with the length code that was on the wire.
    assert_eq!(
        read("(1.000000) can0 09F8027F#0102030405060708_B")
            .frame
            .data()
            .len(),
        8
    );
}

#[test]
fn a_console_line_is_read_with_or_without_a_time() {
    let want = frame(0x15FD_0616, &[1, 0xC1, 0x70]);
    for (line, time) in [
        ("  can0  15FD0616   [3]  01 C1 70", None),
        (
            " (1676902769.342282)  can0  15FD0616   [3]  01 C1 70",
            Some(micros(1_676_902_769, 342_282)),
        ),
        (
            " (000.019798)  can0  15FD0616   [3]  01 C1 70",
            Some(micros(0, 19_798)),
        ),
        // 2023-02-20 16:17:04 is 1676909824 s after 1970.
        (
            " (2023-02-20 16:17:04.590873)  can0  15FD0616   [3]  01 C1 70",
            Some(micros(1_676_909_824, 590_873)),
        ),
        ("  can0  15FD0616   [3]  01 C1 70    '..p'", None),
        ("  can0  15FD0616   [3]  01 C1 70    'a b c'", None),
        ("  can0  15FD0616   [3]  01 C1 70 {B}", None),
        ("  can0  RX - -  15FD0616   [3]  01 C1 70", None),
    ] {
        let got = read(line);
        assert_eq!((got.frame, got.time), (want, time), "{line}");
        assert_eq!(got.interface, Some("can0"), "{line}");
        assert_eq!(got.direction, Direction::Received, "{line}");
    }
    assert_eq!(read("  can0  15FD0616   [0] ").frame.data().len(), 0);
}

#[test]
fn an_old_console_line_is_read() {
    let got = read("<0x18eeff01> [8] 05 a0 be 1c 00 a0 a0 c0 ");
    assert_eq!((got.time, got.interface), (None, None));
    assert_eq!(
        got.frame,
        frame(0x18EE_FF01, &[5, 0xA0, 0xBE, 0x1C, 0, 0xA0, 0xA0, 0xC0])
    );
}

#[test]
fn a_transmitted_frame_is_marked() {
    for line in [
        "(1.000000) can0 09F8027F#00 T",
        "  can0  TX - -  09F8027F   [1]  00",
        "  can0  TX B E  09F8027F   [1]  00",
    ] {
        assert_eq!(read(line).direction, Direction::Transmitted, "{line}");
    }
    assert_eq!(
        read("(1.000000) can0 09F8027F#00 R").direction,
        Direction::Received
    );
}

#[test]
fn a_line_that_is_no_nmea2000_frame_is_other() {
    for line in [
        "",
        "   ",
        "# candump -L can0",
        "interface = can0, family = 29, type = 3, proto = 1",
        // 11-bit identifiers.
        "(1702468372.799326) can0 6C0#C118780001000100",
        "  can0  123   [2]  01 02",
        // An error frame.
        "(1.000000) can0 20000004#0000000000000000",
        // Remote requests and CAN FD.
        "(1.000000) can0 09F8027F#R",
        "(1.000000) can0 09F8027F#R8",
        "(1.000000) can0 09F8027F##0010203",
        "  can0  09F8027F   [8]  remote request",
        "  can0  09F8027F  [12]  01 02 03 04 05 06 07 08 09 0A 0B 0C",
    ] {
        assert_eq!(parse_candump(line), Ok(CandumpLine::Other), "{line:?}");
    }
}

#[test]
fn a_bad_field_is_invalid_and_another_line_is_not_this_format() {
    for line in [
        "(1.000000) can0 09F8027F#0",
        "(1.000000) can0 09F8027F#0G",
        "(1.000000) can0 09F8027F#010203040506070809",
        "(1.000000) can0 09F8027#00",
        "(x) can0 09F8027F#00",
        "(1.000000) 09F8027F#00",
        "(1.000000) can0 09F8027F#00 X",
        "  can0  15FD0616   [3]  01 C1",
        "  can0  15FD0616   [2]  01 C1 70",
        "  can0  15FD0616   [9]  01 01 01 01 01 01 01 01 01",
        "  can0  15FD0616   [2]  01 C",
        "  can0  15FD0616   [ab]  01",
        " (2023-13-20 16:17:04.590873)  can0  15FD0616   [1]  01",
        " (99999999999999999999.000000)  can0  15FD0616   [1]  01",
    ] {
        assert_eq!(parse_candump(line), Err(LineError::Invalid), "{line}");
    }
    for line in [
        "hello",
        "17:33:21.108 R 19F51323 01 02",
        "A173321.107 23FF7 1F513 01",
        "!PDGY,1",
    ] {
        assert_eq!(parse_candump(line), Err(LineError::NotThisFormat), "{line}");
    }
    let long = "#".repeat(513);
    assert_eq!(parse_candump(&long), Err(LineError::TooLong));
}

#[test]
fn a_line_is_written_as_candump_writes_it() {
    let line = write_line(micros(12, 34), "can0", &frame(0x09F8_027F, &[0, 0xFC]));
    assert_eq!(
        line.as_deref(),
        Some("(0000000012.000034) can0 09F8027F#00FC")
    );
    let line = write_line(micros(1_502_984_866, 421_964), "slcan0", &frame(1, &[]));
    assert_eq!(
        line.as_deref(),
        Some("(1502984866.421964) slcan0 00000001#")
    );
}

#[test]
fn an_interface_that_cannot_be_written_is_refused() {
    let f = frame(1, &[]);
    for name in ["", "a b", "a\tb", "a\nb", "sixteen-letters0"] {
        assert_eq!(write_line(Duration::ZERO, name, &f), None, "{name:?}");
    }
    assert!(write_line(Duration::ZERO, "fifteen-letters", &f).is_some());
}

#[test]
fn records_that_differ_only_in_data_keep_their_order() {
    let (a, b) = (frame(0x09F8_027F, &[0xAA]), frame(0x09F8_027F, &[0xBB]));
    let lines = [
        "(1.000000) can0 09F8027F#AA",
        "(1.000000) can0 09F8027F#BB",
        "(1.000000) can0 09F8027F#BB",
    ];
    assert_eq!(lines.map(|line| read(line).frame), [a, b, b]);
    let written = [a, b, b].map(|f| write_line(micros(1, 0), "can0", &f).expect("a line"));
    assert_eq!(
        written,
        [
            "(0000000001.000000) can0 09F8027F#AA",
            "(0000000001.000000) can0 09F8027F#BB",
            "(0000000001.000000) can0 09F8027F#BB",
        ]
    );
}

#[test]
fn a_time_that_would_not_be_read_is_not_written() {
    let f = frame(1, &[]);
    let last = Duration::from_secs(99_999_999_999);
    let line = write_line(last, "can0", &f).expect("a line");
    assert_eq!(read(&line).time, Some(last));
    assert_eq!(write_line(last + Duration::from_secs(1), "can0", &f), None);
}

proptest! {
    #[test]
    fn a_written_line_reads_back(
        raw in 0..=CanId::MAX,
        data in prop::collection::vec(any::<u8>(), 0..=8),
        seconds in 0u64..100_000_000_000,
        fraction in 0u64..1_000_000,
        interface in "[a-z0-9_.-]{1,15}",
    ) {
        let written = frame(raw, &data);
        let time = micros(seconds, fraction);
        let line = write_line(time, &interface, &written).expect("a line");
        let got = read(&line);
        prop_assert_eq!(got.frame, written);
        prop_assert_eq!(got.time, Some(time));
        prop_assert_eq!(got.interface, Some(interface.as_str()));
        prop_assert_eq!(got.direction, Direction::Received);
    }

    #[test]
    fn any_text_is_read_without_a_panic(line in "[ -~\\t]{0,120}") {
        let _ = parse_candump(&line);
    }
}
