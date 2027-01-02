//! Tests for SPEC-0006 (the live data store). Times come from `Monotonic` values; a test never
//! sleeps. Every expected value is written out, not computed with the code under test.

use engine_api::{Context, InvalidPath, Path};
use proptest::prelude::*;

use super::*;

fn ms(millis: u64) -> Monotonic {
    Monotonic::from_millis(millis)
}

fn secs(seconds: u64) -> Monotonic {
    Monotonic::from_secs(seconds)
}

fn key(path: &str) -> Key {
    Key::own(path).expect("a valid path")
}

fn source(name: &str) -> SourceId {
    SourceId::new(name)
}

fn number(value: f64) -> Report {
    Report::good(Value::Number(value))
}

fn sog() -> Key {
    key("navigation.speedOverGround")
}

/// The value of a reading, which must be a number.
fn value_of(reading: &Reading) -> f64 {
    match reading.value {
        Value::Number(value) => value,
        Value::Position(_) | Value::Code(_) | Value::Time(_) => panic!("expected a number"),
    }
}

/// The snapshot a store has published.
fn snapshot(store: &Store) -> Arc<Snapshot> {
    store.cell().load()
}

/// A store whose key has the sources `names` in that priority order.
fn store_with_priority(path: &Key, names: &[&str]) -> Store {
    let config = Config::new().with_path(
        path.clone(),
        PathConfig::new(Duration::from_secs(5))
            .expect("a timeout")
            .with_priority(names.iter().map(|name| source(name)).collect()),
    );
    Store::new(config)
}

// Criterion 1.
#[test]
fn first_report_is_visible() {
    let mut store = Store::new(Config::new());
    store.apply(secs(10), &sog(), &source("A"), number(12.4));
    assert!(store.tick(secs(10)), "the first tick publishes");
    let reading = snapshot(&store).get(&sog(), secs(10)).expect("a value");
    assert_eq!(reading.value, Value::Number(12.4));
    assert_eq!(reading.source, source("A"));
    assert_eq!(reading.received, secs(10));
    assert_eq!(reading.quality, Quality::Good);
    assert_eq!(reading.freshness, Freshness::Fresh);
    assert_eq!(reading.age, Duration::ZERO);
    // Another vessel's key is not this vessel's key.
    let other = Key::new(
        Context::Other(Arc::from("urn:mrn:imo:mmsi:123456789")),
        Path::new("navigation.speedOverGround").expect("a path"),
    );
    assert!(snapshot(&store).get(&other, secs(10)).is_none());
}

// Criterion 2.
#[test]
fn snapshots_are_immutable() {
    let mut store = Store::new(Config::new());
    store.apply(secs(1), &sog(), &source("A"), number(1.0));
    store.tick(secs(1));
    let held = snapshot(&store);
    let before = held.get(&sog(), secs(1)).expect("a value");
    for step in 2..20 {
        store.apply(secs(step), &sog(), &source("A"), number(step as f64));
        store.apply(
            secs(step),
            &key("navigation.courseOverGroundTrue"),
            &source("A"),
            number(0.5),
        );
        store.apply(secs(step), &sog(), &source("B"), number(99.0));
        store.tick(secs(step));
    }
    assert_eq!(
        held.get(&sog(), secs(1)),
        Some(before),
        "a held snapshot never changes"
    );
    assert_eq!(
        held.len(),
        1,
        "no key appears in a snapshot that was published before it"
    );
    assert_eq!(held.sources(&sog(), secs(1)).len(), 1, "nor a source");
    let latest = snapshot(&store);
    assert_eq!(
        value_of(&latest.get(&sog(), secs(19)).expect("value")),
        19.0
    );
    assert_eq!(latest.len(), 2);
}

// Criterion 3.
#[test]
fn staleness_is_worked_out_at_read() {
    let mut store = Store::new(Config::new());
    store.apply(secs(10), &sog(), &source("A"), number(5.0));
    store.tick(secs(10));
    let held = snapshot(&store);
    let at = |instant| held.get(&sog(), instant).expect("a value");
    assert_eq!(at(ms(14_999)).freshness, Freshness::Fresh);
    assert_eq!(at(ms(14_999)).age, Duration::from_millis(4_999));
    // Exactly the timeout is still fresh: "older than the timeout" is stale.
    assert_eq!(at(secs(15)).freshness, Freshness::Fresh);
    assert_eq!(at(ms(15_001)).freshness, Freshness::Stale);
    assert_eq!(at(ms(15_001)).age, Duration::from_millis(5_001));
    // The same snapshot gives different answers at different times; nothing was published between.
    assert_eq!(snapshot(&store).sequence(), held.sequence());
    // A reader whose clock is before the arrival gets an age of zero, not a panic.
    assert_eq!(at(secs(9)).age, Duration::ZERO);
}

// Criterion 4.
#[test]
fn per_path_timeouts() {
    let slow = key("environment.water.temperature");
    let config = Config::new().with_path(
        sog(),
        PathConfig::new(Duration::from_secs(2)).expect("a timeout"),
    );
    let mut store = Store::new(config);
    store.apply(secs(0), &sog(), &source("A"), number(1.0));
    store.apply(secs(0), &slow, &source("A"), number(290.0));
    store.tick(secs(0));
    let held = snapshot(&store);
    assert_eq!(
        held.get(&sog(), ms(2_001)).expect("v").freshness,
        Freshness::Stale
    );
    assert_eq!(
        held.get(&slow, ms(2_001)).expect("v").freshness,
        Freshness::Fresh
    );
    assert_eq!(
        held.get(&slow, ms(5_001)).expect("v").freshness,
        Freshness::Stale
    );
}

#[test]
fn zero_timeout_is_rejected() {
    assert_eq!(PathConfig::new(Duration::ZERO), Err(ZeroDuration));
    assert_eq!(
        Config::new().with_default_timeout(Duration::ZERO),
        Err(ZeroDuration)
    );
    assert_eq!(
        Config::new().with_publish_interval(Duration::ZERO),
        Err(ZeroDuration)
    );
    assert!(
        Config::new()
            .with_default_timeout(Duration::from_nanos(1))
            .is_ok()
    );
}

/// One step of a scripted session, for the determinism and never-panics tests.
#[derive(Debug, Clone)]
enum Step {
    Apply {
        at: u64,
        key: usize,
        source: usize,
        report: Option<f64>,
    },
    Tick {
        at: u64,
    },
}

/// Times in nanoseconds: mostly a 30 s session, sometimes anything at all, so corrupted and
/// out-of-order timestamps are exercised (criterion 17).
fn time_strategy() -> impl Strategy<Value = u64> {
    prop_oneof![
        8 => (0u64..30_000).prop_map(|millis| millis * 1_000_000),
        1 => any::<u64>(),
    ]
}

fn step_strategy() -> impl Strategy<Value = Step> {
    prop_oneof![
        (
            time_strategy(),
            0usize..3,
            0usize..3,
            prop::option::of(-1.0e6f64..1.0e6)
        )
            .prop_map(|(at, key, source, report)| Step::Apply {
                at,
                key,
                source,
                report
            }),
        time_strategy().prop_map(|at| Step::Tick { at }),
    ]
}

/// Runs a script and returns everything observable: the events, every published sequence number,
/// the final readings of every key and the ignored count. After every tick that publishes it also
/// checks that nothing stale is shown as live: a key that has a value has a selected source whose
/// health is good and whose reading is fresh at the tick's time.
fn run(steps: &[Step]) -> (Vec<SourceChanged>, Vec<u64>, Vec<Vec<SourceReading>>, u64) {
    let keys = [key("a.b"), key("a.c"), key("d.e")];
    let sources = [source("A"), source("B"), source("C")];
    let mut store = Store::new(Config::new());
    let mut events = Vec::new();
    let mut sequences = Vec::new();
    for step in steps {
        match step {
            Step::Apply {
                at,
                key,
                source,
                report,
            } => {
                let report = report.map_or(Report::NoValidData, number);
                store.apply(
                    Monotonic::from_nanos(*at),
                    &keys[*key],
                    &sources[*source],
                    report,
                );
            }
            Step::Tick { at } => {
                let now = Monotonic::from_nanos(*at);
                if store.tick(now) {
                    sequences.push(snapshot(&store).sequence());
                    let held = snapshot(&store);
                    for key in &keys {
                        if let Some(reading) = held.get(key, now) {
                            assert_eq!(reading.freshness, Freshness::Fresh, "{key:?} at {now:?}");
                            let all = held.sources(key, now);
                            let chosen =
                                all.iter().find(|s| s.selected).expect("a selected source");
                            assert_eq!(chosen.health, SourceHealth::Good);
                            assert_eq!(chosen.source, reading.source);
                        }
                    }
                }
                events.extend(store.drain_events());
            }
        }
    }
    let held = snapshot(&store);
    let readings = keys.iter().map(|k| held.sources(k, secs(40))).collect();
    (events, sequences, readings, store.ignored())
}

// Criterion 5.
proptest! {
    #[test]
    fn replay_is_deterministic(steps in prop::collection::vec(step_strategy(), 0..60)) {
        prop_assert_eq!(run(&steps), run(&steps));
    }

    // Criterion 17: no sequence of reports, ticks and reads panics, whatever the times (including
    // times at the ends of the range), the sequence numbers that were published only go up, and
    // `run` checks after every publish that no stale value is shown as live (criterion 3).
    #[test]
    fn never_panics_on_any_sequence(steps in prop::collection::vec(step_strategy(), 0..80)) {
        let (_, sequences, _, _) = run(&steps);
        prop_assert!(sequences.windows(2).all(|pair| pair[0] < pair[1]));
    }
}

