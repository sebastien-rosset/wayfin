//! Any sequence of reports, ticks and reads, in any order and with any times, must not panic,
//! must keep sequence numbers going up, and must never show a stale value as live
//! (SPEC-0006, criteria 3 and 17). The third key follows the second: their values must never come from
//! two devices (SPEC-0063, criterion 7).
#![no_main]

use std::time::Duration;

use libfuzzer_sys::fuzz_target;
use engine_api::{Context, Freshness, Key, Monotonic, Path, SourceId, Value};
use navcore::store::Config;
use navcore::store::PathConfig;
use navcore::store::Report;
use navcore::store::Store;

fuzz_target!(|data: &[u8]| {
    let keys: Vec<Key> = (0..3)
        .filter_map(|n| Key::own(&format!("fuzz.key{n}")).ok())
        .chain(
            Path::new("fuzz.other")
                .ok()
                .map(|path| Key::new(Context::Other("target".into()), path)),
        )
        .collect();
    // Two devices with two sources each, and enough others to fill a key (SPEC-0082).
    let sources: Vec<SourceId> = ["gps1:a", "gps1:b", "gps2:a", "gps2:b"]
        .into_iter()
        .map(SourceId::new)
        .chain((0..36).map(|n| SourceId::new(&format!("x{n}"))))
        .collect();
    // The first key has a priority list and a short timeout; the others use the defaults.
    let mut config = Config::new();
    if let (Some(first), Ok(path_config)) = (keys.first(), PathConfig::new(Duration::from_secs(2)))
    {
        config = config.with_path(
            first.clone(),
            path_config.with_priority(sources.iter().take(2).cloned().collect()),
        );
    }
    config = config.with_devices(vec!["gps1:".into(), "gps2:".into()]);
    let pair = keys.get(1).zip(keys.get(2));
    if let Some((leader, follower)) = pair {
        config = config
            .with_following(follower.clone(), leader.clone())
            .expect("a leader that follows nothing");
    }
    let mut store = Store::new(config);
    let cell = store.cell();
    let mut last_sequence = 0;
    // Each step is eight bytes: what to do, which key and source, a time and a value. The time is
    // usually a few minutes, sometimes anywhere in the range of `u64`.
    for step in data.chunks_exact(8) {
        let raw = u64::from(u16::from_le_bytes([step[2], step[3]]));
        let at = if step[6] & 7 == 0 {
            Monotonic::from_nanos(raw << 48)
        } else {
            Monotonic::from_millis(raw * 10)
        };
        let Some(key) = keys.get(usize::from(step[1] & 3)) else {
            continue;
        };
        // Half of the steps come from the four named sources.
        let which = if step[7] < 128 {
            usize::from(step[1] >> 2 & 3)
        } else {
            usize::from(step[7]) % sources.len()
        };
        let Some(source) = sources.get(which) else {
            continue;
        };
        match step[0] % 4 {
            0 => store.apply(
                at,
                key,
                source,
                Report::good(Value::Number(f64::from(step[4]) - f64::from(step[5]))),
            ),
            1 => store.apply(at, key, source, Report::NoValidData),
            2 => {
                if store.tick(at) {
                    let held = cell.load();
                    for key in &keys {
                        if let Some(reading) = held.get(key, at) {
                            assert_eq!(reading.freshness, Freshness::Fresh, "stale shown as live");
                        }
                    }
                    if let Some((leader, follower)) = pair
                        && let (Some(leading), Some(following)) =
                            (held.selected(leader), held.selected(follower))
                    {
                        assert_eq!(
                            leading.as_str().split(':').next(),
                            following.as_str().split(':').next(),
                            "two devices in one snapshot"
                        );
                    }
                }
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
