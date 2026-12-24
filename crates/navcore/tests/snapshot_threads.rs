//! Threads and the snapshot cell (SPEC-0006, criterion 15). No test here sleeps for a result: each
//! one ends when a counted amount of work is done.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use engine_api::{Freshness, Key, Monotonic, SourceId, Value};
use navcore::store::Config;
use navcore::store::Report;
use navcore::store::Store;

const PUBLISHES: u64 = 2_000;
const READERS: u64 = 4;

fn number(reading: &engine_api::Reading) -> f64 {
    match reading.value {
        Value::Number(value) => value,
        Value::Position(_) | Value::Code(_) | Value::Time(_) => f64::NAN,
    }
}

/// The writer keeps two keys equal in every snapshot; a reader that ever sees them differ has seen
/// half of a publish.
#[test]
fn readers_see_whole_snapshots() {
    let mut store = Store::new(Config::new());
    let cell = store.cell();
    let x = Key::own("test.x").expect("a path");
    let y = Key::own("test.y").expect("a path");
    let source = SourceId::new("writer");
    let done = AtomicBool::new(false);
    let torn = AtomicU64::new(0);
    let reads = AtomicU64::new(0);

    std::thread::scope(|scope| {
        for _ in 0..READERS {
            scope.spawn(|| {
                while !done.load(Ordering::Acquire) {
                    let held = cell.load();
                    let now = held.published_at();
                    // Both keys are absent before the first publish, and present together after.
                    match (held.get(&x, now), held.get(&y, now)) {
                        (Some(a), Some(b)) => {
                            if number(&a) != number(&b) || a.freshness != Freshness::Fresh {
                                torn.fetch_add(1, Ordering::Relaxed);
                            }
                        }
                        (None, None) => {}
                        _ => {
                            torn.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                    reads.fetch_add(1, Ordering::Release);
                }
            });
        }
        // Do not start until every reader has read once, so the readers are running while the
        // writer publishes (a spawned thread may otherwise start after the writer is done).
        while reads.load(Ordering::Acquire) < READERS {
            std::thread::yield_now();
        }
        // Ticks are 60 ms apart in store time, so every tick publishes.
        for n in 0..PUBLISHES {
            let at = Monotonic::from_millis(n * 60);
            store.apply(at, &x, &source, Report::good(Value::Number(n as f64)));
            store.apply(at, &y, &source, Report::good(Value::Number(n as f64)));
            assert!(store.tick(at), "tick {n} publishes");
        }
        done.store(true, Ordering::Release);
    });

    assert_eq!(
        torn.load(Ordering::Relaxed),
        0,
        "a reader saw a half-written snapshot"
    );
    assert!(
        reads.load(Ordering::Relaxed) >= READERS,
        "the readers did run"
    );
    assert_eq!(cell.load().sequence(), PUBLISHES);
}

/// A reader that holds one snapshot for the whole test delays nothing, and the snapshot it holds
/// does not change.
#[test]
fn a_held_snapshot_blocks_nothing() {
    let mut store = Store::new(Config::new());
    let cell = store.cell();
    let key = Key::own("test.held").expect("a path");
    let source = SourceId::new("writer");
    store.apply(
        Monotonic::ZERO,
        &key,
        &source,
        Report::good(Value::Number(-1.0)),
    );
    assert!(store.tick(Monotonic::ZERO));
    let held = cell.load();
    let held_sequence = held.sequence();
    let released = AtomicBool::new(false);

    std::thread::scope(|scope| {
        let holder = scope.spawn(|| {
            // Holds the snapshot until the writer is done, then checks it did not change.
            while !released.load(Ordering::Acquire) {
                std::thread::yield_now();
            }
            let reading = held.get(&key, Monotonic::ZERO).expect("the held value");
            (held.sequence(), number(&reading))
        });
        let mut published = 0u64;
        for n in 1..=PUBLISHES {
            let at = Monotonic::from_millis(n * 60);
            store.apply(at, &key, &source, Report::good(Value::Number(n as f64)));
            if store.tick(at) {
                published += 1;
            }
        }
        released.store(true, Ordering::Release);
        assert_eq!(
            published, PUBLISHES,
            "every tick published, whatever the holder did"
        );
        let (sequence, value) = holder.join().expect("the holder did not panic");
        assert_eq!((sequence, value), (held_sequence, -1.0));
    });
    assert_eq!(cell.load().sequence(), 1 + PUBLISHES);
}