// Criterion 17: a time far ahead of the store's clock keeps nothing alive.
#[test]
fn a_time_from_the_future_is_ignored_or_never_fresh() {
    let far = Monotonic::from_nanos(u64::MAX);
    // After the first tick a report far ahead of it is ignored and counted.
    let mut store = Store::new(Config::new());
    store.apply(secs(1), &sog(), &source("A"), number(1.0));
    store.tick(secs(1));
    store.apply(far, &sog(), &source("A"), number(9.0));
    assert_eq!(store.ignored(), 1);
    store.apply(secs(2), &sog(), &source("A"), number(2.0));
    assert_eq!(store.ignored(), 1, "the source is not deaf afterwards");
    // A report within the allowed distance is accepted.
    store.apply(secs(11), &sog(), &source("A"), number(3.0));
    assert_eq!(store.ignored(), 1);
    // Before any tick there is nothing to compare with, so the report is kept; but a reader never
    // sees it as fresh, and the source is never selected, so a bad clock does not keep it alive.
    let mut store = Store::new(Config::new());
    store.apply(far, &sog(), &source("A"), number(9.0));
    store.tick(secs(100));
    let held = snapshot(&store);
    assert_eq!(held.get(&sog(), secs(100)), None);
    let all = held.sources(&sog(), secs(100));
    let only = all[0].reading.as_ref().expect("the reading is listed");
    assert_eq!(only.freshness, Freshness::Stale);
    // The limit is exact: 10 s ahead of the latest tick is accepted, one nanosecond more is not.
    let mut store = Store::new(Config::new());
    store.tick(secs(5));
    store.apply(secs(15), &sog(), &source("A"), number(1.0));
    assert_eq!(store.ignored(), 0);
    store.apply(
        Monotonic::from_nanos(15_000_000_001),
        &sog(),
        &source("B"),
        number(1.0),
    );
    assert_eq!(store.ignored(), 1);
    // The distance is configurable, and zero means no report may be ahead of the latest tick.
    let mut store = Store::new(Config::new().with_max_future(Duration::ZERO));
    store.tick(secs(5));
    store.apply(secs(6), &sog(), &source("A"), number(1.0));
    assert_eq!(store.ignored(), 1);
    store.apply(secs(5), &sog(), &source("A"), number(1.0));
    assert_eq!(store.ignored(), 1);
}

// Decision 5: a source that was silent for longer than the timeout is not "continuously usable"
// just because no tick saw the gap.
#[test]
fn a_gap_between_ticks_restarts_the_failback_time() {
    let mut store = store_with_priority(&sog(), &["A", "B"]);
    store.apply(secs(0), &sog(), &source("A"), Report::NoValidData);
    store.apply(secs(0), &sog(), &source("B"), number(2.0));
    store.tick(secs(0));
    assert_eq!(snapshot(&store).selected(&sog()), Some(&source("B")));
    // A comes back, and is seen usable once at 0.3 s; then no tick runs for 8.7 s.
    store.apply(ms(200), &sog(), &source("A"), number(1.0));
    store.tick(ms(300));
    let _ = store.drain_events();
    for second in 9..=13 {
        store.apply(secs(second), &sog(), &source("A"), number(1.0));
        store.apply(secs(second), &sog(), &source("B"), number(2.0));
        tick_through(&mut store, second * 1000 + 100, second * 1000 + 900);
        assert!(store.drain_events().is_empty(), "at {second} s");
    }
    store.apply(secs(14), &sog(), &source("A"), number(1.0));
    store.apply(secs(14), &sog(), &source("B"), number(2.0));
    tick_through(&mut store, 14_000, 14_900);
    let events = store.drain_events();
    assert_eq!(events.len(), 1, "{events:?}");
    assert_eq!(
        (events[0].reason, events[0].at),
        (ChangeReason::Failback, ms(14_100))
    );
}

// The gap rule is exact: a source silent for exactly the timeout is still "continuously usable".
#[test]
fn a_gap_of_exactly_the_timeout_does_not_restart_the_failback_time() {
    let mut store = store_with_priority(&sog(), &["A", "B"]);
    store.apply(secs(0), &sog(), &source("A"), Report::NoValidData);
    store.apply(secs(0), &sog(), &source("B"), number(2.0));
    store.tick(secs(0));
    // A is usable from 1 s on; it speaks again exactly 5 s later, which is not a gap longer than the
    // timeout, so the failback time (5 s) is over at 6 s.
    store.apply(secs(1), &sog(), &source("A"), number(1.0));
    for second in 1..=5 {
        store.apply(secs(second), &sog(), &source("B"), number(2.0));
        tick_through(&mut store, second * 1000, second * 1000 + 900);
    }
    let _ = store.drain_events();
    store.apply(secs(6), &sog(), &source("A"), number(1.0));
    store.apply(secs(6), &sog(), &source("B"), number(2.0));
    store.tick(secs(6));
    let events = store.drain_events();
    assert_eq!(events.len(), 1, "{events:?}");
    assert_eq!(
        (events[0].reason, events[0].at),
        (ChangeReason::Failback, secs(6))
    );
}

// A source that appears later, and is better, takes over only after the failback time; one that is
// not on the list never does.
#[test]
fn a_better_source_that_arrives_later_waits_for_the_failback_time() {
    let mut store = store_with_priority(&sog(), &["A", "B"]);
    for second in 0..=9 {
        store.apply(secs(second), &sog(), &source("B"), number(2.0));
        store.apply(secs(second), &sog(), &source("Z"), number(3.0));
        tick_through(&mut store, second * 1000, second * 1000 + 900);
    }
    let _ = store.drain_events();
    assert_eq!(snapshot(&store).selected(&sog()), Some(&source("B")));
    for second in 10..=15 {
        store.apply(secs(second), &sog(), &source("A"), number(1.0));
        store.apply(secs(second), &sog(), &source("B"), number(2.0));
        store.apply(secs(second), &sog(), &source("Z"), number(3.0));
        tick_through(&mut store, second * 1000, second * 1000 + 900);
    }
    let events = store.drain_events();
    assert_eq!(events.len(), 1, "{events:?}");
    assert_eq!(events[0].to, Some(source("A")));
    assert_eq!(events[0].reason, ChangeReason::Failback);
    assert_eq!(events[0].at, secs(15));
}

// Criterion 6.
#[test]
fn priority_and_visible_alternatives() {
    let mut store = store_with_priority(&sog(), &["A", "B"]);
    store.apply(secs(1), &sog(), &source("B"), number(2.0));
    store.apply(secs(1), &sog(), &source("A"), number(1.0));
    store.tick(secs(1));
    let held = snapshot(&store);
    let reading = held.get(&sog(), secs(1)).expect("value");
    assert_eq!((value_of(&reading), reading.source), (1.0, source("A")));
    let all = held.sources(&sog(), secs(1));
    assert_eq!(all.len(), 2);
    let b = all
        .iter()
        .find(|s| s.source == source("B"))
        .expect("B is listed");
    assert!(!b.selected);
    assert_eq!(b.health, SourceHealth::Good);
    assert_eq!(value_of(b.reading.as_ref().expect("B's reading")), 2.0);
    assert!(
        all.iter()
            .find(|s| s.source == source("A"))
            .expect("A")
            .selected
    );
}

/// A store with A (best) and B, both reporting every second up to `until` seconds, ticked every
/// 100 ms. Returns the store with the initial events drained.
fn two_sources_until(until: u64) -> Store {
    let mut store = store_with_priority(&sog(), &["A", "B"]);
    for second in 0..=until {
        store.apply(secs(second), &sog(), &source("A"), number(1.0));
        store.apply(secs(second), &sog(), &source("B"), number(2.0));
        tick_through(&mut store, second * 1000, second * 1000 + 900);
    }
    let _ = store.drain_events();
    store
}

/// Ticks every 100 ms from `from_ms` to `to_ms`.
fn tick_through(store: &mut Store, from_ms: u64, to_ms: u64) {
    let mut at = from_ms;
    while at <= to_ms {
        store.tick(ms(at));
        at += 100;
    }
}

// Criterion 7.
#[test]
fn failover_on_timeout() {
    let mut store = two_sources_until(3);
    // A falls silent after 3 s; B keeps reporting.
    for second in 4..=9 {
        store.apply(secs(second), &sog(), &source("B"), number(2.0));
        tick_through(&mut store, second * 1000, second * 1000 + 900);
    }
    let events = store.drain_events();
    assert_eq!(events.len(), 1, "{events:?}");
    let event = &events[0];
    assert_eq!(event.key, sog());
    assert_eq!(event.from, Some(source("A")));
    assert_eq!(event.to, Some(source("B")));
    assert_eq!(event.reason, ChangeReason::Timeout);
    // A's last report was at 3 s, so it times out after 8 s and the tick at 8.1 s finds it.
    assert_eq!(event.at, ms(8_100));
    let reading = snapshot(&store).get(&sog(), secs(9)).expect("value");
    assert_eq!((value_of(&reading), reading.source), (2.0, source("B")));
}

// Criterion 8.
#[test]
fn void_source_fails_at_once() {
    let mut store = two_sources_until(3);
    store.apply(ms(4_000), &sog(), &source("A"), Report::NoValidData);
    store.tick(ms(4_050));
    let events = store.drain_events();
    assert_eq!(events.len(), 1, "{events:?}");
    assert_eq!(events[0].reason, ChangeReason::NoValidData);
    assert_eq!(events[0].at, ms(4_050));
    assert_eq!(
        (events[0].from.clone(), events[0].to.clone()),
        (Some(source("A")), Some(source("B")))
    );
    let held = snapshot(&store);
    let reading = held.get(&sog(), ms(4_050)).expect("value");
    assert_eq!(reading.source, source("B"));
    // A's earlier value is not the key's value, and is still listed, marked.
    let a = held
        .sources(&sog(), ms(4_050))
        .into_iter()
        .find(|s| s.source == source("A"))
        .expect("A");
    assert_eq!(a.health, SourceHealth::NoValidData);
    assert!(!a.selected);
    assert_eq!(value_of(a.reading.as_ref().expect("A's last reading")), 1.0);
    // A source that was never valid is listed with no reading.
    store.apply(ms(4_100), &sog(), &source("C"), Report::NoValidData);
    store.tick(ms(4_200));
    let c = snapshot(&store)
        .sources(&sog(), ms(4_200))
        .into_iter()
        .find(|s| s.source == source("C"))
        .expect("C");
    assert_eq!((c.reading, c.health), (None, SourceHealth::NoValidData));
}

