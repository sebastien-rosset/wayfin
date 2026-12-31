//! Tests for SPEC-0020 criteria 24 to 30 (logs and replay).

use std::time::Duration;

use proptest::prelude::*;

use super::*;
use crate::nmea0183::checksum;
use crate::nmea0183::validate;
use crate::stream::frame::{LineFramer, MAX_LINE_LEN};

fn secs(s: u64) -> Duration {
    Duration::from_secs(s)
}

fn ms(m: u64) -> Duration {
    Duration::from_millis(m)
}

fn sentence(body: &str) -> String {
    format!("${body}*{:02X}", checksum(body))
}

/// A tag block with a `c` entry and a correct checksum.
fn tag(entries: &str) -> String {
    format!("\\{entries}*{:02X}\\", checksum(entries))
}

fn record(at: Duration, bytes: &str) -> Record {
    Record {
        at,
        bytes: bytes.as_bytes().to_vec(),
    }
}

// --- criterion 24 -------------------------------------------------------------------------------

#[test]
fn a_line_is_a_record_with_its_exact_bytes() {
    let a = sentence("GPXXX,1");
    let b = sentence("GPXXX,2");
    for end in ["\r\n", "\n", "\r"] {
        let log = format!("{a}{end}{b}{end}");
        let (records, _) = read_log(log.as_bytes(), DEFAULT_GAP);
        let bytes: Vec<&[u8]> = records.iter().map(|r| r.bytes.as_slice()).collect();
        assert_eq!(bytes, vec![a.as_bytes(), b.as_bytes()], "{end:?}");
    }
}

#[test]
fn empty_lines_are_skipped_and_a_last_line_needs_no_end() {
    let a = sentence("GPXXX,1");
    let log = format!("\r\n\n{a}\r\n\r\n\r\n{a}");
    let (records, _) = read_log(log.as_bytes(), DEFAULT_GAP);
    assert_eq!(records.len(), 2);
    assert_eq!(read_log(b"", DEFAULT_GAP).0, Vec::new());
    assert_eq!(read_log(b"\r\n\r\n", DEFAULT_GAP).0, Vec::new());
}

#[test]
fn bad_input_is_kept_as_it_is() {
    let good = sentence("GPXXX,1");
    let wrong_sum = "$GPXXX,1*00";
    let noise: &[u8] = b"\xFF\x00\xFEnoise";
    let long = format!("${}", "L".repeat(MAX_LINE_LEN * 2));
    let mut log = Vec::new();
    for line in [
        good.as_bytes(),
        wrong_sum.as_bytes(),
        noise,
        long.as_bytes(),
    ] {
        log.extend_from_slice(line);
        log.extend_from_slice(b"\r\n");
    }
    let (records, _) = read_log(&log, DEFAULT_GAP);
    let bytes: Vec<&[u8]> = records.iter().map(|r| r.bytes.as_slice()).collect();
    assert_eq!(
        bytes,
        vec![
            good.as_bytes(),
            wrong_sum.as_bytes(),
            noise,
            long.as_bytes()
        ]
    );
}

// --- criterion 25 -------------------------------------------------------------------------------

#[test]
fn lines_with_no_time_are_a_gap_apart() {
    let log = "$GPAAA,1*00\r\n$GPBBB,2*00\r\n$GPCCC,3*00\r\n";
    let (records, stats) = read_log(log.as_bytes(), ms(250));
    let at: Vec<Duration> = records.iter().map(|r| r.at).collect();
    assert_eq!(at, vec![ms(0), ms(250), ms(500)]);
    assert_eq!(stats, LogStats::default());
}

#[test]
fn the_default_gap_is_100_ms() {
    assert_eq!(DEFAULT_GAP, ms(100));
}

#[test]
fn a_tag_block_time_in_milliseconds_places_a_record() {
    let log = format!(
        "{}$GPAAA,1*00\r\n{}$GPBBB,2*00\r\n{}$GPCCC,3*00\r\n",
        tag("c:1700000000000"),
        tag("c:1700000000250"),
        tag("c:1700000003000"),
    );
    let (records, stats) = read_log(log.as_bytes(), DEFAULT_GAP);
    let at: Vec<Duration> = records.iter().map(|r| r.at).collect();
    assert_eq!(at, vec![ms(0), ms(250), ms(3000)]);
    assert_eq!(stats.timed, 3);
    assert_eq!(stats.time_regressions, 0);
    // The bytes include the tag block: the replay is of the line as it was.
    assert!(records[0].bytes.starts_with(b"\\c:1700000000000*"));
}

#[test]
fn a_tag_block_time_in_seconds_places_a_record() {
    let log = format!(
        "{}$GPAAA,1*00\r\n{}$GPBBB,2*00\r\n",
        tag("c:1700000000"),
        tag("c:1700000007"),
    );
    let (records, _) = read_log(log.as_bytes(), DEFAULT_GAP);
    assert_eq!(records[1].at - records[0].at, secs(7));
}

#[test]
fn a_line_without_a_time_follows_the_one_before_by_the_gap() {
    let log = format!(
        "{}$GPAAA,1*00\r\n$GPBBB,2*00\r\n{}$GPCCC,3*00\r\n",
        tag("c:1700000000000"),
        tag("c:1700000005000"),
    );
    let (records, stats) = read_log(log.as_bytes(), ms(100));
    let at: Vec<Duration> = records.iter().map(|r| r.at).collect();
    assert_eq!(at, vec![ms(0), ms(100), ms(5000)]);
    assert_eq!(stats.timed, 2);
}

