//! Benchmark of the live data store (SPEC-0006, criterion 18).
//!
//! Reference load: 1000 keys; 16 reader threads each loading the snapshot and reading 20 keys at
//! 60 Hz; one writer applying 3000 reports per second and ticking at 20 Hz. It reports the 99th
//! percentile of `SnapshotCell::load`, the mean time of `apply` per report and the time of a publish
//! (a tick that publishes) against the proposed budgets in `goals/budgets.toml`, and enforces
//! nothing. Run with `cargo bench -p navcore --bench store -- [seconds] [stress]`; the default is 5 seconds. With
//! `stress` the readers load in a tight loop, to see contention on the lock; the budgets are for the
//! reference load without it. With `patterns` every key has a priority list of 8 patterns (4 sentence types
//! on 2 connections) and its source matches the last one, the worst case of SPEC-0006 criterion 19. With
//! `following` ten keys have a source on each of two devices, and nine of them follow the tenth (SPEC-0063,
//! criterion 11). With `targets=N` there are N AIS targets besides, each sending a motion every 5 s, and
//! the time of `apply_target` is reported too (SPEC-0066, criterion 15). With `course` a plotter sends ten types
//! of sentence about its course every second besides (SPEC-0069).
//!
//! This is the one place in the crate that reads the real clock to measure, which is the point of it.
#![allow(
    clippy::disallowed_methods,
    clippy::expect_used,
    clippy::print_stdout,
    clippy::print_stderr
)]

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use engine_api::KindReport;
use engine_api::MotionReport;
use engine_api::Replaces;
use engine_api::StaticReport;
use engine_api::TargetReport;
use engine_api::{CourseReport, CourseSays};
use engine_api::{Key, SourceId, Value};
use engine_api::{Kind, Motion, Static};
use geodesy::Position;
use navcore::store::Clock;
use navcore::store::Config;
use navcore::store::PathConfig;
use navcore::store::Report;
use navcore::store::SourcePattern;
use navcore::store::Store;
use navcore::store::SystemClock;

/// A position report of an AIS target.
fn motion(sent: u64) -> TargetReport {
    TargetReport {
        kind: Some(KindReport::Is(Kind::ClassA)),
        motion: Some(MotionReport {
            motion: Motion {
                position: Position::from_degrees((sent % 90) as f64, 5.0).ok(),
                speed: Some(5.0),
                ..Motion::new(Duration::from_secs(60))
            },
            outdated: false,
            second: None,
            replaces: Replaces::Always,
        }),
        ..TargetReport::default()
    }
}

/// One of ten types of sentence about the course of a plotter.
fn statement(sent: u64) -> CourseReport {
    let kind = sent % 10;
    CourseReport {
        source: SourceId::new(&format!("nmea0183:gps2:GP{kind}")),
        says: Some(CourseSays {
            names_destination: true,
            destination: Some("WAYPOINT1".into()),
            leg: (kind < 4).then_some(kind as u8),
            closing_speed: Some((kind as u8, 3.0)),
            ..CourseSays::default()
        }),
    }
}

/// Every other group of a target.
fn details() -> TargetReport {
    TargetReport {
        name: Some(Some("A NAME OF 20 LETTERS".into())),
        data: Some(StaticReport {
            data: Static {
                call_sign: Some("DABC".into()),
                ..Static::default()
            },
            has_call_sign: true,
        }),
        ..TargetReport::default()
    }
}

const KEYS: usize = 1000;
const READERS: usize = 16;
const READER_HZ: u64 = 60;
const REPORTS_PER_SECOND: u64 = 3000;
const TICK_HZ: u64 = 20;
/// With `following`: the keys with two sources, a leader and those that follow it.
const FOLLOWED: usize = 10;

/// The proposed budgets, in microseconds (`[store]` in `goals/budgets.toml`).
const LOAD_P99_US: f64 = 2.0;
const APPLY_US: f64 = 2.0;
const PUBLISH_US: f64 = 1000.0;

fn percentile(sorted: &[f64], fraction: f64) -> f64 {
    if sorted.is_empty() {
        return f64::NAN;
    }
    let index = ((sorted.len() as f64 - 1.0) * fraction).round() as usize;
    sorted[index.min(sorted.len() - 1)]
}

