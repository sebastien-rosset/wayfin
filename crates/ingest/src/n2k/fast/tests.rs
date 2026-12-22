//! Tests for SPEC-0024 criteria 5 to 12 (fast packets).
//!
//! The frames are built by `frames`, which follows the layout of criterion 5, so the assembler is
//! checked against the layout and not against itself.

use std::time::Duration;

use proptest::prelude::*;

use super::*;
use crate::n2k::{CanId, MAX_PAYLOAD_LEN};

/// The two PGNs these tests send as fast packets (129029 GNSS position, 126996 product information).
const FAST_A: u32 = 129_029;
const FAST_B: u32 = 126_996;
/// A PGN that is not a fast packet.
const SINGLE: u32 = 128_275;

fn is_fast(pgn: u32) -> bool {
    pgn == FAST_A || pgn == FAST_B
}

fn at(ms: u64) -> Duration {
    Duration::from_millis(ms)
}

fn can_id(pgn: u32, source: u8) -> CanId {
    let destination = (pgn >> 8 & 0xFF < 240).then_some(255);
    CanId::from_parts(3, pgn, source, destination).expect("an identifier")
}

fn frame(pgn: u32, source: u8, data: &[u8]) -> Frame {
    Frame::new(can_id(pgn, source), data).expect("a frame")
}

/// The frames of a message: sequence `seq` (0 to 7), padded with 0xFF to full frames.
fn frames(pgn: u32, source: u8, seq: u8, payload: &[u8]) -> Vec<Frame> {
    let mut out = Vec::new();
    let mut first = vec![seq << 5, payload.len() as u8];
    let head = payload.len().min(6);
    first.extend_from_slice(&payload[..head]);
    first.resize(8, 0xFF);
    out.push(frame(pgn, source, &first));
    let mut rest = &payload[head..];
    let mut counter = 1u8;
    while !rest.is_empty() {
        let take = rest.len().min(7);
        let mut data = vec![seq << 5 | counter];
        data.extend_from_slice(&rest[..take]);
        data.resize(8, 0xFF);
        out.push(frame(pgn, source, &data));
        rest = &rest[take..];
        counter += 1;
    }
    out
}

fn payload(len: usize) -> Vec<u8> {
    (0..len).map(|i| (i * 7 + 1) as u8).collect()
}

fn assembler() -> FastPacketAssembler {
    FastPacketAssembler::new(Limits::default(), is_fast)
}

fn message(r: Reassembled) -> Message {
    match r {
        Reassembled::Message(m) => m,
        other => panic!("expected a message, got {other:?}"),
    }
}

/// Pushes all frames; every one but the last must be pending, and the last gives the message.
fn assemble_all(a: &mut FastPacketAssembler, frames: &[Frame]) -> Message {
    let (last, before) = frames.split_last().expect("frames");
    for f in before {
        assert_eq!(a.push(at(0), *f), Reassembled::Pending);
    }
    message(a.push(at(0), *last))
}

// --- criteria 5 and 6 ---------------------------------------------------------------------------

#[test]
fn a_message_of_every_length_is_reassembled() {
    for len in 1..=MAX_PAYLOAD_LEN {
        let mut a = assembler();
        let p = payload(len);
        let m = assemble_all(&mut a, &frames(FAST_A, 0x23, 3, &p));
        assert_eq!(m.data, p, "{len}");
        assert_eq!(m.pgn, FAST_A);
        assert_eq!(m.source, 0x23);
        assert_eq!(m.priority, 3);
        assert_eq!(m.destination, None);
        assert_eq!(m.time, None);
        assert_eq!(a.open(), 0, "{len}");
    }
}

#[test]
fn a_message_of_six_bytes_or_less_completes_in_the_first_frame() {
    for len in 1..=6 {
        let mut a = assembler();
        let p = payload(len);
        let fs = frames(FAST_A, 1, 0, &p);
        assert_eq!(fs.len(), 1);
        assert_eq!(message(a.push(at(0), fs[0])).data, p, "{len}");
        assert_eq!(a.open(), 0);
    }
}

#[test]
fn the_padding_after_the_total_is_dropped() {
    // 8 bytes: 6 in the first frame, 2 in the second, then 5 bytes of padding.
    let mut a = assembler();
    let p = payload(8);
    let m = assemble_all(&mut a, &frames(FAST_A, 1, 0, &p));
    assert_eq!(m.data, p);
}

