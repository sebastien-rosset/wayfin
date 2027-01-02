//! Tests for SPEC-0192 criteria 1 to 7.

use std::time::Duration;

use proptest::prelude::*;

use super::*;
use crate::n2k::fast::{FastPacketAssembler, Limits, Reject};
use crate::n2k::{CanId, Message};

const DM1: u32 = 65_226;
/// An addressed PGN.
const REQUEST: u32 = 59_904;
const BAM: u8 = 32;
const RTS: u8 = 16;

fn at(ms: u64) -> Duration {
    Duration::from_millis(ms)
}

fn assembler() -> FastPacketAssembler {
    FastPacketAssembler::new(Limits::default(), |_| false)
}

fn frame(pgn: u32, source: u8, destination: u8, data: &[u8]) -> Frame {
    let id = CanId::from_parts(7, pgn, source, Some(destination)).expect("an identifier");
    Frame::new(id, data).expect("a frame")
}

fn payload(len: usize) -> Vec<u8> {
    (0..len).map(|i| (i % 251) as u8).collect()
}

fn announce(control: u8, source: u8, destination: u8, pgn: u32, size: usize) -> Frame {
    let [a, b, c, _] = pgn.to_le_bytes();
    let [low, high] = (size as u16).to_le_bytes();
    let packets = size.div_ceil(7) as u8;
    let data = [control, low, high, packets, 0xFF, a, b, c];
    frame(CONNECTION, source, destination, &data)
}

fn data(source: u8, destination: u8, bytes: &[u8]) -> Vec<Frame> {
    bytes
        .chunks(7)
        .zip(1u8..=255)
        .map(|(chunk, number)| {
            let mut out = vec![number];
            out.extend_from_slice(chunk);
            out.resize(8, 0xFF);
            frame(DATA, source, destination, &out)
        })
        .collect()
}

/// Feeds frames 10 ms apart from `start`; the messages that came out.
fn feed(
    assembler: &mut FastPacketAssembler,
    start: u64,
    frames: impl IntoIterator<Item = Frame>,
) -> Vec<Message> {
    frames
        .into_iter()
        .zip(0u64..)
        .filter_map(
            |(frame, n)| match assembler.push(at(start + 10 * n), frame) {
                Reassembled::Message(message) => Some(message),
                _ => None,
            },
        )
        .collect()
}

#[test]
fn a_broadcast_gives_one_message() {
    for len in [9, 14, 22, 223, 224, MAX_TRANSPORT_LEN] {
        let mut a = assembler();
        let mut frames = vec![announce(BAM, 3, 255, DM1, len)];
        frames.extend(data(3, 255, &payload(len)));
        let got = feed(&mut a, 0, frames);
        assert_eq!(got.len(), 1, "{len}");
        assert_eq!((got[0].pgn, got[0].source), (DM1, 3));
        assert_eq!((got[0].priority, got[0].destination), (7, None));
        assert_eq!(got[0].data, payload(len));
        assert_eq!(a.transport_open(), 0);
    }
}

#[test]
fn a_broadcast_of_an_addressed_group_is_for_everybody() {
    let mut a = assembler();
    let mut frames = vec![announce(BAM, 3, 255, REQUEST, 9)];
    frames.extend(data(3, 255, &payload(9)));
    assert_eq!(feed(&mut a, 0, frames)[0].destination, Some(255));
}

#[test]
fn a_request_to_send_gives_a_message_for_its_receiver() {
    for (pgn, destination) in [(REQUEST, Some(5)), (DM1, None)] {
        let mut a = assembler();
        let mut frames = vec![announce(RTS, 3, 5, pgn, 20)];
        frames.extend(data(3, 5, &payload(20)));
        let got = feed(&mut a, 0, frames);
        assert_eq!((got[0].pgn, got[0].destination), (pgn, destination));
    }
}

