//! SPEC-0020 criterion 30: reading a log and scheduling its records never panic. Run with
//! `cargo +nightly fuzz run replay_log` from `crates/ingest` (see ADR-0023).
//!
//! The first two bytes set the default gap (in ten-millisecond steps) and the speed; the rest is the
//! log. Every record is delivered once, in order, by the time a very late poll comes.

#![no_main]

use std::time::Duration;

use ingest::stream::replay::{BinaryLog, Replay, Speed, Timeline, read_log};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let [gap, speed, log @ ..] = data else {
        return;
    };
    let gap = Duration::from_millis(u64::from(*gap) * 10);
    // SPEC-0108 criterion 7: the same bytes as a binary log, which loses none of them.
    let mut binary = BinaryLog::new();
    let mut timeline = Timeline::new(gap);
    let mut pieces: Vec<_> = log.iter().filter_map(|&byte| binary.push(byte)).collect();
    pieces.extend(binary.finish());
    let mut before = Duration::ZERO;
    let mut length = 0;
    for piece in pieces {
        assert!(piece.bytes.len() <= 1024);
        length += piece.bytes.len();
        let at = timeline.place_frame(piece.time);
        assert!(at >= before);
        before = at;
    }
    assert_eq!(length, log.len());

    let (records, stats) = read_log(log, gap);
    assert!(stats.time_regressions <= stats.timed);
    assert!(records.windows(2).all(|pair| pair[0].at <= pair[1].at));

    let speed = match speed {
        0 => Speed::Unpaced,
        s => Speed::Ratio(f64::from(*s) / 16.0),
    };
    let total = records.len();
    let Ok(mut replay) = Replay::new(records, speed) else {
        return;
    };
    let mut delivered = 0;
    for step in [0, 1, 10, 1000] {
        replay.poll(Duration::from_secs(step), |_| delivered += 1);
        let _ = replay.next_due();
    }
    replay.poll(Duration::MAX, |_| delivered += 1);
    assert_eq!(delivered, total);
    assert!(replay.finished());
});