#[test]
fn the_last_frame_may_be_shorter_than_eight_bytes() {
    let mut a = assembler();
    let p = payload(9);
    let fs = frames(FAST_A, 1, 2, &p);
    assert_eq!(a.push(at(0), fs[0]), Reassembled::Pending);
    let last = fs[1].data();
    let short = frame(FAST_A, 1, &last[..4]);
    assert_eq!(message(a.push(at(0), short)).data, p);
}

#[test]
fn every_sequence_number_and_frame_counter_works() {
    for seq in 0..8u8 {
        let mut a = assembler();
        let p = payload(223);
        assert_eq!(assemble_all(&mut a, &frames(FAST_B, 9, seq, &p)).data, p);
    }
}

#[test]
fn the_addressed_form_keeps_its_destination() {
    // 126208 (NMEA command) is addressed and fast: the destination is in the identifier.
    fn fast(pgn: u32) -> bool {
        pgn == 126_208
    }
    let mut a = FastPacketAssembler::new(Limits::default(), fast);
    let id = CanId::from_parts(3, 126_208, 0x10, Some(0x22)).expect("id");
    let mut first = vec![0x20, 7];
    first.extend_from_slice(&[1, 2, 3, 4, 5, 6]);
    let second = [0x21, 7, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF];
    assert_eq!(
        a.push(at(0), Frame::new(id, &first).expect("f")),
        Reassembled::Pending
    );
    let m = message(a.push(at(0), Frame::new(id, &second).expect("f")));
    assert_eq!(m.data, vec![1, 2, 3, 4, 5, 6, 7]);
    assert_eq!(m.destination, Some(0x22));
    assert_eq!(m.pgn, 126_208);
}

// --- criterion 7 --------------------------------------------------------------------------------

#[test]
fn a_frame_of_a_single_frame_pgn_is_a_message_as_it_is() {
    let mut a = assembler();
    for data in [&[1u8][..], &[1, 2, 3, 4, 5, 6, 7, 8], &[0x20, 3, 1, 2, 3]] {
        let m = message(a.push(at(0), frame(SINGLE, 0x15, data)));
        assert_eq!(m.data, data);
        assert_eq!((m.pgn, m.source, m.priority), (SINGLE, 0x15, 3));
    }
    assert_eq!(a.open(), 0);
}

// --- criterion 8 --------------------------------------------------------------------------------

#[test]
fn messages_of_different_keys_are_reassembled_apart() {
    let mut a = assembler();
    let p1 = payload(20);
    let p2: Vec<u8> = payload(30).iter().map(|b| b ^ 0x55).collect();
    let p3 = payload(15);
    let f1 = frames(FAST_A, 1, 0, &p1);
    let f2 = frames(FAST_A, 2, 0, &p2);
    let f3 = frames(FAST_B, 1, 0, &p3);
    let mut done = Vec::new();
    let longest = f1.len().max(f2.len()).max(f3.len());
    for i in 0..longest {
        for fs in [&f1, &f2, &f3] {
            if let Some(f) = fs.get(i)
                && let Reassembled::Message(m) = a.push(at(0), *f)
            {
                done.push((m.pgn, m.source, m.data));
            }
        }
    }
    done.sort();
    let mut expected = vec![(FAST_A, 1, p1), (FAST_A, 2, p2), (FAST_B, 1, p3)];
    expected.sort();
    assert_eq!(done, expected);
    assert_eq!(a.counters(), Counters::default());
}

#[test]
fn the_destination_is_part_of_the_key() {
    fn fast(pgn: u32) -> bool {
        pgn == 126_208
    }
    let mut a = FastPacketAssembler::new(Limits::default(), fast);
    let to = |dest| CanId::from_parts(3, 126_208, 0x10, Some(dest)).expect("id");
    let first = |dest: u8, byte: u8| {
        Frame::new(to(dest), &[0x00, 7, byte, byte, byte, byte, byte, byte]).expect("f")
    };
    let second = |dest: u8, byte: u8| {
        Frame::new(to(dest), &[0x01, byte, byte, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF]).expect("f")
    };
    assert_eq!(a.push(at(0), first(1, 0xA1)), Reassembled::Pending);
    assert_eq!(a.push(at(0), first(2, 0xB2)), Reassembled::Pending);
    assert_eq!(a.open(), 2);
    let m2 = message(a.push(at(0), second(2, 0xB2)));
    assert_eq!(m2.destination, Some(2));
    assert_eq!(m2.data, vec![0xB2; 7]);
    let m1 = message(a.push(at(0), second(1, 0xA1)));
    assert_eq!(m1.destination, Some(1));
    assert_eq!(m1.data, vec![0xA1; 7]);
}