#[test]
fn the_first_time_lines_up_with_the_lines_before_it() {
    // Two lines with no time, then a timed one: it follows them by a gap, and later times are
    // relative to it.
    let log = format!(
        "$GPAAA,1*00\r\n$GPBBB,2*00\r\n{}$GPCCC,3*00\r\n{}$GPDDD,4*00\r\n",
        tag("c:1700000000000"),
        tag("c:1700000002000"),
    );
    let (records, stats) = read_log(log.as_bytes(), ms(100));
    let at: Vec<Duration> = records.iter().map(|r| r.at).collect();
    assert_eq!(at, vec![ms(0), ms(100), ms(200), ms(2200)]);
    assert_eq!(stats.time_regressions, 0);
}

#[test]
fn two_lines_with_the_same_time_are_not_a_regression() {
    let log = format!(
        "{}$GPAAA,1*00\r\n{}$GPBBB,2*00\r\n{}$GPCCC,3*00\r\n",
        tag("c:1700000010000"),
        tag("c:1700000011000"),
        tag("c:1700000011000"),
    );
    let (records, stats) = read_log(log.as_bytes(), DEFAULT_GAP);
    let at: Vec<Duration> = records.iter().map(|r| r.at).collect();
    assert_eq!(at, vec![ms(0), ms(1000), ms(1000)]);
    assert_eq!(stats.timed, 3);
    assert_eq!(stats.time_regressions, 0);
}

#[test]
fn a_time_that_goes_back_is_held_and_counted() {
    let log = format!(
        "{}$GPAAA,1*00\r\n{}$GPBBB,2*00\r\n{}$GPCCC,3*00\r\n{}$GPDDD,4*00\r\n",
        tag("c:1700000010000"),
        tag("c:1700000012000"),
        tag("c:1700000011000"),
        tag("c:1700000013000"),
    );
    let (records, stats) = read_log(log.as_bytes(), DEFAULT_GAP);
    let at: Vec<Duration> = records.iter().map(|r| r.at).collect();
    assert_eq!(at, vec![ms(0), ms(2000), ms(2000), ms(3000)]);
    assert_eq!(stats.time_regressions, 1);
    assert_eq!(stats.timed, 4);
}

#[test]
fn a_tag_block_that_does_not_decode_gives_no_time() {
    // A wrong tag checksum and a tag block with no c.
    let log = "\\c:1700000000000*00\\$GPAAA,1*00\r\n\\s:src*00\\$GPBBB,2*00\r\n";
    let (records, stats) = read_log(log.as_bytes(), ms(100));
    let at: Vec<Duration> = records.iter().map(|r| r.at).collect();
    assert_eq!(at, vec![ms(0), ms(100)]);
    assert_eq!(stats.timed, 0);
}

#[test]
fn offsets_never_go_down() {
    let log = format!(
        "{}$GPAAA,1*00\r\n$GPBBB,2*00\r\n{}$GPCCC,3*00\r\n",
        tag("c:1700000000000"),
        tag("c:1700000000010"),
    );
    // The second line is at 100 ms; the third has a time of 10 ms: held at 100 ms.
    let (records, stats) = read_log(log.as_bytes(), ms(100));
    let at: Vec<Duration> = records.iter().map(|r| r.at).collect();
    assert_eq!(at, vec![ms(0), ms(100), ms(100)]);
    assert_eq!(stats.time_regressions, 1);
}

// --- criteria 26 and 27 -------------------------------------------------------------------------

fn three() -> Vec<Record> {
    vec![
        record(ms(0), "a"),
        record(ms(1000), "b"),
        record(ms(3000), "c"),
    ]
}

fn delivered(replay: &mut Replay, now: Duration) -> Vec<String> {
    let mut out = Vec::new();
    replay.poll(now, |r| {
        out.push(String::from_utf8_lossy(&r.bytes).into_owned())
    });
    out
}

#[test]
fn at_real_time_a_record_is_due_at_its_offset() {
    let mut replay = Replay::new(three(), Speed::Ratio(1.0)).unwrap();
    assert_eq!(delivered(&mut replay, ms(0)), ["a"]);
    assert_eq!(delivered(&mut replay, ms(999)), Vec::<String>::new());
    assert_eq!(delivered(&mut replay, ms(1000)), ["b"]);
    assert_eq!(delivered(&mut replay, ms(2999)), Vec::<String>::new());
    assert_eq!(delivered(&mut replay, ms(3000)), ["c"]);
}

#[test]
fn twice_as_fast_halves_the_wait_and_half_speed_doubles_it() {
    let mut fast = Replay::new(three(), Speed::Ratio(2.0)).unwrap();
    assert_eq!(delivered(&mut fast, ms(0)), ["a"]);
    assert_eq!(delivered(&mut fast, ms(499)), Vec::<String>::new());
    assert_eq!(delivered(&mut fast, ms(500)), ["b"]);
    assert_eq!(delivered(&mut fast, ms(1500)), ["c"]);

    let mut slow = Replay::new(three(), Speed::Ratio(0.5)).unwrap();
    assert_eq!(delivered(&mut slow, ms(0)), ["a"]);
    assert_eq!(delivered(&mut slow, ms(1999)), Vec::<String>::new());
    assert_eq!(delivered(&mut slow, ms(2000)), ["b"]);
    assert_eq!(delivered(&mut slow, ms(6000)), ["c"]);
}

#[test]
fn unpaced_makes_everything_due_at_the_first_poll() {
    let mut replay = Replay::new(three(), Speed::Unpaced).unwrap();
    assert_eq!(delivered(&mut replay, ms(0)), ["a", "b", "c"]);
    assert!(replay.finished());
}