// Criterion 9.
#[test]
fn failback_needs_the_hysteresis_time() {
    let mut store = two_sources_until(3);
    // A fails at once and B takes over.
    store.apply(secs(4), &sog(), &source("A"), Report::NoValidData);
    tick_through(&mut store, 4_000, 4_900);
    assert_eq!(snapshot(&store).selected(&sog()), Some(&source("B")));
    let _ = store.drain_events();
    // A recovers at 20 s and reports every second; B keeps reporting too.
    for second in 5..=19 {
        store.apply(secs(second), &sog(), &source("B"), number(2.0));
        tick_through(&mut store, second * 1000, second * 1000 + 900);
    }
    assert!(store.drain_events().is_empty());
    for second in 20..=24 {
        store.apply(secs(second), &sog(), &source("A"), number(1.0));
        store.apply(secs(second), &sog(), &source("B"), number(2.0));
        tick_through(&mut store, second * 1000, second * 1000 + 900);
    }
    // 4.9 s after the first good report at 20 s: still B, no event.
    assert_eq!(snapshot(&store).selected(&sog()), Some(&source("B")));
    assert!(store.drain_events().is_empty());
    store.apply(secs(25), &sog(), &source("A"), number(1.0));
    store.apply(secs(25), &sog(), &source("B"), number(2.0));
    tick_through(&mut store, 25_000, 25_900);
    let events = store.drain_events();
    assert_eq!(events.len(), 1, "{events:?}");
    assert_eq!(events[0].reason, ChangeReason::Failback);
    assert_eq!(
        (events[0].from.clone(), events[0].to.clone()),
        (Some(source("B")), Some(source("A")))
    );
    assert_eq!(events[0].at, secs(25));
    assert_eq!(snapshot(&store).selected(&sog()), Some(&source("A")));
}

#[test]
fn flapping_source_never_switches() {
    let mut store = two_sources_until(3);
    store.apply(secs(4), &sog(), &source("A"), Report::NoValidData);
    tick_through(&mut store, 4_000, 4_900);
    let _ = store.drain_events();
    // A alternates good and bad every second for 40 s; B keeps reporting.
    for second in 5..=45 {
        store.apply(secs(second), &sog(), &source("B"), number(2.0));
        let report = if second % 2 == 0 {
            number(1.0)
        } else {
            Report::NoValidData
        };
        store.apply(secs(second), &sog(), &source("A"), report);
        tick_through(&mut store, second * 1000, second * 1000 + 900);
        assert_eq!(
            snapshot(&store).selected(&sog()),
            Some(&source("B")),
            "at {second} s"
        );
    }
    assert!(store.drain_events().is_empty());
}

// Criterion 10.
#[test]
fn no_usable_source_means_no_value() {
    let mut store = two_sources_until(3);
    // B says it has no valid data; A falls silent. Nothing is usable.
    store.apply(secs(4), &sog(), &source("B"), Report::NoValidData);
    tick_through(&mut store, 4_000, 9_000);
    let held = snapshot(&store);
    assert_eq!(held.get(&sog(), secs(9)), None);
    assert_eq!(held.selected(&sog()), None);
    // The change to "no source" is one event, with `to: None`. Which source was selected before it
    // does not matter here: A timed out, or B said it has no data, whichever the tick found first.
    let events = store.drain_events();
    let last = events.last().expect("an event");
    assert_eq!(last.to, None);
    assert_eq!(
        events.iter().filter(|e| e.to.is_none()).count(),
        1,
        "{events:?}"
    );
}

// Criterion 11.
#[test]
fn single_source_has_no_failover() {
    let mut store = Store::new(Config::new());
    store.apply(secs(1), &sog(), &source("A"), number(3.0));
    tick_through(&mut store, 1_000, 5_000);
    let _ = store.drain_events();
    assert_eq!(snapshot(&store).selected(&sog()), Some(&source("A")));
    tick_through(&mut store, 5_100, 9_000);
    let events = store.drain_events();
    assert_eq!(events.len(), 1, "{events:?}");
    assert_eq!(events[0].to, None);
    assert_eq!(events[0].reason, ChangeReason::Timeout);
    // The key has no value, but the source's last reading stays visible, stale, with its age.
    let held = snapshot(&store);
    assert_eq!(held.get(&sog(), secs(9)), None);
    let only = held.sources(&sog(), secs(9));
    assert_eq!(only.len(), 1);
    let reading = only[0].reading.as_ref().expect("the last reading");
    assert_eq!(
        (value_of(reading), reading.freshness),
        (3.0, Freshness::Stale)
    );
    assert_eq!(reading.age, Duration::from_secs(8));
    // No further event while it stays silent.
    tick_through(&mut store, 9_100, 12_000);
    assert!(store.drain_events().is_empty());
    // When it speaks again it is selected again, and that is an event too.
    store.apply(secs(13), &sog(), &source("A"), number(4.0));
    tick_through(&mut store, 13_000, 13_300);
    let events = store.drain_events();
    assert_eq!(events.len(), 1, "{events:?}");
    assert_eq!(
        (
            events[0].from.clone(),
            events[0].to.clone(),
            events[0].reason
        ),
        (None, Some(source("A")), ChangeReason::Selected)
    );
}

// Criterion 12.
#[test]
fn unlisted_and_unconfigured_sources() {
    // Listed: only A may be selected; C reports and is kept.
    let mut store = store_with_priority(&sog(), &["A"]);
    store.apply(secs(1), &sog(), &source("C"), number(7.0));
    store.tick(secs(1));
    assert_eq!(
        snapshot(&store).selected(&sog()),
        None,
        "an unlisted source is never selected"
    );
    assert_eq!(snapshot(&store).get(&sog(), secs(1)), None);
    assert_eq!(snapshot(&store).sources(&sog(), secs(1)).len(), 1);
    store.apply(secs(2), &sog(), &source("A"), number(1.0));
    store.tick(secs(2));
    assert_eq!(snapshot(&store).selected(&sog()), Some(&source("A")));
    // No list: the first source to report is first in line, and keeps its place.
    let mut store = Store::new(Config::new());
    store.apply(secs(1), &sog(), &source("B"), number(2.0));
    store.apply(secs(1), &sog(), &source("A"), number(1.0));
    store.tick(secs(1));
    assert_eq!(snapshot(&store).selected(&sog()), Some(&source("B")));
}

// Criterion 13.
#[test]
fn publish_is_rate_limited_and_idle_publishes_nothing() {
    let mut store = Store::new(Config::new());
    store.apply(ms(0), &sog(), &source("A"), number(1.0));
    assert!(store.tick(ms(0)));
    let first = snapshot(&store);
    // Many reports inside one interval: no snapshot until the interval has passed.
    for step in 1..=40 {
        store.apply(ms(step), &sog(), &source("A"), number(step as f64));
        assert!(!store.tick(ms(step)), "at {step} ms");
    }
    assert!(Arc::ptr_eq(&first, &snapshot(&store)));
    assert!(store.tick(ms(50)), "the interval has passed");
    let second = snapshot(&store);
    assert_eq!(value_of(&second.get(&sog(), ms(50)).expect("v")), 40.0);
    // Nothing changed: nothing is published, and readers keep the same Arc.
    for at in [100, 200, 300, 1_000] {
        assert!(!store.tick(ms(at)), "idle at {at} ms");
    }
    assert!(Arc::ptr_eq(&second, &snapshot(&store)));
}

// Criterion 14.
#[test]
fn sequence_numbers_never_go_down() {
    let mut store = Store::new(Config::new());
    let cell = store.cell();
    assert_eq!(cell.load().sequence(), 0);
    let mut last = 0;
    for step in 0..50u64 {
        store.apply(ms(step * 60), &sog(), &source("A"), number(step as f64));
        assert!(store.tick(ms(step * 60)));
        let now = cell.load().sequence();
        assert!(now > last, "{now} after {last}");
        last = now;
        assert_eq!(
            cell.load().sequence(),
            now,
            "a second load does not go down"
        );
    }
    assert_eq!(last, 50);
}

// Criterion 17: time going backwards is ignored and counted.
#[test]
fn time_going_backwards_is_ignored_and_counted() {
    let mut store = Store::new(Config::new());
    store.apply(secs(10), &sog(), &source("A"), number(1.0));
    store.apply(secs(5), &sog(), &source("A"), number(2.0));
    assert_eq!(store.ignored(), 1);
    store.tick(secs(10));
    assert_eq!(
        value_of(&snapshot(&store).get(&sog(), secs(10)).expect("v")),
        1.0
    );
    assert!(
        !store.tick(secs(9)),
        "a tick before the previous one does nothing"
    );
    assert_eq!(store.ignored(), 2);
    // Another source has its own time.
    store.apply(secs(6), &sog(), &source("B"), number(3.0));
    assert_eq!(store.ignored(), 2);
}

#[test]
fn paths_are_checked() {
    for good in [
        "navigation.speedOverGround",
        "a",
        "electrical.batteries.0.voltage",
        "a_b-c.d",
    ] {
        assert!(Path::new(good).is_ok(), "{good}");
    }
    for bad in ["", ".", "a.", ".a", "a..b", "a b", "a/b", "é", "a.b\n"] {
        assert_eq!(Path::new(bad), Err(InvalidPath), "{bad:?}");
    }
}

#[test]
fn names_are_kept() {
    assert_eq!(Path::new("a.b-c_1").expect("a path").as_str(), "a.b-c_1");
    assert_eq!(source("GPS 1").as_str(), "GPS 1");
    assert_eq!(sog().path.as_str(), "navigation.speedOverGround");
}