fn verdict(value: f64, budget: f64) -> &'static str {
    if value <= budget { "within" } else { "OVER" }
}

fn main() {
    // `cargo bench` passes `--bench`; the only argument that matters is a number of seconds.
    let arguments: Vec<String> = std::env::args().collect();
    let seconds = arguments
        .iter()
        .filter_map(|argument| argument.parse::<u64>().ok())
        .next()
        .unwrap_or(5);
    // `stress`: readers load in a tight loop instead of at 60 Hz, so the lock is contended and a
    // reader that waits for the writer shows up in the 99th percentile of `load`.
    let stress = arguments.iter().any(|argument| argument == "stress");
    let keys: Vec<Key> = (0..KEYS)
        .map(|n| Key::own(&format!("bench.key{n}")).expect("a valid path"))
        .collect();
    let patterns = arguments.iter().any(|argument| argument == "patterns");
    let source = SourceId::new("nmea0183:gps2:GPGLL");
    let course = arguments.iter().any(|argument| argument == "course");
    let plotter = SourceId::new("nmea0183:gps2:GP");
    let targets: u32 = arguments
        .iter()
        .find_map(|argument| argument.strip_prefix("targets=")?.parse().ok())
        .unwrap_or(0);
    let clock = SystemClock::new();
    let mut config = Config::new();
    if patterns {
        let priority: Vec<SourcePattern> = ["GGA", "GNS", "RMC", "GLL"]
            .iter()
            .flat_map(|kind| {
                ["nmea0183:gps1:", "nmea0183:gps2:"].map(|prefix| SourcePattern::Between {
                    prefix: prefix.into(),
                    suffix: (*kind).into(),
                })
            })
            .collect();
        for key in &keys {
            let path = PathConfig::new(Duration::from_secs(5)).expect("a timeout");
            config = config.with_path(key.clone(), path.with_pattern_priority(priority.clone()));
        }
    }
    let following = arguments.iter().any(|argument| argument == "following");
    let second = SourceId::new("nmea0183:gps1:GPGLL");
    if following {
        config = config.with_devices(vec!["nmea0183:gps1:".into(), "nmea0183:gps2:".into()]);
        for key in &keys[1..FOLLOWED] {
            config = config
                .with_following(key.clone(), keys[0].clone())
                .expect("a leader that follows nothing");
        }
    }
    let mut store = Store::new(config);
    let cell = store.cell();
    // Fill and publish once, so readers have 1000 keys from the start.
    for key in &keys {
        store.apply(clock.now(), key, &source, Report::good(Value::Number(0.0)));
    }
    if following {
        for key in &keys[..FOLLOWED] {
            store.apply(clock.now(), key, &second, Report::good(Value::Number(0.0)));
        }
    }
    for mmsi in 0..targets {
        store.apply_target(clock.now(), mmsi, &source, motion(0));
        store.apply_target(clock.now(), mmsi, &source, details());
    }
    store.tick(clock.now());

    let done = AtomicBool::new(false);
    let mut load_us: Vec<f64> = Vec::new();
    let mut apply_us: Vec<f64> = Vec::new();
    let mut publish_us: Vec<f64> = Vec::new();
    let mut target_us: Vec<f64> = Vec::new();

    std::thread::scope(|scope| {
        let readers: Vec<_> = (0..READERS)
            .map(|reader| {
                let (cell, keys, clock, done) = (&cell, &keys, &clock, &done);
                scope.spawn(move || {
                    let mut samples = Vec::new();
                    while !done.load(Ordering::Acquire) {
                        let start = Instant::now();
                        let held: std::sync::Arc<dyn engine_api::Snapshot> = cell.load();
                        samples.push(start.elapsed().as_nanos() as f64 / 1000.0);
                        let now = clock.now();
                        for key in keys.iter().skip(reader).step_by(KEYS / 20) {
                            std::hint::black_box(held.get(key, now));
                        }
                        if !stress {
                            std::thread::sleep(Duration::from_micros(1_000_000 / READER_HZ));
                        }
                    }
                    samples
                })
            })
            .collect();

        let begin = Instant::now();
        let mut next_tick = begin;
        let mut sent = 0u64;
        let mut heard = 0u64;
        let mut said = 0u64;
        while begin.elapsed() < Duration::from_secs(seconds) {
            // Reports are due at a steady rate: catch up to where the clock says we should be.
            let due = (begin.elapsed().as_secs_f64() * REPORTS_PER_SECOND as f64) as u64;
            while sent < due {
                let key = &keys[(sent as usize * 7) % KEYS];
                let at = clock.now();
                // The two sources of a key take turns: each key is due three times a second.
                let turn = sent / KEYS as u64 % 2 == 1;
                let source = if following && turn && (sent as usize * 7) % KEYS < FOLLOWED {
                    &second
                } else {
                    &source
                };
                let start = Instant::now();
                store.apply(at, key, source, Report::good(Value::Number(sent as f64)));
                apply_us.push(start.elapsed().as_nanos() as f64 / 1000.0);
                sent += 1;
            }
            while course && said < begin.elapsed().as_secs() * 10 {
                store.apply_course(clock.now(), &plotter, statement(said));
                said += 1;
            }
            let due = (begin.elapsed().as_secs_f64() * f64::from(targets) / 5.0) as u64;
            while heard < due {
                let mmsi = (heard % u64::from(targets)) as u32;
                let (at, report) = (clock.now(), motion(heard));
                let start = Instant::now();
                store.apply_target(at, mmsi, &source, report);
                target_us.push(start.elapsed().as_nanos() as f64 / 1000.0);
                heard += 1;
            }
            if Instant::now() >= next_tick {
                let start = Instant::now();
                let published = store.tick(clock.now());
                if published {
                    publish_us.push(start.elapsed().as_nanos() as f64 / 1000.0);
                }
                next_tick += Duration::from_micros(1_000_000 / TICK_HZ);
            }
            std::thread::sleep(Duration::from_micros(200));
        }
        done.store(true, Ordering::Release);
        for reader in readers {
            load_us.extend(reader.join().expect("a reader did not panic"));
        }
    });

    load_us.sort_by(f64::total_cmp);
    publish_us.sort_by(f64::total_cmp);
    apply_us.sort_by(f64::total_cmp);
    let applied = apply_us.len();
    let load_p99 = percentile(&load_us, 0.99);
    let apply_mean = apply_us.iter().sum::<f64>() / applied.max(1) as f64;
    let publish_p99 = percentile(&publish_us, 0.99);
    println!(
        "store benchmark{}: {KEYS} keys, {READERS} readers {}, {REPORTS_PER_SECOND} reports/s, tick {TICK_HZ} Hz, {seconds} s",
        if stress { " (stress)" } else { "" },
        if stress {
            "in a tight loop".to_string()
        } else {
            format!("at {READER_HZ} Hz")
        }
    );
    println!(
        "  load    p99 {load_p99:8.3} us  (p50 {:.3}, max {:.3}, n {})  budget {LOAD_P99_US} us: {}",
        percentile(&load_us, 0.5),
        percentile(&load_us, 1.0),
        load_us.len(),
        verdict(load_p99, LOAD_P99_US)
    );
    println!(
        "  apply   mean {apply_mean:7.3} us  (p99 {:.3}, max {:.3}, n {applied})  budget {APPLY_US} us (mean): {}",
        percentile(&apply_us, 0.99),
        percentile(&apply_us, 1.0),
        verdict(apply_mean, APPLY_US)
    );
    if targets > 0 {
        target_us.sort_by(f64::total_cmp);
        let mean = target_us.iter().sum::<f64>() / target_us.len().max(1) as f64;
        println!(
            "  target  mean {mean:7.3} us  (p99 {:.3}, max {:.3}, n {}, {targets} targets)  budget {APPLY_US} us (mean): {}",
            percentile(&target_us, 0.99),
            percentile(&target_us, 1.0),
            target_us.len(),
            verdict(mean, APPLY_US)
        );
    }
    println!(
        "  publish p99 {publish_p99:8.3} us  (p50 {:.3}, max {:.3}, n {})  budget {PUBLISH_US} us: {}",
        percentile(&publish_us, 0.5),
        percentile(&publish_us, 1.0),
        publish_us.len(),
        verdict(publish_p99, PUBLISH_US)
    );
}