#[test]
fn a_late_poll_delivers_everything_due_in_order() {
    let mut replay = Replay::new(three(), Speed::Ratio(1.0)).unwrap();
    assert_eq!(delivered(&mut replay, secs(2)), ["a", "b"]);
    assert_eq!(delivered(&mut replay, secs(100)), ["c"]);
}

#[test]
fn take_due_gives_one_record_at_a_time_and_only_when_due() {
    let mut replay = Replay::new(three(), Speed::Ratio(1.0)).unwrap();
    assert_eq!(
        replay.take_due(ms(0)).map(|r| r.bytes.clone()),
        Some(b"a".to_vec())
    );
    assert!(replay.take_due(ms(999)).is_none());
    // Both of the others are due at 5 s, but each call gives one.
    assert_eq!(
        replay.take_due(secs(5)).map(|r| r.bytes.clone()),
        Some(b"b".to_vec())
    );
    assert!(!replay.finished());
    assert_eq!(
        replay.take_due(secs(5)).map(|r| r.bytes.clone()),
        Some(b"c".to_vec())
    );
    assert!(replay.finished());
    assert!(replay.take_due(secs(100)).is_none());
}

#[test]
fn take_due_on_an_unpaced_replay_gives_every_record_in_order() {
    let mut replay = Replay::new(three(), Speed::Unpaced).unwrap();
    let mut got = Vec::new();
    while let Some(record) = replay.take_due(ms(0)) {
        got.push(record.bytes.clone());
    }
    assert_eq!(got, [b"a".to_vec(), b"b".to_vec(), b"c".to_vec()]);
}

#[test]
fn a_ratio_must_be_a_usable_number() {
    for ratio in [
        0.0,
        -1.0,
        -0.001,
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        1_000_001.0,
    ] {
        assert_eq!(
            Replay::new(three(), Speed::Ratio(ratio)).unwrap_err(),
            ReplayError::InvalidSpeed,
            "{ratio}"
        );
    }
    for ratio in [1e-6, 0.001, 1.0, 1000.0, 1_000_000.0] {
        assert!(Replay::new(three(), Speed::Ratio(ratio)).is_ok(), "{ratio}");
    }
}

#[test]
fn a_very_slow_replay_does_not_overflow() {
    let records = vec![record(Duration::MAX, "late")];
    let mut replay = Replay::new(records, Speed::Ratio(1e-6)).unwrap();
    assert!(delivered(&mut replay, secs(1)).is_empty());
    assert!(replay.next_due().is_some());
}

// --- criterion 28 -------------------------------------------------------------------------------

#[test]
fn each_record_is_delivered_once() {
    let mut replay = Replay::new(three(), Speed::Ratio(1.0)).unwrap();
    assert_eq!(delivered(&mut replay, secs(10)), ["a", "b", "c"]);
    assert!(delivered(&mut replay, secs(10)).is_empty());
    assert!(delivered(&mut replay, secs(20)).is_empty());
}

#[test]
fn next_due_is_the_wall_time_of_the_next_record() {
    let mut replay = Replay::new(three(), Speed::Ratio(2.0)).unwrap();
    assert_eq!(replay.next_due(), Some(ms(0)));
    delivered(&mut replay, ms(0));
    assert_eq!(replay.next_due(), Some(ms(500)));
    delivered(&mut replay, ms(500));
    assert_eq!(replay.next_due(), Some(ms(1500)));
    delivered(&mut replay, ms(1500));
    assert_eq!(replay.next_due(), None);
}

#[test]
fn unpaced_next_due_is_zero_until_done() {
    let mut replay = Replay::new(three(), Speed::Unpaced).unwrap();
    assert_eq!(replay.next_due(), Some(Duration::ZERO));
    delivered(&mut replay, ms(0));
    assert_eq!(replay.next_due(), None);
}

#[test]
fn finished_is_true_after_the_last_and_for_an_empty_log() {
    let mut replay = Replay::new(three(), Speed::Ratio(1.0)).unwrap();
    assert!(!replay.finished());
    delivered(&mut replay, ms(1000));
    assert!(!replay.finished());
    delivered(&mut replay, ms(3000));
    assert!(replay.finished());
    let empty = Replay::new(Vec::new(), Speed::Ratio(1.0)).unwrap();
    assert!(empty.finished());
    assert_eq!(empty.next_due(), None);
}

// --- criterion 29 -------------------------------------------------------------------------------

#[test]
fn replayed_bad_input_gives_the_errors_the_live_port_gave() {
    let good1 = sentence("GPXXX,1");
    let good2 = sentence("GPXXX,2");
    let wrong_sum = "$GPXXX,3*00";
    let noise: &[u8] = b"\xFF\x00\xFEnoise";
    let long = format!("${}", "L".repeat(MAX_LINE_LEN * 2));
    let mut wire = Vec::new();
    for line in [
        good1.as_bytes(),
        wrong_sum.as_bytes(),
        noise,
        long.as_bytes(),
        good2.as_bytes(),
    ] {
        wire.extend_from_slice(line);
        wire.extend_from_slice(b"\r\n");
    }

    // What the live port did with the bytes.
    let verdicts = |lines: Vec<Vec<u8>>| -> Vec<String> {
        lines
            .iter()
            .map(|l| {
                format!(
                    "{:?}",
                    validate(&String::from_utf8_lossy(l)).map(str::to_owned)
                )
            })
            .collect()
    };
    let mut live_lines = Vec::new();
    let mut framer = LineFramer::new();
    framer.push(&wire, |l| live_lines.push(l.to_vec()));
    let live = (verdicts(live_lines), framer.stats());

    // What the replay does with the log of the same bytes, at any speed.
    for speed in [Speed::Unpaced, Speed::Ratio(8.0), Speed::Ratio(1.0)] {
        let (records, _) = read_log(&wire, DEFAULT_GAP);
        let mut replay = Replay::new(records, speed).unwrap();
        let mut stream = Vec::new();
        replay.poll(secs(1000), |r| {
            stream.extend_from_slice(&r.bytes);
            stream.extend_from_slice(b"\r\n");
        });
        let mut lines = Vec::new();
        let mut framer = LineFramer::new();
        framer.push(&stream, |l| lines.push(l.to_vec()));
        assert_eq!((verdicts(lines), framer.stats()), live, "{speed:?}");
    }
    // Two good sentences, a bad checksum, the noise that has no start (a garbage count) and an overflow.
    assert_eq!(live.0.len(), 3);
    assert_eq!(live.1.overflowed, 1);
    assert!(live.1.garbage_bytes > 0);
}