#[test]
fn snapshot_size() {
    let empty = Snapshot::empty();
    assert!(empty.is_empty());
    assert_eq!(empty.len(), 0);
    assert_eq!(
        (empty.sequence(), empty.published_at()),
        (0, Monotonic::ZERO)
    );
    let mut store = Store::new(Config::new());
    store.apply(secs(2), &sog(), &source("A"), number(1.0));
    store.tick(secs(2));
    let held = snapshot(&store);
    assert!(!held.is_empty());
    assert_eq!(held.len(), 1);
    assert_eq!(held.published_at(), secs(2));
}

// Criterion 17: two reports at the same instant from one source are both applied; only a report
// older than the source's previous one is ignored.
#[test]
fn a_report_at_the_same_instant_is_applied() {
    let mut store = Store::new(Config::new());
    store.apply(secs(3), &sog(), &source("A"), number(1.0));
    store.apply(secs(3), &sog(), &source("A"), number(2.0));
    assert_eq!(store.ignored(), 0);
    store.tick(secs(3));
    assert_eq!(
        value_of(&snapshot(&store).get(&sog(), secs(3)).expect("v")),
        2.0
    );
}

// Decision 7: the default failback time applies to keys without their own, and can be changed.
#[test]
fn default_failback_is_configurable() {
    let config = Config::new()
        .with_default_failback(Duration::from_secs(1))
        .with_path(
            sog(),
            PathConfig::new(Duration::from_secs(5))
                .expect("a timeout")
                .with_priority(vec![source("A"), source("B")]),
        );
    let mut store = Store::new(config);
    // A is void from the start, so B is selected; then A recovers at 10 s.
    store.apply(secs(0), &sog(), &source("A"), Report::NoValidData);
    for second in 0..=10 {
        store.apply(secs(second), &sog(), &source("B"), number(2.0));
        tick_through(&mut store, second * 1000, second * 1000 + 900);
    }
    assert_eq!(snapshot(&store).selected(&sog()), Some(&source("B")));
    let _ = store.drain_events();
    store.apply(secs(11), &sog(), &source("A"), number(1.0));
    store.apply(secs(11), &sog(), &source("B"), number(2.0));
    tick_through(&mut store, 11_000, 11_900);
    assert!(
        store.drain_events().is_empty(),
        "less than the failback time has passed"
    );
    store.apply(secs(12), &sog(), &source("A"), number(1.0));
    store.apply(secs(12), &sog(), &source("B"), number(2.0));
    tick_through(&mut store, 12_000, 12_900);
    let events = store.drain_events();
    assert_eq!(events.len(), 1, "{events:?}");
    assert_eq!(
        (events[0].reason, events[0].at),
        (ChangeReason::Failback, secs(12))
    );
}

#[test]
fn clocks() {
    let clock = ManualClock::new();
    assert_eq!(clock.now(), Monotonic::ZERO);
    clock.advance(Duration::from_millis(1_500));
    assert_eq!(clock.now(), ms(1_500));
    let shared = clock.clone();
    shared.set(secs(7));
    assert_eq!(clock.now(), secs(7));
    assert_eq!(secs(7).as_nanos(), 7_000_000_000);
    assert_eq!(Monotonic::from_nanos(5).as_nanos(), 5);
    assert_eq!(secs(7).since(secs(5)), Duration::from_secs(2));
    assert_eq!(secs(5).since(secs(7)), Duration::ZERO);
    assert_eq!(
        secs(1).plus(Duration::from_millis(5)),
        Monotonic::from_nanos(1_005_000_000)
    );
    clock.set(Monotonic::from_nanos(u64::MAX));
    clock.advance(Duration::from_secs(1));
    assert_eq!(clock.now(), Monotonic::from_nanos(u64::MAX), "saturates");
    let system = SystemClock::new();
    assert!(system.now() <= system.now());
}

// --- Criterion 19: priority by pattern ------------------------------------------------------------

fn between(prefix: &str, suffix: &str) -> SourcePattern {
    SourcePattern::Between {
        prefix: Arc::from(prefix),
        suffix: Arc::from(suffix),
    }
}

fn exact(name: &str) -> SourcePattern {
    SourcePattern::Exact(source(name))
}

/// A store whose key has these patterns in that priority order, after these sources (in order of
/// arrival) each reported a value at 0 s.
fn store_with_patterns(patterns: Vec<SourcePattern>, arrivals: &[&str]) -> Store {
    let path = PathConfig::new(Duration::from_secs(5))
        .expect("a timeout")
        .with_pattern_priority(patterns);
    let mut store = Store::new(Config::new().with_path(sog(), path));
    for name in arrivals {
        store.apply(secs(0), &sog(), &source(name), number(1.0));
    }
    store.tick(secs(0));
    store
}

#[test]
fn a_pattern_matches_its_sources_only() {
    for (pattern, name, expected) in [
        (between("n:gps1:", "RMC"), "n:gps1:GPRMC", true),
        (between("n:gps1:", "RMC"), "n:gps1:GNRMC", true),
        (between("n:gps1:", "RMC"), "n:gps1:\u{e9}RMC", true),
        // Another end, another start, or something around it.
        (between("n:gps1:", "RMC"), "n:gps1:GPGLL", false),
        (between("n:gps1:", "RMC"), "n:gps2:GPRMC", false),
        (between("n:gps1:", "RMC"), "n:gps11:GPRMC", false),
        // A sentence's name starts with a talker of at most two characters.
        (between("n:gps1:", "DPT"), "n:gps1:PSKPDPT", false),
        (between("n:gps1:", "SKPDPT"), "n:gps1:PSKPDPT", true),
        (between("n:bus:", ":128267"), "n:bus:c0ffee:128267", true),
        (between("n:wifi:", "RMC"), "n:wifi:10-0-0-7/GPRMC", true),
        (between("n:wifi:", "DPT"), "n:wifi:10-0-0-7/PSKPDPT", false),
        (between("n:gps1:", "RMC"), "xn:gps1:GPRMC", false),
        (between("n:gps1:", "RMC"), "n:gps1:GPRMCx", false),
        (between("n:gps1:", "RMC"), "n:gps1:GPrmc", false),
        (between("n:gps1:", "RMC"), "", false),
        // A `:` in the middle: the connection is `a:b`, not `a`.
        (between("n:a:", "RMC"), "n:a:b:GPRMC", false),
        (between("n:a:", "RMC"), "n:a::RMC", false),
        // The middle is some text: not empty, and not shared by the two ends.
        (between("n:gps1:", "RMC"), "n:gps1:RMC", false),
        (between("ab", "bc"), "abc", false),
        (between("ab", "bc"), "abbc", false),
        (between("ab", "bc"), "abxbc", true),
        (between("aa", "aa"), "aa", false),
        (between("", ""), "", false),
        (between("", ""), "x", true),
        (exact("n:gps1:GPRMC"), "n:gps1:GPRMC", true),
        (exact("n:gps1:GPRMC"), "n:gps1:GNRMC", false),
        (exact("n:gps1:GPRMC"), "n:gps1:GPRMCx", false),
    ] {
        assert_eq!(
            pattern.matches(&source(name)),
            expected,
            "{pattern:?} and {name:?}"
        );
    }
}

#[test]
fn priority_by_pattern() {
    let any_rmc = || between("x:", "RMC");
    let selected = |patterns, arrivals: &[&str]| {
        let store = store_with_patterns(patterns, arrivals);
        let snapshot = snapshot(&store);
        assert_eq!(snapshot.sources(&sog(), secs(0)).len(), arrivals.len());
        snapshot.selected(&sog()).cloned()
    };

    // The place in the list decides, not the arrival.
    let list = || vec![any_rmc(), exact("x:GPGLL"), between("x:", "VTG")];
    let arrivals = ["x:GPVTG", "x:GPGLL", "x:GNRMC"];
    assert_eq!(selected(list(), &arrivals[..1]), Some(source("x:GPVTG")));
    assert_eq!(selected(list(), &arrivals[..2]), Some(source("x:GPGLL")));
    assert_eq!(selected(list(), &arrivals), Some(source("x:GNRMC")));

    // The first pattern that matches gives the place: GNRMC is before the others only when its own
    // entry comes before the pattern that also matches it.
    let arrivals = ["x:GPRMC", "x:GNRMC"];
    let own_entry_first = vec![exact("x:GNRMC"), any_rmc()];
    assert_eq!(
        selected(own_entry_first, &arrivals),
        Some(source("x:GNRMC"))
    );
    let own_entry_last = vec![any_rmc(), exact("x:GNRMC")];
    assert_eq!(selected(own_entry_last, &arrivals), Some(source("x:GPRMC")));

    // One place, several sources: in order of first arrival, and the next one when that one fails.
    let mut store = store_with_patterns(vec![any_rmc()], &["x:IIRMC", "x:GPRMC", "x:GNRMC"]);
    assert_eq!(snapshot(&store).selected(&sog()), Some(&source("x:IIRMC")));
    store.apply(secs(1), &sog(), &source("x:IIRMC"), Report::NoValidData);
    store.tick(secs(1));
    assert_eq!(snapshot(&store).selected(&sog()), Some(&source("x:GPRMC")));

    // A source that no pattern matches is kept and never selected, even when it is the only one.
    assert_eq!(selected(list(), &["y:GPRMC", "x:a:GPRMC"]), None);
    assert_eq!(
        selected(list(), &["y:GPRMC", "x:GPVTG"]),
        Some(source("x:GPVTG"))
    );
}

// --- SPEC-0053: codes -----------------------------------------------------------------------------

fn code(word: &'static str) -> Report {
    Report::good(Value::Code(word.into()))
}

fn method() -> Key {
    key("navigation.gnss.methodQuality")
}

