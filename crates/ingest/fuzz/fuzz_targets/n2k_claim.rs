//! SPEC-0190, criterion 13: no sequence of frames panics the address claimer.

#![no_main]

use std::time::Duration;

use ingest::n2k::Message;
use ingest::n2k::claim::{Claimer, Identity};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let [a, b, c, address, rest @ ..] = data else {
        return;
    };
    let mut claimer = Claimer::new(Identity {
        unique: u32::from_le_bytes([*a, *b, *c, 0]),
        address: *address,
    });
    let mut now = Duration::ZERO;
    let _ = claimer.start(now);
    // Each step: how long passes, who says it, to whom, what, and its bytes.
    for step in rest.chunks(12) {
        let [wait, source, to, kind, payload @ ..] = step else {
            break;
        };
        now = now.saturating_add(Duration::from_millis(u64::from(*wait) * 100));
        let _ = claimer.tick(now);
        let pgn = match kind % 3 {
            0 => 59_904,
            1 => 60_928,
            _ => u32::from(*kind) * 521,
        };
        let _ = claimer.hear(
            now,
            &Message {
                pgn,
                priority: 6,
                source: *source,
                destination: (*to != 255).then_some(*to),
                time: None,
                data: payload.to_vec(),
            },
        );
        let _ = claimer.claim_again();
    }
});