#[test]
fn frames_again_and_out_of_order_still_join() {
    let mut a = assembler();
    let d = data(3, 5, &payload(20));
    let cts = frame(CONNECTION, 5, 3, &[17, 2, 2, 0xFF, 0xFF, 0xCA, 0xFE, 0]);
    let frames = [announce(RTS, 3, 5, DM1, 20), d[0], d[0], d[2], cts, d[1]];
    let got = feed(&mut a, 0, frames);
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].data, payload(20));
}

// Criterion 3.
#[test]
fn a_broadcast_that_lost_a_frame_is_not_filled_from_the_next() {
    let mut a = assembler();
    let first = data(3, 255, &[1; 21]);
    let next = data(3, 255, &[2; 21]);
    // The second frame and the next announcement are lost.
    let frames = [
        announce(BAM, 3, 255, DM1, 21),
        first[0],
        first[2],
        next[0],
        next[1],
    ];
    assert!(feed(&mut a, 0, frames).is_empty());
    assert_eq!(a.counters().out_of_order, 1);
    assert_eq!(a.transport_open(), 0);
}

#[test]
fn transfers_are_apart_and_a_new_announcement_replaces_one() {
    let mut a = assembler();
    let one = data(3, 255, &payload(14));
    let two = data(4, 255, &[9; 14]);
    let other = data(3, 5, &[8; 14]);
    let frames = [
        announce(BAM, 3, 255, DM1, 14),
        announce(BAM, 4, 255, DM1, 14),
        announce(RTS, 3, 5, DM1, 14),
        one[0],
        two[0],
        other[0],
        other[1],
        two[1],
        one[1],
    ];
    let got = feed(&mut a, 0, frames);
    assert_eq!(
        got.iter().map(|m| m.data.clone()).collect::<Vec<_>>(),
        [vec![8; 14], vec![9; 14], payload(14)]
    );
    let mut again = vec![announce(BAM, 3, 255, DM1, 21), data(3, 255, &[1; 21])[0]];
    again.push(announce(BAM, 3, 255, DM1, 14));
    again.extend(data(3, 255, &[2; 14]));
    assert_eq!(feed(&mut a, 1000, again)[0].data, vec![2; 14]);
    assert_eq!(a.counters().restarted, 1);
}

#[test]
fn an_abort_from_either_end_or_an_early_acknowledgement_drops_it() {
    let control = |code, source, destination| {
        frame(
            CONNECTION,
            source,
            destination,
            &[code, 1, 0xFF, 0xFF, 0xFF, 0xCA, 0xFE, 0],
        )
    };
    for end in [control(255, 3, 5), control(255, 5, 3), control(19, 5, 3)] {
        let mut a = assembler();
        let d = data(3, 5, &payload(14));
        let frames = [announce(RTS, 3, 5, DM1, 14), d[0], end, d[1]];
        assert!(feed(&mut a, 0, frames).is_empty());
        assert_eq!(a.transport_open(), 0);
    }
    // An abort for another group leaves it.
    let mut a = assembler();
    let d = data(3, 5, &payload(14));
    let abort = frame(CONNECTION, 5, 3, &[255, 1, 0xFF, 0xFF, 0xFF, 0x00, 0xEF, 0]);
    let frames = [announce(RTS, 3, 5, DM1, 14), d[0], abort, d[1]];
    assert_eq!(feed(&mut a, 0, frames).len(), 1);
}