// SPEC-0053, criterion 1.
#[test]
fn a_code_has_its_source_time_and_quality_in_the_snapshot() {
    let mut store = Store::new(Config::new());
    store.apply(secs(10), &method(), &source("A"), code("GNSS Fix"));
    let doubted = Report::Value {
        value: Value::Code("DGNSS fix".into()),
        quality: Quality::Suspect,
    };
    store.apply(secs(10), &method(), &source("B"), doubted);
    store.tick(secs(10));
    let held = snapshot(&store);
    let reading = held.get(&method(), secs(12)).expect("a value");
    assert_eq!(reading.value, Value::Code("GNSS Fix".into()));
    assert_eq!(reading.source, source("A"));
    assert_eq!(reading.received, secs(10));
    assert_eq!(reading.age, Duration::from_secs(2));
    assert_eq!(reading.quality, Quality::Good);
    assert_eq!(reading.freshness, Freshness::Fresh);
    let all = held.sources(&method(), secs(12));
    let b = all[1].reading.as_ref().expect("B's reading");
    assert_eq!(
        (b.value.clone(), b.quality),
        (Value::Code("DGNSS fix".into()), Quality::Suspect)
    );
}

// SPEC-0053, criterion 1: stale after the timeout, and never selected once it is.
#[test]
fn a_code_goes_stale_like_a_number() {
    let mut store = Store::new(Config::new());
    store.apply(secs(10), &method(), &source("A"), code("GNSS Fix"));
    store.tick(secs(10));
    let held = snapshot(&store);
    let freshness = |at| held.get(&method(), at).expect("a value").freshness;
    assert_eq!(freshness(secs(15)), Freshness::Fresh);
    assert_eq!(freshness(ms(15_001)), Freshness::Stale);
    store.tick(ms(15_100));
    assert_eq!(snapshot(&store).get(&method(), ms(15_100)), None);
}

// SPEC-0053, criterion 1: failover at once on "no valid data", and back after the failback time.
#[test]
fn a_code_fails_over_and_back_like_a_number() {
    let mut store = store_with_priority(&method(), &["A", "B"]);
    for second in 0..=12 {
        let first = if second == 2 {
            Report::NoValidData
        } else {
            code("RTK float")
        };
        store.apply(secs(second), &method(), &source("A"), first);
        store.apply(secs(second), &method(), &source("B"), code("GNSS Fix"));
        tick_through(&mut store, second * 1000, second * 1000 + 900);
        let expected = if (2..8).contains(&second) {
            ("B", "GNSS Fix")
        } else {
            ("A", "RTK float")
        };
        let reading = snapshot(&store)
            .get(&method(), ms(second * 1000 + 900))
            .expect("a value");
        assert_eq!(
            (reading.source, reading.value),
            (source(expected.0), Value::Code(expected.1.into())),
            "at {second} s"
        );
    }
}

// --- A key that follows another (SPEC-0063) -------------------------------------------------------

fn position() -> Key {
    key("navigation.position")
}

/// A store in which `method()` follows `position()`, with the devices `gps1:` and `gps2:`. Each has two
/// sources, `a` and `b`; every `a` comes before every `b`.
fn following_config() -> Config {
    let listed: Vec<SourceId> = ["gps1:a", "gps2:a", "gps1:b", "gps2:b"].map(source).into();
    let path = || {
        PathConfig::new(Duration::from_secs(5))
            .expect("a timeout")
            .with_priority(listed.clone())
    };
    Config::new()
        .with_path(position(), path())
        .with_path(method(), path())
        .with_devices(vec!["gps1:".into(), "gps2:".into()])
        .with_following(method(), position())
        .expect("a leader that follows nothing")
}

/// Applies the reports, ticks, and gives the source selected for the leader and for the follower and
/// the events of that tick on the follower.
fn follow(
    store: &mut Store,
    at: Monotonic,
    reports: &[(Key, &str, Report)],
) -> (Option<String>, Option<String>, Vec<SourceChanged>) {
    for (key, name, report) in reports {
        store.apply(at, key, &source(name), report.clone());
    }
    store.tick(at);
    let held = snapshot(store);
    let name = |key: &Key| held.selected(key).map(|s| s.as_str().to_owned());
    let events = store
        .drain_events()
        .into_iter()
        .filter(|event| event.key == method())
        .collect();
    (name(&position()), name(&method()), events)
}

/// The follower changed once: from, to, reason.
fn assert_change(
    events: &[SourceChanged],
    from: Option<&str>,
    to: Option<&str>,
    reason: ChangeReason,
) {
    let [event] = events else {
        panic!("expected one event, got {events:?}");
    };
    assert_eq!(event.from, from.map(source));
    assert_eq!(event.to, to.map(source));
    assert_eq!(event.reason, reason);
}

const LOST: Report = Report::NoValidData;

/// Both devices send both keys from their `a`; the leader and the follower are on `gps1`.
fn both_on_gps1() -> Store {
    let mut store = Store::new(following_config());
    let (leader, follower, _) = follow(
        &mut store,
        secs(0),
        &[
            (position(), "gps1:a", number(1.0)),
            (method(), "gps1:a", number(1.0)),
            (position(), "gps2:a", number(2.0)),
            (method(), "gps2:a", number(2.0)),
        ],
    );
    assert_eq!(leader.as_deref(), Some("gps1:a"));
    assert_eq!(follower.as_deref(), Some("gps1:a"));
    store
}

// Criterion 8: the follower's own source is still good.
#[test]
fn followed_reason_when_the_leader_moves_to_another_device() {
    let mut store = both_on_gps1();
    let (leader, _, events) = follow(&mut store, secs(1), &[(position(), "gps1:a", LOST)]);
    assert_eq!(leader.as_deref(), Some("gps2:a"));
    assert_change(
        &events,
        Some("gps1:a"),
        Some("gps2:a"),
        ChangeReason::Followed,
    );
}

// Criterion 8: the follower's own source fails in the same tick, by silence.
#[test]
fn followed_reason_when_the_followers_source_fails_at_the_same_time() {
    let mut store = both_on_gps1();
    follow(
        &mut store,
        secs(4),
        &[
            (position(), "gps2:a", number(2.0)),
            (method(), "gps2:a", number(2.0)),
        ],
    );
    let (leader, _, events) = follow(&mut store, ms(5001), &[]);
    assert_eq!(leader.as_deref(), Some("gps2:a"));
    assert_change(
        &events,
        Some("gps1:a"),
        Some("gps2:a"),
        ChangeReason::Followed,
    );
}

// Criterion 8, and "never another device's value": the new device does not send the follower.
#[test]
fn followed_reason_when_the_follower_loses_and_finds_its_value() {
    let mut store = both_on_gps1();
    follow(&mut store, secs(1), &[(method(), "gps2:a", LOST)]);
    let (_, follower, events) = follow(&mut store, secs(2), &[(position(), "gps1:a", LOST)]);
    assert_eq!(
        follower, None,
        "gps1 has a value, but the position is of gps2"
    );
    assert_change(&events, Some("gps1:a"), None, ChangeReason::Followed);
    let held = snapshot(&store);
    assert!(held.get(&method(), secs(2)).is_none());
    let gps1 = &held.sources(&method(), secs(2))[0];
    assert!(!gps1.selected && gps1.reading.is_some(), "still listed");
    // The leader is lost everywhere: the follower chooses freely again.
    let (leader, _, events) = follow(&mut store, secs(3), &[(position(), "gps2:a", LOST)]);
    assert_eq!(leader, None);
    assert_change(&events, None, Some("gps1:a"), ChangeReason::Followed);
}

// Criterion 8: the leader comes from none, with the follower already on another device, or on none.
#[test]
fn followed_reason_when_the_leader_gets_its_first_device() {
    let mut store = Store::new(following_config());
    let reports = [
        (method(), "gps1:a", number(1.0)),
        (method(), "gps2:a", number(2.0)),
    ];
    let (leader, _, events) = follow(&mut store, secs(0), &reports);
    assert_eq!(leader, None);
    assert_change(&events, None, Some("gps1:a"), ChangeReason::Selected);
    let (_, _, events) = follow(&mut store, secs(1), &[(position(), "gps2:a", number(2.0))]);
    assert_change(
        &events,
        Some("gps1:a"),
        Some("gps2:a"),
        ChangeReason::Followed,
    );

    let mut store = Store::new(following_config());
    let reports = [
        (position(), "gps1:a", number(1.0)),
        (method(), "gps1:a", number(1.0)),
    ];
    let (_, _, events) = follow(&mut store, secs(0), &reports);
    assert_change(&events, None, Some("gps1:a"), ChangeReason::Followed);
}

// SPEC-0063, "Design": the leaders first, then the rest, each in the order of the keys. A leader has a
// reason of its own: an alert needs the one event that says why the position moved.
#[test]
fn leaders_come_first_with_their_own_reasons() {
    // In the order of the keys: a follower, a leader, a key of neither kind, a leader, a follower.
    let [a, b, c, d, e] = ["a", "b", "c", "d", "e"].map(key);
    let config = Config::new()
        .with_devices(vec!["gps1:".into(), "gps2:".into()])
        .with_following(a.clone(), d.clone())
        .and_then(|config| config.with_following(e.clone(), b.clone()))
        .expect("leaders that follow nothing");
    let mut store = Store::new(config);
    let all = [&a, &b, &c, &d, &e];
    for name in ["gps1:x", "gps2:x"] {
        for key in all {
            store.apply(secs(0), key, &source(name), number(1.0));
        }
    }
    store.tick(secs(0));
    store.drain_events();
    for key in all {
        store.apply(secs(4), key, &source("gps2:x"), number(1.0));
    }
    // `d` says it has no data; the others of gps1 are silent and time out at 5 s.
    store.apply(secs(4), &d, &source("gps1:x"), LOST);
    store.tick(ms(5001));
    let events: Vec<(Key, ChangeReason)> = store
        .drain_events()
        .into_iter()
        .map(|event| (event.key, event.reason))
        .collect();
    assert_eq!(
        events,
        [
            (b, ChangeReason::Timeout),
            (d, ChangeReason::NoValidData),
            (a, ChangeReason::Followed),
            (c, ChangeReason::Timeout),
            (e, ChangeReason::Followed),
        ]
    );
}