// --- criterion 9 --------------------------------------------------------------------------------

#[test]
fn a_new_first_frame_replaces_an_open_message() {
    let mut a = assembler();
    let old = frames(FAST_A, 1, 0, &payload(30));
    let new = frames(FAST_A, 1, 1, &payload(12));
    assert_eq!(a.push(at(0), old[0]), Reassembled::Pending);
    assert_eq!(a.push(at(0), old[1]), Reassembled::Pending);
    assert_eq!(a.push(at(0), new[0]), Reassembled::Pending);
    assert_eq!(a.counters().restarted, 1);
    assert_eq!(a.open(), 1);
    assert_eq!(message(a.push(at(0), new[1])).data, payload(12));
    // The frames of the dropped message that arrive late are orphans.
    assert_eq!(a.push(at(0), old[2]), Reassembled::Rejected(Reject::Orphan));
}

#[test]
fn a_first_frame_with_nothing_open_is_not_a_restart() {
    let mut a = assembler();
    let f = frames(FAST_A, 1, 0, &payload(30));
    assert_eq!(a.push(at(0), f[0]), Reassembled::Pending);
    assert_eq!(a.counters().restarted, 0);
}

// --- criteria 10 and 11 -------------------------------------------------------------------------

#[test]
fn a_frame_with_no_message_open_is_an_orphan() {
    let mut a = assembler();
    let f = frames(FAST_A, 1, 0, &payload(30));
    assert_eq!(a.push(at(0), f[1]), Reassembled::Rejected(Reject::Orphan));
    assert_eq!(a.push(at(0), f[2]), Reassembled::Rejected(Reject::Orphan));
    assert_eq!(a.counters().orphans, 2);
    assert_eq!(a.open(), 0);
}

#[test]
fn a_missing_frame_drops_the_message() {
    let mut a = assembler();
    let f = frames(FAST_A, 1, 0, &payload(30));
    assert_eq!(a.push(at(0), f[0]), Reassembled::Pending);
    // Frame 1 is lost: frame 2 is out of order and the message is gone.
    assert_eq!(
        a.push(at(0), f[2]),
        Reassembled::Rejected(Reject::OutOfOrder)
    );
    assert_eq!(a.counters().out_of_order, 1);
    assert_eq!(a.open(), 0);
    // So the frames that follow are orphans.
    assert_eq!(a.push(at(0), f[3]), Reassembled::Rejected(Reject::Orphan));
}

#[test]
fn a_repeated_frame_drops_the_message() {
    let mut a = assembler();
    let f = frames(FAST_A, 1, 0, &payload(30));
    assert_eq!(a.push(at(0), f[0]), Reassembled::Pending);
    assert_eq!(a.push(at(0), f[1]), Reassembled::Pending);
    assert_eq!(
        a.push(at(0), f[1]),
        Reassembled::Rejected(Reject::OutOfOrder)
    );
    assert_eq!(a.open(), 0);
}

#[test]
fn a_frame_of_another_sequence_drops_the_message() {
    let mut a = assembler();
    let mine = frames(FAST_A, 1, 2, &payload(30));
    let other = frames(FAST_A, 1, 5, &payload(30));
    assert_eq!(a.push(at(0), mine[0]), Reassembled::Pending);
    assert_eq!(
        a.push(at(0), other[1]),
        Reassembled::Rejected(Reject::OutOfOrder)
    );
    assert_eq!(a.open(), 0);
    assert_eq!(a.counters().out_of_order, 1);
}