// --- criterion 30 -------------------------------------------------------------------------------

#[test]
fn times_near_the_end_of_the_range_do_not_overflow() {
    let log = format!(
        "{}$GPAAA,1*00\r\n{}$GPBBB,2*00\r\n",
        tag("c:99999999999999"),
        tag("c:999999999999999"),
    );
    let (records, _) = read_log(log.as_bytes(), Duration::MAX);
    assert_eq!(records.len(), 2);
    let log = "$GPAAA,1*00\r\n$GPBBB,2*00\r\n$GPCCC,3*00\r\n";
    let (records, _) = read_log(log.as_bytes(), Duration::MAX);
    assert_eq!(records.len(), 3);
    assert_eq!(records[2].at, Duration::MAX);
    let mut replay = Replay::new(records, Speed::Ratio(1.0)).unwrap();
    replay.poll(Duration::MAX, |_| {});
    assert!(replay.finished());
}

proptest! {
    #[test]
    fn any_bytes_read_without_panic_and_keep_their_lines(
        data in proptest::collection::vec(any::<u8>(), 0..2000),
        gap_ms in 0u64..10_000,
    ) {
        let (records, stats) = read_log(&data, ms(gap_ms));
        let mut previous = Duration::ZERO;
        for r in &records {
            prop_assert!(!r.bytes.is_empty());
            prop_assert!(!r.bytes.contains(&b'\r') && !r.bytes.contains(&b'\n'));
            prop_assert!(r.at >= previous);
            previous = r.at;
        }
        prop_assert!(stats.timed <= records.len() as u64);
        prop_assert!(stats.time_regressions <= stats.timed);
        // Every byte that is not a line end is in some record.
        let kept: usize = records.iter().map(|r| r.bytes.len()).sum();
        let expected = data.iter().filter(|b| !matches!(b, b'\r' | b'\n')).count();
        prop_assert_eq!(kept, expected);
    }

    #[test]
    fn a_replay_delivers_every_record_once_in_order_at_any_ratio(
        offsets in proptest::collection::vec(0u64..100_000, 0..30),
        ratio in 0.001f64..1000.0,
        polls in proptest::collection::vec(0u64..200_000, 1..20),
    ) {
        let mut at: Vec<u64> = offsets;
        at.sort_unstable();
        let records: Vec<Record> = at.iter().enumerate()
            .map(|(i, a)| Record { at: ms(*a), bytes: i.to_string().into_bytes() })
            .collect();
        let total = records.len();
        let mut replay = Replay::new(records, Speed::Ratio(ratio)).unwrap();
        let mut seen = Vec::new();
        let mut now = Duration::ZERO;
        for p in polls {
            now += ms(p);
            replay.poll(now, |r| seen.push(String::from_utf8_lossy(&r.bytes).into_owned().parse::<usize>().unwrap()));
        }
        prop_assert!(seen.windows(2).all(|w| w[0] + 1 == w[1]));
        prop_assert!(seen.len() <= total);
        // A far later poll delivers the rest, once.
        replay.poll(Duration::from_secs(10_000_000), |r| seen.push(String::from_utf8_lossy(&r.bytes).into_owned().parse::<usize>().unwrap()));
        prop_assert_eq!(seen, (0..total).collect::<Vec<_>>());
        prop_assert!(replay.finished());
    }
}

// --- criterion 32: placing lines one at a time ---------------------------------------------------

/// A line of a log: a timed sentence, an untimed one, or noise.
fn log_line() -> impl Strategy<Value = Vec<u8>> {
    prop_oneof![
        (0u64..5_000_000).prop_map(|ms| {
            format!("{}{}", tag(&format!("c:{ms}")), sentence("GPXXX,1")).into_bytes()
        }),
        (0u64..5_000).prop_map(|s| {
            format!("{}{}", tag(&format!("c:{s}")), sentence("GPXXX,2")).into_bytes()
        }),
        Just(sentence("GPXXX,3").into_bytes()),
        prop::collection::vec(1u8..=255, 1..40).prop_map(|mut v| {
            v.retain(|b| !matches!(b, b'\r' | b'\n'));
            v.push(b'x');
            v
        }),
    ]
}

proptest! {
    #[test]
    fn a_timeline_places_lines_as_read_log_does(
        lines in prop::collection::vec(log_line(), 0..40),
        gap_ms in 0u64..1_000,
    ) {
        let mut log = Vec::new();
        for line in &lines {
            log.extend_from_slice(line);
            log.extend_from_slice(b"\r\n");
        }
        let (records, stats) = read_log(&log, ms(gap_ms));
        let mut timeline = Timeline::new(ms(gap_ms));
        let placed: Vec<Duration> = lines.iter().map(|l| timeline.place(l)).collect();
        prop_assert_eq!(placed, records.iter().map(|r| r.at).collect::<Vec<_>>());
        prop_assert_eq!(timeline.stats(), stats);
    }
}