// Criterion 8: while the leader stays on its device, the reasons are the usual ones, also when the
// leader changes to another source of that device.
#[test]
fn followed_reason_is_only_for_a_change_of_device() {
    let mut store = both_on_gps1();
    let (leader, follower, events) = follow(
        &mut store,
        secs(1),
        &[
            (position(), "gps1:b", number(1.0)),
            (method(), "gps1:b", number(1.0)),
            (position(), "gps2:a", LOST),
            (method(), "gps1:a", LOST),
        ],
    );
    assert_eq!(leader.as_deref(), Some("gps1:a"));
    assert_eq!(
        follower.as_deref(),
        Some("gps1:b"),
        "gps2:a has a better rank, but is another device"
    );
    assert_change(
        &events,
        Some("gps1:a"),
        Some("gps1:b"),
        ChangeReason::NoValidData,
    );
    let (leader, _, events) = follow(
        &mut store,
        secs(2),
        &[
            (position(), "gps1:a", LOST),
            (method(), "gps1:a", number(1.0)),
        ],
    );
    assert_eq!(leader.as_deref(), Some("gps1:b"));
    assert_eq!(events, [], "the same device, and the failback time runs");
    let (_, _, events) = follow(
        &mut store,
        ms(6500),
        &[
            (position(), "gps1:b", number(1.0)),
            (method(), "gps1:a", number(1.0)),
            (method(), "gps1:b", number(1.0)),
        ],
    );
    assert_eq!(events, [], "4.5 s of the 5 s");
    let (_, _, events) = follow(&mut store, secs(7), &[]);
    assert_change(
        &events,
        Some("gps1:b"),
        Some("gps1:a"),
        ChangeReason::Failback,
    );
}

// Rule "Device": the longest prefix wins, and a source with no prefix is a device of its own.
#[test]
fn the_device_of_a_source() {
    let build = |devices: &[&str]| {
        let config = Config::new()
            .with_devices(devices.iter().map(|&d| d.into()).collect())
            .with_following(method(), position())
            .expect("a leader that follows nothing");
        Store::new(config)
    };
    let follower = |devices: &[&str], leading: &str, other: &str| {
        let reports = [
            (position(), leading, number(1.0)),
            (method(), other, number(1.0)),
        ];
        follow(&mut build(devices), secs(0), &reports).1
    };
    assert_eq!(follower(&["n:"], "n:a", "n:b").as_deref(), Some("n:b"));
    for devices in [["n:", "n:x:"], ["n:x:", "n:"]] {
        assert_eq!(follower(&devices, "n:a", "n:x:b"), None, "{devices:?}");
        let same = follower(&devices, "n:x:a", "n:x:b");
        assert_eq!(same.as_deref(), Some("n:x:b"), "{devices:?}");
    }
    assert_eq!(follower(&[], "a", "b"), None);
    assert_eq!(follower(&[], "a", "a").as_deref(), Some("a"));
}

// SPEC-0064, criterion 7: on a connection with many devices, the address names the device.
#[test]
fn the_sources_of_one_address_are_one_device() {
    let same = |leading: &str, other: &str| {
        let config = Config::new()
            .with_addressed_devices(vec!["n:".into(), "n:x:".into()])
            .with_following(method(), position())
            .expect("a leader that follows nothing");
        let reports = [
            (position(), leading, number(1.0)),
            (method(), other, number(1.0)),
        ];
        follow(&mut Store::new(config), secs(0), &reports)
            .1
            .is_some()
    };
    assert!(same("n:35:129025", "n:35:129029"));
    assert!(same("n:35.2:130312", "n:35:129029"));
    assert!(!same("n:35:129025", "n:36:129029"));
    assert!(!same("n:3:129025", "n:35:129029"));
    // The longest start wins: the address comes after it.
    assert!(same("n:x:35:1", "n:x:35:2"));
    assert!(!same("n:x:35:1", "n:x:36:2"));
    // A name with nothing after the address, and one that no start names.
    assert!(same("n:35", "n:35:129029"));
    assert!(!same("m:35:129025", "m:35:129029"));
}

// Criterion 9.
#[test]
fn invalid_following_is_an_error() {
    let (a, b, c) = (key("a"), key("b"), key("c"));
    let start = || Config::new().with_following(a.clone(), b.clone());
    assert!(start().is_ok());
    let itself = Config::new().with_following(a.clone(), a.clone());
    assert_eq!(itself, Err(InvalidFollowing));
    // `a` follows `b`: nothing follows `a`, and `b` follows nothing.
    let chain = start().expect("valid").with_following(c.clone(), a.clone());
    assert_eq!(chain, Err(InvalidFollowing));
    let chain = start().expect("valid").with_following(b.clone(), c.clone());
    assert_eq!(chain, Err(InvalidFollowing));
    // A second leader replaces the first, which is then free to follow.
    let replaced = start()
        .and_then(|config| config.with_following(a.clone(), c.clone()))
        .and_then(|config| config.with_following(b.clone(), c.clone()));
    assert!(replaced.is_ok());
}

proptest! {
    // Criterion 7.
    #[test]
    fn followers_never_mix_devices(steps in prop::collection::vec(
        (0u64..3000, any::<bool>(), 0usize..4, prop::option::weighted(0.7, 0.0f64..9.0)),
        0..80,
    )) {
        let names = ["gps1:a", "gps2:a", "gps1:b", "gps2:b"];
        let mut store = Store::new(following_config());
        let mut now = 0;
        for (step, leads, name, value) in steps {
            now += step;
            let key = if leads { position() } else { method() };
            let report = value.map_or(LOST, number);
            store.apply(ms(now), &key, &source(names[name]), report);
            store.tick(ms(now));
            let held = snapshot(&store);
            if let (Some(leader), Some(follower)) = (held.selected(&position()), held.selected(&method())) {
                prop_assert_eq!(&leader.as_str()[..5], &follower.as_str()[..5]);
            }
        }
    }
}

// SPEC-0068: a time is a reading like any other, and the store uses it for nothing.
#[test]
fn a_time_is_kept_as_it_was_sent() {
    let mut store = Store::new(Config::new());
    let path = key("navigation.datetime");
    // Before 1970, and before the last one.
    for (at, time) in [(1, 1_709_251_199_250), (2, -1)] {
        store.apply(
            secs(at),
            &path,
            &source("A"),
            Report::good(Value::Time(time)),
        );
        store.tick(secs(at));
        let reading = snapshot(&store).get(&path, secs(at)).expect("a reading");
        assert_eq!(
            (reading.value, reading.received),
            (Value::Time(time), secs(at))
        );
    }
}

// --- SPEC-0077: a new configuration while running ---------------------------------------------------

fn preferring(names: [&str; 2]) -> Config {
    Config::new().with_path(
        sog(),
        PathConfig::new(Duration::from_secs(5))
            .expect("a timeout")
            .with_priority(names.iter().map(|name| source(name)).collect()),
    )
}

// Criterion 7.
#[test]
fn a_new_order_is_followed_at_the_next_tick_without_the_failback_time() {
    let mut store = Store::new(preferring(["nmea0183:a:X", "nmea0183:b:X"]));
    for name in ["nmea0183:a:X", "nmea0183:b:X"] {
        store.apply(secs(1), &sog(), &source(name), number(1.0));
    }
    store.tick(secs(1));
    store.drain_events();
    store.reconfigure(preferring(["nmea0183:b:X", "nmea0183:a:X"]));
    store.tick(secs(2));
    assert_eq!(
        snapshot(&store).selected(&sog()),
        Some(&source("nmea0183:b:X"))
    );
    let events = store.drain_events();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].reason, ChangeReason::Reconfigured);
}

// Criterion 8.
#[test]
fn a_withdrawn_source_keeps_its_last_reading_and_is_not_selected() {
    let mut store = Store::new(Config::new());
    let gps = source("nmea0183:gps:GPRMC");
    let other = source("nmea0183:gps-1:GPRMC");
    store.apply(secs(5), &sog(), &gps, number(1.0));
    store.apply(secs(5), &sog(), &other, number(2.0));
    store.tick(secs(5));
    store.withdraw(&["nmea0183:gps:".to_owned()]);
    store.tick(secs(6));
    let held = snapshot(&store);
    assert_eq!(held.selected(&sog()), Some(&other));
    let sources = held.sources(&sog(), secs(6));
    assert_eq!(sources[0].health, SourceHealth::NoValidData);
    assert_eq!(sources[0].reading.as_ref().map(value_of), Some(1.0));
    // A report from before the withdrawal time is taken again: the source starts over.
    store.apply(secs(3), &sog(), &gps, number(4.0));
    assert_eq!(store.ignored(), 0);
}

// A new configuration keeps who leads and who follows: they move in the same tick.
#[test]
fn a_follower_still_moves_with_its_leader_after_a_new_configuration() {
    let mut store = Store::new(following_config());
    store.reconfigure(following_config());
    for name in ["gps1:a", "gps2:a"] {
        store.apply(secs(1), &position(), &source(name), number(1.0));
        store.apply(secs(1), &method(), &source(name), number(1.0));
    }
    // The follower is asked about first only if the leader is not known as one.
    store.tick(secs(1));
    store.apply(secs(2), &position(), &source("gps1:a"), LOST);
    store.tick(secs(2));
    let held = snapshot(&store);
    assert_eq!(held.selected(&position()), Some(&source("gps2:a")));
    assert_eq!(held.selected(&method()), Some(&source("gps2:a")));
}

#[test]
fn a_new_configuration_brings_its_timeouts() {
    let timed = |seconds| {
        Config::new().with_path(
            sog(),
            PathConfig::new(Duration::from_secs(seconds)).expect("a timeout"),
        )
    };
    let mut store = Store::new(timed(5));
    store.apply(secs(1), &sog(), &source("A"), number(1.0));
    store.tick(secs(1));
    store.reconfigure(timed(60));
    store.tick(secs(30));
    assert_eq!(snapshot(&store).selected(&sog()), Some(&source("A")));
    store.reconfigure(timed(2));
    store.tick(secs(31));
    assert_eq!(snapshot(&store).selected(&sog()), None);
}