#[test]
fn a_rejected_frame_leaves_the_other_messages_alone() {
    let mut a = assembler();
    let ours = frames(FAST_A, 1, 0, &payload(30));
    let theirs = frames(FAST_A, 2, 0, &payload(30));
    assert_eq!(a.push(at(0), ours[0]), Reassembled::Pending);
    assert_eq!(a.push(at(0), theirs[0]), Reassembled::Pending);
    assert_eq!(
        a.push(at(0), theirs[2]),
        Reassembled::Rejected(Reject::OutOfOrder)
    );
    assert_eq!(a.open(), 1);
    for f in &ours[1..ours.len() - 1] {
        assert_eq!(a.push(at(0), *f), Reassembled::Pending);
    }
    assert_eq!(
        message(a.push(at(0), *ours.last().expect("f"))).data,
        payload(30)
    );
}

#[test]
fn frames_that_cannot_be_part_of_a_message_are_invalid() {
    let invalid = |a: &mut FastPacketAssembler, data: &[u8]| {
        assert_eq!(
            a.push(at(0), frame(FAST_A, 1, data)),
            Reassembled::Rejected(Reject::Invalid),
            "{data:?}"
        );
    };
    let mut a = assembler();
    // Too short to hold the counter and the total.
    invalid(&mut a, &[]);
    invalid(&mut a, &[0x00]);
    // A total of 0 or above 223.
    invalid(&mut a, &[0x00, 0, 1, 2, 3, 4, 5, 6]);
    invalid(&mut a, &[0x00, 224, 1, 2, 3, 4, 5, 6]);
    invalid(&mut a, &[0x00, 255, 1, 2, 3, 4, 5, 6]);
    assert_eq!(a.counters().invalid, 5);
    assert_eq!(a.open(), 0);
    // 223 is the most.
    let mut a = assembler();
    assert_eq!(
        a.push(at(0), frame(FAST_A, 1, &[0x00, 223, 1, 2, 3, 4, 5, 6])),
        Reassembled::Pending
    );
}

#[test]
fn a_short_frame_that_is_not_the_last_drops_the_message() {
    let mut a = assembler();
    // A first frame of 5 bytes for a 20-byte message cannot be.
    assert_eq!(
        a.push(at(0), frame(FAST_A, 1, &[0x00, 20, 1, 2, 3])),
        Reassembled::Rejected(Reject::Invalid)
    );
    // Nor can a middle frame.
    let f = frames(FAST_A, 1, 0, &payload(30));
    assert_eq!(a.push(at(0), f[0]), Reassembled::Pending);
    let cut = frame(FAST_A, 1, &f[1].data()[..5]);
    assert_eq!(a.push(at(0), cut), Reassembled::Rejected(Reject::Invalid));
    assert_eq!(a.open(), 0);
    assert_eq!(a.counters().invalid, 2);
}

#[test]
fn an_invalid_frame_drops_an_open_message_of_its_key() {
    let mut a = assembler();
    let f = frames(FAST_A, 1, 0, &payload(30));
    assert_eq!(a.push(at(0), f[0]), Reassembled::Pending);
    assert_eq!(
        a.push(at(0), frame(FAST_A, 1, &[0x00])),
        Reassembled::Rejected(Reject::Invalid)
    );
    assert_eq!(a.open(), 0);
}

// --- criterion 12 -------------------------------------------------------------------------------

#[test]
fn a_message_that_stays_open_too_long_expires() {
    let mut a = assembler();
    let f = frames(FAST_A, 1, 0, &payload(30));
    assert_eq!(a.push(at(100), f[0]), Reassembled::Pending);
    assert_eq!(a.expire(at(1099)), 0);
    assert_eq!(a.open(), 1);
    // Exactly the timeout is not yet too long; past it is.
    assert_eq!(a.expire(at(1100)), 0);
    assert_eq!(a.expire(at(1101)), 1);
    assert_eq!(a.open(), 0);
    assert_eq!(a.counters().expired, 1);
}

#[test]
fn a_late_frame_finds_its_message_expired() {
    let mut a = assembler();
    let f = frames(FAST_A, 1, 0, &payload(30));
    assert_eq!(a.push(at(0), f[0]), Reassembled::Pending);
    assert_eq!(
        a.push(at(5000), f[1]),
        Reassembled::Rejected(Reject::Orphan)
    );
    assert_eq!(a.counters().expired, 1);
    assert_eq!(a.open(), 0);
}