#[test]
fn a_timeline_gives_the_documented_offsets() {
    let a = format!("{}{}", tag("c:1700000001000"), sentence("GPXXX,1"));
    let b = format!("{}{}", tag("c:1700000003000"), sentence("GPXXX,2"));
    let back = format!("{}{}", tag("c:1700000002000"), sentence("GPXXX,3"));
    let plain = sentence("GPXXX,4");
    let mut t = Timeline::new(ms(100));
    assert_eq!(t.place(plain.as_bytes()), Duration::ZERO);
    assert_eq!(t.place(a.as_bytes()), ms(100));
    assert_eq!(t.place(b.as_bytes()), ms(2100));
    assert_eq!(t.place(back.as_bytes()), ms(2100));
    assert_eq!(t.place(plain.as_bytes()), ms(2200));
    assert_eq!(
        t.stats(),
        LogStats {
            timed: 3,
            time_regressions: 1
        }
    );
}

#[test]
fn due_is_the_wall_time_of_an_offset() {
    assert_eq!(due(Speed::Unpaced, secs(7)), Duration::ZERO);
    assert_eq!(due(Speed::Ratio(1.0), secs(7)), secs(7));
    assert_eq!(due(Speed::Ratio(2.0), secs(7)), ms(3500));
    assert_eq!(due(Speed::Ratio(0.5), secs(7)), secs(14));
    assert_eq!(due(Speed::Ratio(1e-300), secs(7)), Duration::MAX);
}

#[test]
fn a_speed_is_checked_as_a_replay_checks_it() {
    for good in [Speed::Unpaced, Speed::Ratio(1.0), Speed::Ratio(1_000_000.0)] {
        assert_eq!(good.check(), Ok(good));
    }
    for bad in [0.0, -1.0, f64::NAN, f64::INFINITY, 1_000_000.5] {
        assert_eq!(Speed::Ratio(bad).check(), Err(ReplayError::InvalidSpeed));
    }
}

// --- SPEC-0067: the times of NMEA 2000 gateway lines ------------------------------------------------

fn raw(time: &str) -> String {
    format!("{time} R 09F80123 80 74 D2 1A 00 17 5B CA")
}

fn actisense(time: &str) -> String {
    format!("A{time} 23FF2 1F801 8074D21A00175BCA")
}

fn ikonvert(timer: &str) -> String {
    format!("!PDGY,129025,2,35,255,{timer},gHTSGgAXW8o=")
}

/// The offsets of these lines, and what was counted.
fn placed(lines: &[String]) -> (Vec<Duration>, LogStats) {
    let mut t = Timeline::new(ms(100));
    let offsets = lines.iter().map(|l| t.place(l.as_bytes())).collect();
    (offsets, t.stats())
}

#[test]
fn a_gateway_line_is_placed_by_its_own_time() {
    for lines in [
        ["17:33:21.108", "17:33:21.110", "17:33:23.608"].map(raw),
        ["173321.108", "173321.110", "173323.608"].map(actisense),
        ["100.108", "100.110", "102.608"].map(ikonvert),
    ] {
        let (offsets, stats) = placed(&lines);
        assert_eq!(offsets, [ms(0), ms(2), ms(2500)], "{lines:?}");
        assert_eq!(
            stats,
            LogStats {
                timed: 3,
                time_regressions: 0
            }
        );
    }
}

#[test]
fn a_clock_that_wraps_goes_on() {
    for lines in [
        [
            "23:59:59.900",
            "00:00:00.100",
            "23:59:59.950",
            "00:00:00.300",
        ]
        .map(raw),
        ["99999.900", "0.100", "99999.950", "0.300"].map(ikonvert),
    ] {
        let (offsets, stats) = placed(&lines);
        assert_eq!(offsets, [ms(0), ms(200), ms(200), ms(400)], "{lines:?}");
        assert_eq!(stats.time_regressions, 1);
    }
}

#[test]
fn a_step_of_more_than_a_minute_is_not_waited_for() {
    // Forward and back, as when a gateway gets the time from the bus.
    let lines = [
        "00:00:05.000",
        "14:32:00.000",
        "14:32:01.000",
        "09:00:00.000",
        "09:00:00.500",
    ];
    let (offsets, stats) = placed(&lines.map(raw));
    assert_eq!(offsets, [ms(0), ms(100), ms(1100), ms(1200), ms(1700)]);
    assert_eq!(stats.time_regressions, 0);
    // A minute exactly is waited for; a moment more is not.
    let (offsets, _) = placed(&["10:00:00.000", "10:01:00.000"].map(raw));
    assert_eq!(offsets, [ms(0), secs(60)]);
    let (offsets, _) = placed(&["10:00:00.000", "10:01:00.001"].map(raw));
    assert_eq!(offsets, [ms(0), ms(100)]);
    let (offsets, stats) = placed(&["10:01:00.000", "10:00:00.000"].map(raw));
    assert_eq!((offsets, stats.time_regressions), (vec![ms(0), ms(0)], 1));
}

#[test]
fn another_kind_of_time_starts_afresh_and_untimed_lines_add_no_drift() {
    let tagged = format!("{}{}", tag("c:1700000001000"), sentence("GPXXX,1"));
    let lines = [
        raw("10:00:00.000"),
        tagged,
        raw("10:00:30.000"),
        raw("10:00:31.000"),
        ikonvert("5.000"),
    ];
    let (offsets, _) = placed(&lines);
    assert_eq!(offsets, [ms(0), ms(100), ms(200), ms(1200), ms(1300)]);

    // A line with no time (a gateway's status) between timed ones does not slow the replay.
    let status = "$PDGY,000000,,,,,,".to_owned();
    let lines = [
        raw("10:00:00.000"),
        status.clone(),
        raw("10:00:01.000"),
        status,
        raw("10:00:02.000"),
    ];
    let (offsets, _) = placed(&lines);
    assert_eq!(offsets, [ms(0), ms(100), ms(1000), ms(1100), ms(2000)]);
}