// ---- SPEC-0082: limits

fn numbered_key(n: usize) -> Key {
    key(&format!("test.k{n}"))
}

fn numbered_source(n: usize) -> SourceId {
    source(&format!("s{n}"))
}

/// A store with `MAX_SOURCES_PER_KEY` sources of speed, source n last heard at n milliseconds.
fn full_key() -> Store {
    let mut store = Store::new(Config::new());
    for n in 0..MAX_SOURCES_PER_KEY {
        store.apply(ms(n as u64), &sog(), &numbered_source(n), number(n as f64));
    }
    store
}

fn names(store: &Store, now: Monotonic) -> Vec<String> {
    snapshot(store)
        .sources(&sog(), now)
        .into_iter()
        .map(|s| s.source.as_str().to_owned())
        .collect()
}

// Criterion 1.
#[test]
fn keys_are_limited() {
    let mut store = Store::new(Config::new());
    for n in 0..MAX_KEYS {
        store.apply(secs(1), &numbered_key(n), &source("A"), number(1.0));
    }
    assert_eq!(store.refused(), 0);
    store.apply(secs(1), &sog(), &source("A"), number(1.0));
    assert_eq!(store.refused(), 1);
    store.apply(secs(2), &numbered_key(0), &source("A"), number(2.0));
    assert_eq!(store.refused(), 1);
    store.tick(secs(2));
    let now = snapshot(&store);
    assert!(now.get(&sog(), secs(2)).is_none());
    let held = now.get(&numbered_key(0), secs(2)).expect("held");
    assert!((value_of(&held) - 2.0).abs() < 1e-9);
}

// Criterion 2.
#[test]
fn a_key_full_of_live_sources_refuses_another() {
    let mut store = full_key();
    store.apply(secs(1), &sog(), &source("new"), number(1.0));
    assert_eq!((store.refused(), store.evicted()), (1, 0));
    store.tick(secs(1));
    assert_eq!(names(&store, secs(1)).len(), MAX_SOURCES_PER_KEY);
    assert!(!names(&store, secs(1)).contains(&"new".to_owned()));
}

// Criteria 3 and 4.
#[test]
fn the_longest_silent_source_makes_room() {
    let mut store = full_key();
    store.tick(ms(100));
    // More than the timeout of 5 s later by the store's time; s0 is the longest silent.
    store.tick(secs(6));
    store.apply(secs(6), &sog(), &source("new"), number(1.0));
    assert_eq!((store.refused(), store.evicted()), (0, 1));
    store.tick(secs(7));
    let mut expected: Vec<String> = (1..MAX_SOURCES_PER_KEY).map(|n| format!("s{n}")).collect();
    expected.push("new".to_owned());
    assert_eq!(names(&store, secs(7)), expected);
    assert_eq!(snapshot(&store).selected(&sog()), Some(&source("new")));
}

// Silence is measured by the store's time: a report stamped ahead cannot push out a live source.
#[test]
fn a_report_from_ahead_does_not_make_the_others_silent() {
    let mut store = full_key();
    store.tick(ms(100));
    store.apply(secs(6), &sog(), &source("new"), number(1.0));
    assert_eq!((store.refused(), store.evicted()), (1, 0));
}

// Criterion 7.
#[test]
fn a_source_with_no_valid_data_makes_room() {
    let mut store = full_key();
    store.apply(ms(40), &sog(), &numbered_source(5), Report::NoValidData);
    store.tick(ms(50));
    store.apply(ms(60), &sog(), &source("new"), number(1.0));
    assert_eq!((store.refused(), store.evicted()), (0, 1));
    store.tick(ms(200));
    let held = names(&store, ms(200));
    assert!(held.contains(&"new".to_owned()) && !held.contains(&"s5".to_owned()));
}

// Criterion 8.
#[test]
fn a_preferred_source_is_not_kept_out_by_lesser_ones() {
    let mut store = store_with_priority(&sog(), &["best", "good"]);
    for n in 0..MAX_SOURCES_PER_KEY {
        store.apply(ms(n as u64), &sog(), &numbered_source(n), number(n as f64));
    }
    store.apply(ms(40), &sog(), &source("good"), number(1.0));
    store.tick(ms(50));
    assert_eq!(snapshot(&store).selected(&sog()), Some(&source("good")));
    store.apply(ms(60), &sog(), &source("best"), number(2.0));
    assert_eq!((store.refused(), store.evicted()), (0, 2));
    store.tick(ms(200));
    let held = names(&store, ms(200));
    assert!(held.contains(&"good".to_owned()) && held.contains(&"best".to_owned()));
    // One that no list names is still refused.
    store.apply(ms(80), &sog(), &source("new"), number(1.0));
    assert_eq!(store.refused(), 1);
}

#[test]
fn the_selection_stays_when_a_source_before_it_is_evicted() {
    let mut store = full_key();
    // Only the last source goes on speaking, so it is the one selected.
    let last = numbered_source(MAX_SOURCES_PER_KEY - 1);
    store.apply(secs(30), &sog(), &last, number(7.0));
    store.tick(secs(30));
    store.apply(secs(38), &sog(), &last, number(7.0));
    store.tick(secs(38));
    assert_eq!(snapshot(&store).selected(&sog()), Some(&last));
    let _ = store.drain_events();
    store.apply(secs(38), &sog(), &source("new"), number(1.0));
    store.tick(secs(38));
    assert_eq!(snapshot(&store).selected(&sog()), Some(&last));
    let reading = snapshot(&store).get(&sog(), secs(38)).expect("a value");
    assert!((value_of(&reading) - 7.0).abs() < 1e-9);
    assert!(store.drain_events().is_empty());
}

// Criterion 5.
#[test]
fn events_that_nobody_takes_are_bounded() {
    let mut store = Store::new(Config::new());
    // Each round: one source speaks (selected), then goes stale (nothing selected): two events.
    let rounds = MAX_EVENTS;
    for n in 0..rounds as u64 {
        store.apply(secs(20 * n), &sog(), &source("A"), number(1.0));
        store.tick(secs(20 * n));
        store.tick(secs(20 * n + 10));
    }
    assert_eq!(store.dropped_events(), MAX_EVENTS as u64);
    let events = store.drain_events();
    assert_eq!(events.len(), MAX_EVENTS);
    assert_eq!(
        events.last().map(|e| e.at),
        Some(secs(20 * (rounds as u64 - 1) + 10))
    );
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]
    // Criterion 6.
    #[test]
    fn no_sequence_exceeds_the_limits(steps in prop::collection::vec((0..100u64, 0..80usize, any::<bool>()), 0..400)) {
        let mut store = Store::new(Config::new());
        let mut at = 0;
        for (wait, from, void) in steps {
            at += wait * 100;
            let report = if void { Report::NoValidData } else { number(1.0) };
            store.apply(ms(at), &numbered_key(from % 3), &numbered_source(from), report.clone());
            store.apply(ms(at), &sog(), &numbered_source(from), report);
            store.tick(ms(at));
        }
        store.tick(ms(at + 1_000));
        for n in 0..3 {
            prop_assert!(snapshot(&store).sources(&numbered_key(n), ms(at)).len() <= MAX_SOURCES_PER_KEY);
        }
        prop_assert!(snapshot(&store).sources(&sog(), ms(at)).len() <= MAX_SOURCES_PER_KEY);
    }
}

/// SPEC-0085 criterion 5: the order of the connections holds for devices on addressed ones too. The
/// two lists are in that order.
#[test]
fn a_device_on_an_addressed_connection_has_its_connections_place() {
    let config = Config::new()
        .with_devices(vec!["one:a:".into(), "one:b:".into()])
        .with_addressed_devices(vec!["many:a:".into(), "many:b:".into()]);
    let rank = |name: &str| config.device_rank(&SourceId::new(name));
    assert_eq!(rank("one:a:GP"), 0);
    assert_eq!(rank("many:a:35"), 0);
    assert_eq!(rank("one:b:GP"), 1);
    assert_eq!(rank("many:b:35"), 1);
    assert_eq!(rank("many:c:35"), usize::MAX);
}

// SPEC-0099, criterion 11.
#[test]
fn a_lost_source_that_is_heard_again_and_not_selected_is_told_as_recovered_once() {
    let config = |order: &[&str]| {
        let path = PathConfig::new(Duration::from_secs(5))
            .expect("a timeout")
            .with_priority(order.iter().map(|&name| SourceId::new(name)).collect());
        Config::new().with_path(Key::own("navigation.position").expect("a key"), path)
    };
    let key = Key::own("navigation.position").expect("a key");
    let mut store = Store::new(config(&["a", "b"]));
    let send = |store: &mut Store, source: &str, at: u64| {
        let value = Report::good(Value::Number(1.0));
        store.apply(
            Monotonic::from_millis(at * 1000),
            &Key::own("navigation.position").expect("a key"),
            &SourceId::new(source),
            value,
        );
    };
    let tick = |store: &mut Store, at: u64| {
        store.tick(Monotonic::from_millis(at * 1000));
        store.drain_events()
    };
    send(&mut store, "a", 1);
    send(&mut store, "b", 1);
    tick(&mut store, 1);
    send(&mut store, "b", 7);
    assert_eq!(tick(&mut store, 7).len(), 1, "lost");
    store.reconfigure(config(&["b", "a"]));
    for at in 8..13 {
        send(&mut store, "a", at);
        send(&mut store, "b", at);
        assert_eq!(tick(&mut store, at), [], "{at}");
    }
    send(&mut store, "a", 13);
    send(&mut store, "b", 13);
    assert_eq!(
        tick(&mut store, 13),
        [SourceChanged {
            key,
            from: Some(SourceId::new("a")),
            to: Some(SourceId::new("b")),
            reason: ChangeReason::Recovered,
            at: Monotonic::from_millis(13_000),
        }]
    );
    for at in 14..30 {
        send(&mut store, "a", at);
        send(&mut store, "b", at);
        assert_eq!(tick(&mut store, at), [], "{at}");
    }
}