#[test]
fn the_age_is_from_the_first_frame_not_the_last() {
    let mut a = assembler();
    let f = frames(FAST_A, 1, 0, &payload(60));
    assert_eq!(a.push(at(0), f[0]), Reassembled::Pending);
    assert_eq!(a.push(at(600), f[1]), Reassembled::Pending);
    assert_eq!(
        a.push(at(1200), f[2]),
        Reassembled::Rejected(Reject::Orphan)
    );
    assert_eq!(a.counters().expired, 1);
}

#[test]
fn the_oldest_message_is_dropped_when_the_assembler_is_full() {
    let limits = Limits {
        max_messages: 3,
        timeout: Duration::from_secs(10),
    };
    let mut a = FastPacketAssembler::new(limits, is_fast);
    let first: Vec<Vec<Frame>> = (1..=4u8)
        .map(|s| frames(FAST_A, s, 0, &payload(30)))
        .collect();
    for (i, fs) in first.iter().enumerate().take(3) {
        assert_eq!(a.push(at(i as u64), fs[0]), Reassembled::Pending);
    }
    assert_eq!(a.open(), 3);
    assert_eq!(a.push(at(3), first[3][0]), Reassembled::Pending);
    assert_eq!(a.open(), 3);
    assert_eq!(a.counters().evicted, 1);
    // Source 1 was the oldest: its next frame is an orphan; source 2's still works.
    assert_eq!(
        a.push(at(4), first[0][1]),
        Reassembled::Rejected(Reject::Orphan)
    );
    assert_eq!(a.push(at(4), first[1][1]), Reassembled::Pending);
}

#[test]
fn a_restart_does_not_need_room() {
    let limits = Limits {
        max_messages: 1,
        timeout: Duration::from_secs(10),
    };
    let mut a = FastPacketAssembler::new(limits, is_fast);
    let f = frames(FAST_A, 1, 0, &payload(30));
    assert_eq!(a.push(at(0), f[0]), Reassembled::Pending);
    assert_eq!(a.push(at(1), f[0]), Reassembled::Pending);
    assert_eq!(a.counters().evicted, 0);
    assert_eq!(a.counters().restarted, 1);
}

#[test]
fn the_default_limits_are_64_messages_and_one_second() {
    let l = Limits::default();
    assert_eq!(l.max_messages, 64);
    assert_eq!(l.timeout, Duration::from_secs(1));
}

#[test]
fn a_message_that_fits_in_one_frame_never_occupies_room() {
    let limits = Limits {
        max_messages: 1,
        timeout: Duration::from_secs(1),
    };
    let mut a = FastPacketAssembler::new(limits, is_fast);
    let long = frames(FAST_A, 1, 0, &payload(30));
    assert_eq!(a.push(at(0), long[0]), Reassembled::Pending);
    let short = frames(FAST_A, 2, 0, &payload(4));
    assert_eq!(message(a.push(at(0), short[0])).data, payload(4));
    assert_eq!(a.counters().evicted, 0);
    assert_eq!(a.open(), 1);
}

// --- criterion 17 -------------------------------------------------------------------------------

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn any_frames_never_panic_and_stay_bounded(
        frames in prop::collection::vec(
            (0u8..4, 0u8..3, prop::collection::vec(any::<u8>(), 0..=8), 0u64..3000),
            0..300
        )
    ) {
        let limits = Limits { max_messages: 8, timeout: Duration::from_millis(500) };
        let mut a = FastPacketAssembler::new(limits, is_fast);
        let mut now = 0u64;
        for (source, pgn, data, step) in frames {
            now += step;
            let pgn = [FAST_A, FAST_B, SINGLE][usize::from(pgn)];
            if let Reassembled::Message(m) = a.push(at(now), frame(pgn, source, &data)) {
                prop_assert!(m.data.len() <= MAX_PAYLOAD_LEN.max(8));
            }
            prop_assert!(a.open() <= 8);
            if now.is_multiple_of(7) {
                a.expire(at(now));
            }
        }
    }

    #[test]
    fn a_whole_message_is_always_reassembled(
        len in 1usize..=223,
        seq in 0u8..8,
        source in any::<u8>(),
    ) {
        let mut a = assembler();
        let p = payload(len);
        prop_assert_eq!(assemble_all(&mut a, &frames(FAST_B, source, seq, &p)).data, p);
    }
}