#[test]
fn a_line_that_its_parser_refuses_has_no_time() {
    let lines = [
        raw("10:00:00.000"),
        "10:00:30.000 R".to_owned(),
        "A100030.000".to_owned(),
    ];
    let (offsets, stats) = placed(&lines);
    assert_eq!(offsets, [ms(0), ms(100), ms(200)]);
    assert_eq!(stats.timed, 1);
}

#[test]
fn a_timer_is_not_compared_with_a_time_of_day() {
    // Ten and a half seconds on the timer, after ten seconds past midnight: two different clocks.
    let (offsets, _) = placed(&[raw("00:00:10.000"), ikonvert("10.500")]);
    assert_eq!(offsets, [ms(0), ms(100)]);
}

// --- SPEC-0087, criterion 8: candump times -----------------------------------------------------------

fn candump(time: &str) -> String {
    format!("({time}) can0 09F80123#8074D21A00175BCA")
}

#[test]
fn a_candump_line_is_placed_by_its_own_time() {
    let lines = [
        "1676903040.575159",
        "1676903040.577159",
        "1676903043.075159",
    ]
    .map(candump);
    let (offsets, stats) = placed(&lines);
    assert_eq!(offsets, [ms(0), ms(2), ms(2500)]);
    assert_eq!((stats.timed, stats.time_regressions), (3, 0));
    let console = [
        " (000.000000)  can0  09F80123   [1]  00",
        " (000.250000)  can0  09F80123   [1]  00",
    ]
    .map(str::to_owned);
    assert_eq!(placed(&console).0, [ms(0), ms(250)]);
}

#[test]
fn a_candump_clock_that_is_set_is_not_waited_for() {
    // A computer without a clock battery starts in 1970 and jumps.
    let lines = [
        "5.000000",
        "1676903040.000000",
        "1676903041.000000",
        "1676903040.500000",
    ]
    .map(candump);
    let (offsets, stats) = placed(&lines);
    assert_eq!(offsets, [ms(0), ms(100), ms(1100), ms(1100)]);
    assert_eq!(stats.time_regressions, 1);
}

#[test]
fn a_candump_line_without_a_time_follows_by_the_default_gap() {
    let lines = ["  can0  09F80123   [1]  00"; 3].map(str::to_owned);
    let (offsets, stats) = placed(&lines);
    assert_eq!(offsets, [ms(0), ms(100), ms(200)]);
    assert_eq!(stats.timed, 0);
}

#[test]
fn a_candump_frame_of_another_protocol_is_placed_by_its_time_too() {
    let mut lines = vec![candump("100.000000")];
    lines.extend(["100.010000", "100.020000"].map(|time| format!("({time}) can0 6C0#C1187800")));
    lines.push(candump("100.030000"));
    assert_eq!(placed(&lines).0, [ms(0), ms(10), ms(20), ms(30)]);
}

// --- SPEC-0116: binary logs ---------------------------------------------------------------------

/// A binary frame with its marks and its checksum.
fn marked(mut frame: Vec<u8>) -> Vec<u8> {
    let sum = frame.iter().fold(0u8, |sum, b| sum.wrapping_add(*b));
    frame.push(sum.wrapping_neg());
    let mut out = vec![0x10, 0x02];
    for byte in frame {
        out.push(byte);
        if byte == 0x10 {
            out.push(byte);
        }
    }
    out.extend([0x10, 0x03]);
    out
}

/// A `0x93` frame of no data at this many milliseconds.
fn ngt_frame(millis: u32) -> Vec<u8> {
    let mut frame = vec![0x93, 11, 2, 1, 0xF8, 1, 255, 5];
    frame.extend(millis.to_le_bytes());
    frame.push(0);
    marked(frame)
}

/// A `0x95` frame at this 16 bit time.
fn raw_frame(millis: u16) -> Vec<u8> {
    let mut frame = vec![0x95, 6];
    frame.extend(millis.to_le_bytes());
    frame.extend(0x09F8_0100u32.to_le_bytes());
    marked(frame)
}

/// The pieces of a log and the milliseconds they are due.
fn cut_and_placed(bytes: &[u8]) -> Vec<(Vec<u8>, u128)> {
    let mut log = BinaryLog::new();
    let mut timeline = Timeline::new(DEFAULT_GAP);
    let mut pieces = Vec::new();
    for &byte in bytes {
        if let Some(piece) = log.push(byte) {
            let at = timeline.place_frame(piece.time);
            pieces.push((piece.bytes, at.as_millis()));
        }
    }
    if let Some(piece) = log.finish() {
        let at = timeline.place_frame(piece.time);
        pieces.push((piece.bytes, at.as_millis()));
    }
    pieces
}

// Criteria 4 and 6.
#[test]
fn a_binary_log_is_cut_after_each_frame_and_placed_by_its_time() {
    let status = marked(vec![0xA0, 0]);
    let log = [
        ngt_frame(5_000),
        status,
        ngt_frame(5_250),
        ngt_frame(6_000),
        vec![1, 2, 3],
    ]
    .concat();
    let pieces = cut_and_placed(&log);
    let bytes: Vec<u8> = pieces.iter().flat_map(|(bytes, _)| bytes.clone()).collect();
    assert_eq!(bytes, log, "nothing is changed or lost");
    let at: Vec<u128> = pieces.iter().map(|(_, at)| *at).collect();
    assert_eq!(at, [0, 0, 250, 1_000, 1_000]);
}