// SPEC-0099, criterion 14: the lost source is the one dropped to make room.
#[test]
fn a_lost_source_that_made_room_is_still_told_when_it_recovers() {
    let mut store = Store::new(Config::new());
    let lost = source("lost");
    let send = |store: &mut Store, at: u64, name: &SourceId| {
        store.apply(secs(at), &sog(), name, number(1.0));
    };
    send(&mut store, 1, &lost);
    store.tick(secs(1));
    send(&mut store, 2, &source("other"));
    store.tick(secs(2));
    // `lost` goes silent for longer than the timeout, and `other` takes over.
    send(&mut store, 7, &source("other"));
    store.tick(secs(7));
    for n in 0..MAX_SOURCES_PER_KEY - 2 {
        send(&mut store, 8, &numbered_source(n));
    }
    store.tick(secs(8));
    send(&mut store, 9, &source("new"));
    assert_eq!(store.evicted(), 1);
    assert!(!names(&store, secs(8)).is_empty());
    store.drain_events();
    let recovered: Vec<_> = (10..80)
        .flat_map(|at| {
            send(&mut store, at, &lost);
            send(&mut store, at, &source("other"));
            store.tick(secs(at));
            store.drain_events()
        })
        .filter(|event| event.reason == ChangeReason::Recovered)
        .collect();
    let first = recovered.first().expect("its recovery is told");
    assert_eq!(first.from.as_ref(), Some(&lost));
}

// --- SPEC-0139, criterion 4: basis and the sender's time -------------------------------------------

fn statement(name: &str, value: f64, basis: Basis, valid: Option<Valid>) -> Statement {
    Statement {
        subject: Context::SelfVessel,
        content: Content::Value {
            path: sog().path,
            value: Value::Number(value),
            quality: Quality::Good,
        },
        source: source(name),
        basis,
        valid,
    }
}

#[test]
fn a_reading_has_the_basis_and_time_of_its_sample_and_both_follow_failover() {
    let mut store = store_with_priority(&sog(), &["first", "second"]);
    let cell = store.cell();
    let when = Valid::new(Some(20_000), Some(43_200.0));
    store.apply_statement(secs(0), statement("first", 1.0, Basis::Computed, when));
    store.apply_statement(secs(0), statement("second", 2.0, Basis::Measured, None));
    store.tick(secs(1));
    let read = cell.load().get(&sog(), secs(1)).expect("a reading");
    assert_eq!((read.basis, read.valid), (Basis::Computed, when));
    store.apply_statement(secs(8), statement("second", 2.0, Basis::Measured, None));
    store.tick(secs(9));
    let read = cell.load().get(&sog(), secs(9)).expect("a reading");
    assert_eq!(read.source, source("second"));
    assert_eq!((read.basis, read.valid), (Basis::Measured, None));
}

#[test]
fn a_report_applied_without_them_is_measured_and_has_no_time() {
    let mut store = Store::new(Config::new());
    let cell = store.cell();
    store.apply(secs(0), &sog(), &source("first"), number(1.0));
    store.tick(secs(1));
    let read = cell.load().get(&sog(), secs(1)).expect("a reading");
    assert_eq!((read.basis, read.valid), (Basis::Measured, None));
}

// --- SPEC-0138, criteria 5 and 6: the contract of a path --------------------------------------------

#[test]
fn a_value_outside_its_contract_is_counted_and_the_earlier_one_ages_out() {
    let mut store = Store::new(Config::new().with_contracts());
    let cell = store.cell();
    store.apply(secs(0), &sog(), &source("a"), number(3.0));
    store.apply(secs(4), &sog(), &source("a"), number(-1.0));
    store.apply(secs(4), &sog(), &source("a"), number(f64::NAN));
    store.tick(secs(4));
    let read = cell.load().get(&sog(), secs(4)).expect("a reading");
    assert_eq!(read.value, Value::Number(3.0));
    assert_eq!(read.received, secs(0));
    assert_eq!(store.outside_contract(), 2);
    let later = cell.load().get(&sog(), secs(6)).expect("a reading");
    assert_eq!(later.freshness, Freshness::Stale);
}

#[test]
fn a_report_for_a_path_without_a_contract_is_counted_and_not_kept() {
    let mut store = Store::new(Config::new().with_contracts());
    let cell = store.cell();
    let unknown = key("test.unknown");
    store.apply(secs(0), &unknown, &source("a"), number(1.0));
    store.apply(secs(0), &unknown, &source("a"), Report::NoValidData);
    store.apply(secs(0), &sog(), &source("a"), Report::NoValidData);
    store.tick(secs(1));
    assert_eq!(store.outside_contract(), 2);
    assert!(cell.load().sources(&unknown, secs(1)).is_empty());
    assert_eq!(cell.load().sources(&sog(), secs(1)).len(), 1);
}

// --- SPEC-0141: which values are refused -------------------------------------------------------------

fn refused(store: &Store) -> Vec<(String, String, u64)> {
    store
        .refused_values()
        .map(|(path, from, count)| (path.as_str().to_owned(), from.as_str().to_owned(), count))
        .collect()
}

#[test]
fn a_refused_value_is_listed_with_its_path_and_source() {
    let mut store = Store::new(Config::new().with_contracts());
    store.apply(secs(0), &sog(), &source("a"), number(-1.0));
    store.apply(secs(0), &sog(), &source("a"), number(3.0));
    store.apply(secs(1), &sog(), &source("a"), number(-1.0));
    store.apply(secs(1), &sog(), &source("b"), number(-2.0));
    let path = sog().path.as_str().to_owned();
    assert_eq!(
        refused(&store),
        [(path.clone(), "a".to_owned(), 2), (path, "b".to_owned(), 1)]
    );
}

#[test]
fn what_is_listed_is_bounded_and_goes_with_its_source() {
    let mut store = Store::new(Config::new().with_contracts());
    for n in 0..1000 {
        store.apply(secs(0), &sog(), &source(&format!("x:{n}")), number(-1.0));
    }
    assert_eq!(refused(&store).len(), 256);
    assert_eq!(store.outside_contract(), 1000);
    store.withdraw(&["x:".to_owned()]);
    assert!(refused(&store).is_empty());
}

// --- SPEC-0142: origin and observation ---------------------------------------------------------------

#[test]
fn a_reading_says_its_origin_and_which_statements_were_one_observation() {
    let mut store = Store::new(Config::new());
    let cell = store.cell();
    store.apply_group(
        secs(0),
        StatementOrigin::Input,
        [
            statement("first", 1.0, Basis::Measured, None),
            statement("second", 2.0, Basis::Measured, None),
        ],
    );
    store.apply_group(
        secs(0),
        StatementOrigin::Engine,
        [statement("third", 3.0, Basis::Computed, None)],
    );
    store.tick(secs(1));
    let view = cell.load();
    let sources = view.sources(&sog(), secs(1));
    let said: Vec<_> = sources
        .iter()
        .filter_map(|s| s.reading.as_ref())
        .map(|r| (r.origin, r.observation))
        .collect();
    assert_eq!(said.len(), 3);
    assert_eq!(said[0], said[1]);
    assert_eq!(said[0].0, StatementOrigin::Input);
    assert_eq!(said[2].0, StatementOrigin::Engine);
    assert!(said[2].1 > said[0].1);
}

#[test]
fn a_plugin_ai_or_replay_statement_does_not_reach_the_live_value() {
    let mut store = Store::new(Config::new());
    let cell = store.cell();
    store.apply_group(
        secs(0),
        StatementOrigin::Input,
        [statement("first", 1.0, Basis::Measured, None)],
    );
    for origin in [
        StatementOrigin::Plugin,
        StatementOrigin::Ai,
        StatementOrigin::Replay,
    ] {
        store.apply_group(
            secs(1),
            origin,
            [statement("first", 9.0, Basis::Measured, None)],
        );
    }
    store.tick(secs(1));
    let read = cell.load().get(&sog(), secs(1)).expect("a reading");
    assert_eq!((read.value, read.received), (Value::Number(1.0), secs(0)));
    assert_eq!(store.outside_origin(), 3);
}

// --- SPEC-0171: a key with no list, in a store with connections ----------------------------------

/// A store of two connections, `one` preferred, with no settings for any key.
fn two_connections() -> Store {
    Store::new(Config::new().with_devices(vec!["one:".into(), "two:".into()]))
}

// Criterion 7.
#[test]
fn a_preferred_source_takes_a_place_on_a_full_key_without_a_list() {
    let mut store = two_connections();
    for n in 0..MAX_SOURCES_PER_KEY {
        store.apply(
            ms(n as u64),
            &sog(),
            &source(&format!("two:s{n}")),
            number(1.0),
        );
    }
    store.apply(secs(1), &sog(), &source("one:new"), number(2.0));
    assert_eq!((store.refused(), store.evicted()), (0, 1));
    store.tick(secs(1));
    assert_eq!(snapshot(&store).selected(&sog()), Some(&source("one:new")));
    // One of the same connection takes no place from the others.
    store.apply(secs(1), &sog(), &source("two:late"), number(3.0));
    assert_eq!((store.refused(), store.evicted()), (1, 1));
}

// Criterion 8.
#[test]
fn a_source_of_a_connection_comes_before_one_of_none_on_a_key_without_a_list() {
    for names in [["computed", "two:gps"], ["two:gps", "computed"]] {
        let mut store = two_connections();
        for name in names {
            store.apply(secs(1), &sog(), &source(name), number(1.0));
        }
        store.tick(secs(1));
        assert_eq!(snapshot(&store).selected(&sog()), Some(&source("two:gps")));
    }
}

mod plausibility;
