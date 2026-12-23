//! Any sequence of messages through one mapper: no panic, and no value that is not finite.
#![no_main]

use ingest::mapping::Origin;
use ingest::mapping::n2k::{Mapper, ROWS};
use ingest::n2k::Message;
use libfuzzer_sys::fuzz_target;
use navcore::store::{Monotonic, Report, Value};

fuzz_target!(|data: &[u8]| {
    let mut mapper = Mapper::new(Origin::new("fuzz"));
    // Each message is a row choice, an address, a time step, a length and that many payload bytes.
    let mut rest = data;
    let mut at = Monotonic::ZERO;
    while let [row, address, step, len, tail @ ..] = rest {
        let (payload, next) = tail.split_at(usize::from(*len).min(tail.len()));
        rest = next;
        at = at.plus(std::time::Duration::from_millis(u64::from(*step) * 100));
        let message = Message {
            pgn: ROWS[usize::from(*row) % ROWS.len()].pgn,
            priority: 2,
            source: *address,
            destination: None,
            time: None,
            data: payload.to_vec(),
        };
        for entry in mapper.entries(&message, at) {
            if let Report::Value {
                value: Value::Number(n),
                ..
            } = entry.report
            {
                assert!(n.is_finite());
            }
        }
    }
});