// Criterion 5.
#[test]
fn a_16_bit_time_that_wraps_goes_on() {
    let log = [
        raw_frame(65_000),
        raw_frame(65_500),
        raw_frame(400),
        raw_frame(300),
        raw_frame(900),
    ]
    .concat();
    let at: Vec<u128> = cut_and_placed(&log).iter().map(|(_, at)| *at).collect();
    assert_eq!(at, [0, 500, 936, 936, 1_436]);
}

// Criterion 4: an `.ebl` record is cut and timed as its frame.
#[test]
fn ebl_records_are_placed_by_their_frames() {
    let record = |millis: u16| {
        let mut out = vec![0x1B, 0x01, 0x07, 0x95, 6];
        out.extend(millis.to_le_bytes());
        out.extend(0x09F8_0100u32.to_le_bytes());
        out.extend([0x1B, 0x0A]);
        out
    };
    let pieces = cut_and_placed(&[record(10), record(40)].concat());
    assert_eq!(pieces, [(record(10), 0), (record(40), 30)]);
}

// Criterion 7.
#[test]
fn bytes_without_a_frame_are_passed_on_in_bounded_pieces() {
    let noise = vec![0x55; 5_000];
    let pieces = cut_and_placed(&noise);
    assert!(pieces.iter().all(|(bytes, _)| bytes.len() <= 1_024));
    assert_eq!(pieces.iter().map(|(b, _)| b.len()).sum::<usize>(), 5_000);
}

// Criterion 4: the 32 bit millisecond counter goes on when it wraps.
#[test]
fn a_32_bit_time_that_wraps_goes_on() {
    let log = [ngt_frame(u32::MAX - 99), ngt_frame(400)].concat();
    let at: Vec<u128> = cut_and_placed(&log).iter().map(|(_, at)| *at).collect();
    assert_eq!(at, [0, 500]);
}

// Criterion 4: timed frames and those that step back are counted.
#[test]
fn the_times_of_a_binary_log_are_counted() {
    let log = [1_000, 900, 2_000, 1_900, 3_000].map(ngt_frame).concat();
    let mut binary = BinaryLog::new();
    let mut timeline = Timeline::new(DEFAULT_GAP);
    for byte in log {
        if let Some(piece) = binary.push(byte) {
            timeline.place_frame(piece.time);
        }
    }
    let stats = timeline.stats();
    assert_eq!((stats.timed, stats.time_regressions), (5, 2));
}

// --- SPEC-0238, criterion 11: pacing by the times that sentences say --------------------------------

fn said(body: &str) -> String {
    format!("{}\r\n", sentence(body).trim_end())
}

fn offsets(log: &str) -> Vec<Duration> {
    let (records, _) = read_log(log.as_bytes(), DEFAULT_GAP);
    records.iter().map(|record| record.at).collect()
}

#[test]
fn the_lines_between_two_sentence_times_are_spread_evenly() {
    let log = [
        said("SDDPT,5.3,0.4,"),
        said("GPRMC,094737,A,5251.0093,N,00518.8170,E,5.6,230.5,200818,1.4,E,A"),
        said("SDDPT,5.4,0.4,"),
        // The same second, so nothing to spread by yet.
        said("GPZDA,094737.00,20,08,2018,00,00"),
        said("GPRMC,094740,A,5251.0093,N,00518.8170,E,5.6,230.5,200818,1.4,E,A"),
        said("SDDPT,5.6,0.4,"),
        // A clock set back, or a long hole, is not waited for.
        said("GPRMC,101500,A,5251.0093,N,00518.8170,E,5.6,230.5,200818,1.4,E,A"),
    ]
    .concat();
    assert_eq!(
        offsets(&log),
        [
            ms(0),
            ms(100),
            ms(1100),
            ms(2100),
            ms(3100),
            ms(3200),
            ms(3300)
        ]
    );
}

#[test]
fn a_bad_or_lost_sentence_time_keeps_the_default_gap() {
    let bad = "$GPRMC,094737,A*00\r\n".to_owned() + &said("GPRMC,996099,A") + &said("GPRMC,,V");
    assert_eq!(offsets(&bad), [ms(0), ms(100), ms(200)]);

    let mut lost = said("GPRMC,094737,A");
    for _ in 0..1001 {
        lost.push_str(&said("SDDPT,5.3,0.4,"));
    }
    assert_eq!(offsets(&lost).last(), Some(&ms(100_100)));
}

#[test]
fn a_log_with_times_on_its_lines_does_not_look_at_sentence_times() {
    let log = format!(
        "{}{}{}{}",
        tag("c:10"),
        said("GPRMC,094737,A"),
        said("GPRMC,094750,A"),
        said("GPRMC,094759,A"),
    );
    assert_eq!(offsets(&log), [ms(0), ms(100), ms(200)]);
}

#[test]
fn lines_still_held_at_the_end_of_a_log_are_placed() {
    let log = said("GPRMC,094737,A") + &said("SDDPT,5.3,0.4,") + &said("SDDPT,5.4,0.4,");
    assert_eq!(offsets(&log), [ms(0), ms(100), ms(200)]);
}