#[test]
fn a_bad_announcement_opens_nothing() {
    let raw = |data: [u8; 8], destination| frame(CONNECTION, 3, destination, &data);
    let bad = [
        announce(BAM, 3, 255, DM1, 8),
        announce(BAM, 3, 255, DM1, MAX_TRANSPORT_LEN + 1),
        raw([BAM, 14, 0, 3, 0xFF, 0xCA, 0xFE, 0], 255),
        announce(BAM, 3, 5, DM1, 14),
        announce(RTS, 3, 255, DM1, 14),
        raw([BAM, 14, 0, 2, 0xFF, 0, 0, 4], 255),
        announce(BAM, 3, 255, 0xEA05, 14),
        announce(BAM, 3, 255, CONNECTION, 14),
        announce(BAM, 3, 255, DATA, 14),
        frame(CONNECTION, 3, 255, &[BAM, 14, 0]),
    ];
    for announcement in bad {
        let mut a = assembler();
        assert_eq!(
            a.push(at(0), announcement),
            Reassembled::Rejected(Reject::Invalid),
            "{announcement:?}"
        );
        assert_eq!(a.transport_open(), 0);
    }
}

#[test]
fn a_bad_data_frame_drops_the_transfer_and_a_stray_one_is_counted() {
    let short = frame(DATA, 3, 255, &[1, 2, 3]);
    let zero = frame(DATA, 3, 255, &[0; 8]);
    let past = frame(DATA, 3, 255, &[3; 8]);
    for bad in [short, zero, past] {
        let mut a = assembler();
        a.push(at(0), announce(BAM, 3, 255, DM1, 14));
        assert_eq!(a.push(at(1), bad), Reassembled::Rejected(Reject::Invalid));
        assert_eq!(a.transport_open(), 0);
    }
    let mut a = assembler();
    let stray = data(3, 255, &payload(14))[0];
    assert_eq!(a.push(at(0), stray), Reassembled::Rejected(Reject::Orphan));
    assert_eq!(a.counters().orphans, 1);
}

#[test]
fn a_quiet_transfer_is_dropped_and_the_number_is_bounded() {
    let d = data(3, 255, &payload(14));
    for (gap, messages) in [(1250, 1), (1251, 0)] {
        let mut a = assembler();
        a.push(at(0), announce(BAM, 3, 255, DM1, 14));
        a.push(at(0), d[0]);
        let got = feed(&mut a, gap, [d[1]]);
        assert_eq!(got.len(), messages, "{gap}");
    }
    let mut a = assembler();
    for source in 0..=64u8 {
        a.push(at(u64::from(source)), announce(BAM, source, 255, DM1, 14));
    }
    assert_eq!(a.transport_open(), 64);
    assert_eq!(a.counters().evicted, 1);
    let first = data(0, 255, &payload(14))[0];
    assert_eq!(a.push(at(70), first), Reassembled::Rejected(Reject::Orphan));
    assert_eq!(a.expire(at(5000)), 64);
}

proptest! {
    // SPEC-0192, criterion 9; the fuzz target `n2k_lines` goes further.
    #[test]
    fn any_frames_of_the_protocol_keep_the_bounds(
        frames in prop::collection::vec(
            (any::<bool>(), 0..4u8, 0..4u8, prop::collection::vec(any::<u8>(), 0..=8)),
            0..200,
        )
    ) {
        let mut a = assembler();
        for (connection, source, destination, bytes) in frames {
            let pgn = if connection { CONNECTION } else { DATA };
            if let Reassembled::Message(message) =
                a.push(at(0), frame(pgn, source, destination, &bytes))
            {
                prop_assert!(message.data.len() <= MAX_TRANSPORT_LEN);
            }
            prop_assert!(a.transport_open() <= 64);
        }
    }
}

/// SPEC-0252, criterion 10: only a message too long for a frame and no longer than a transfer
/// holds is split.
#[test]
fn only_a_message_that_a_transfer_holds_is_split() {
    let split = |len: usize| {
        frames(&Message {
            pgn: 65_226,
            priority: 6,
            source: 1,
            destination: None,
            time: None,
            data: payload(len),
        })
        .is_some()
    };
    assert!(!split(MAX_FRAME_LEN));
    assert!(split(MAX_FRAME_LEN + 1));
    assert!(split(MAX_TRANSPORT_LEN));
    assert!(!split(MAX_TRANSPORT_LEN + 1));
}
