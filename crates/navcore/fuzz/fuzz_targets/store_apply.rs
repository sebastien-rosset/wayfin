//! Any sequence of reports, ticks and reads, in any order and with any times, must not panic and
//! must keep sequence numbers going up (SPEC-0006, criterion 17).
#![no_main]

use libfuzzer_sys::fuzz_target;
use navcore::store::{Config, Key, Monotonic, Report, SourceId, Store, Value};

fuzz_target!(|data: &[u8]| {
    let keys: Vec<Key> = (0..4)
        .filter_map(|n| Key::own(&format!("fuzz.key{n}")).ok())
        .collect();
    let sources: Vec<SourceId> = (0..4)
        .map(|n| SourceId::new(&format!("source{n}")))
        .collect();
    let mut store = Store::new(Config::new());
    let cell = store.cell();
    let mut last_sequence = 0;
    // Each step is six bytes: what to do, which key and source, a time and a value.
    for step in data.chunks_exact(6) {
        let at = Monotonic::from_millis(u64::from(u16::from_le_bytes([step[2], step[3]])) * 10);
        let key = &keys[usize::from(step[1] & 3)];
        let source = &sources[usize::from(step[1] >> 2 & 3)];
        match step[0] % 4 {
            0 => store.apply(
                at,
                key,
                source,
                Report::good(Value::Number(f64::from(step[4]) - f64::from(step[5]))),
            ),
            1 => store.apply(at, key, source, Report::NoValidData),
            2 => {
                store.tick(at);
                let _ = store.drain_events();
            }
            _ => {
                let held = cell.load();
                let _ = held.get(key, at);
                let _ = held.sources(key, at);
            }
        }
        let sequence = cell.load().sequence();
        assert!(sequence >= last_sequence, "the sequence number went down");
        last_sequence = sequence;
    }
});