#[test]
fn once_a_line_has_a_time_of_its_own_sentence_times_are_never_looked_at() {
    let sentences = said("GPRMC,094737,A") + &said("SDDPT,5.3,0.4,") + &said("GPRMC,094750,A");
    let log = tag("c:10") + &said("SDDPT,5.3,0.4,") + &said("SDDPT,5.3,0.4,") + &sentences;
    assert_eq!(offsets(&log), [ms(0), ms(100), ms(200), ms(300), ms(400)]);

    // Also when the timed line is one that nothing may move.
    let mut pacer = Pacer::new(DEFAULT_GAP);
    pacer.push_now((tag("c:10") + &said("SDDPT,5.3,0.4,")).trim_end().into());
    for line in sentences.lines() {
        pacer.push(line.into());
    }
    pacer.finish();
    let at: Vec<_> = pacer.take().into_iter().map(|(at, _)| at).collect();
    assert_eq!(at, [ms(0), ms(100), ms(200), ms(300)]);
}

#[test]
fn a_placed_line_is_taken_once() {
    let mut pacer = Pacer::new(DEFAULT_GAP);
    assert!(pacer.take().is_empty());
    let line = said("SDDPT,5.3,0.4,").trim_end().as_bytes().to_vec();
    pacer.push(line.clone());
    assert_eq!(pacer.take(), [(ms(0), line)]);
    assert!(pacer.take().is_empty());
}

#[test]
fn as_many_lines_as_may_be_held_are_still_spread() {
    let log = said("GPRMC,094737,A")
        + &said("SDDPT,5.3,0.4,").repeat(MOST_HELD)
        + &said("GPRMC,094747,A");
    assert_eq!(offsets(&log).last(), Some(&ms(10_000)));
}

#[test]
fn only_rmc_and_zda_sentences_say_the_time_of_a_line() {
    let log = said("GPGGA,094737") + &said("GPGGA,094747");
    assert_eq!(offsets(&log), [ms(0), ms(100)]);
}

#[test]
fn the_last_time_of_a_day_is_a_time_and_nothing_past_it_is() {
    let two = |first: &str, second: &str| {
        offsets(&(said(&format!("GPRMC,{first},A")) + &said(&format!("GPRMC,{second},A"))))
    };
    assert_eq!(two("235958", "235959"), [ms(0), ms(1000)]);
    // An hour, a minute or a second that no clock shows paces nothing.
    assert_eq!(two("235959", "240000"), [ms(0), ms(100)]);
    assert_eq!(two("095959", "096000"), [ms(0), ms(100)]);
    assert_eq!(two("095959", "095960"), [ms(0), ms(100)]);
}

#[test]
fn a_sentence_says_a_time_of_day_to_the_millisecond() {
    let said_by = |body: &str| sentence_time(sentence(body).trim_end().as_bytes());
    assert_eq!(said_by("GPRMC,123456.789,A"), Some(ms(45_296_789)));
    assert_eq!(said_by("GPZDA,235959,31,12,2026"), Some(ms(86_399_000)));
    assert_eq!(said_by("GPRMC,000000.5,A"), Some(ms(500)));
    for none in [
        "GPRMC,240000,A",
        "GPRMC,006000,A",
        "GPRMC,000060,A",
        "GPRMC,1234567,A",
        "GPRMC,12345,A",
        "GPRMC,123456.7x,A",
        "GPRMC,,V",
        "GPGGA,123456",
        "PRMC,123456",
    ] {
        assert_eq!(said_by(none), None, "{none}");
    }
}

/// The `candump` lines, without times, of one NMEA 2000 message.
fn can_lines(pgn: u32, data: Vec<u8>) -> String {
    let message = crate::n2k::Message {
        pgn,
        priority: 3,
        source: 0x22,
        destination: None,
        time: None,
        data,
    };
    crate::n2k::fast::split(&message, crate::n2k::pgn::is_fast, 0)
        .unwrap()
        .iter()
        .map(|frame| {
            let data: String = frame.data().iter().map(|b| format!(" {b:02X}")).collect();
            format!(
                "  can0  {:08X}   [{}] {data}\r\n",
                frame.id().raw(),
                frame.data().len()
            )
        })
        .collect()
}

/// PGN 126992 saying this time of day, from this source (0 is GPS, 5 a crystal clock).
fn system_time(seconds: u32, source: u8) -> String {
    let mut data = vec![0x01, 0xF0 | source, 0x00, 0x4E];
    data.extend((seconds * 10_000).to_le_bytes());
    can_lines(126_992, data)
}

/// PGN 129029 saying this time of day; everything after it is not available.
fn gnss_position(seconds: u32) -> String {
    let mut data = vec![0x01, 0x00, 0x4E];
    data.extend((seconds * 10_000).to_le_bytes());
    data.resize(43, 0xFF);
    can_lines(129_029, data)
}

#[test]
fn nmea_2000_system_times_pace_a_log_without_line_times() {
    let depth = can_lines(
        128_267,
        vec![0x01, 0x10, 0x02, 0x00, 0x00, 0x00, 0x00, 0xFF],
    );
    let log = system_time(3600, 0) + &depth + &system_time(3603, 0);
    assert_eq!(offsets(&log), [ms(0), ms(1500), ms(3000)]);
}

#[test]
fn nmea_2000_positions_pace_by_the_frame_that_completes_them() {
    let first = gnss_position(3600);
    let second = gnss_position(3607);
    let frames = first.lines().count();
    assert!(frames > 1);
    let at = offsets(&(first + &second));
    // The first message ends where nothing was known yet; the second's frames share the step.
    assert_eq!(at[frames - 1], ms(100 * (frames as u64 - 1)));
    assert_eq!(at.last(), Some(&(at[frames - 1] + ms(7000))));
}

#[test]
fn a_crystal_clock_says_no_time() {
    let log = system_time(3600, 5) + &system_time(3603, 5);
    assert_eq!(offsets(&log), [ms(0), ms(100)]);
}
