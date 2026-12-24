//! Benchmark of one assessment of the targets (SPEC-0108, criterion 10): 2000 targets all on a
//! collision course, the worst case, and 2000 that pass clear, against a proposed 5 ms. It reports and
//! enforces nothing. Run with `cargo bench -p navcore --bench collision`.
#![allow(clippy::disallowed_methods, clippy::expect_used, clippy::print_stdout)]

use std::sync::Arc;
use std::time::{Duration, Instant};

use engine_api::{Group, Kind, Monotonic, Motion, Quality, SourceId, Target, TargetDetails};
use geodesy::{Angle, Position};
use navcore::alerts::Alerts;
use navcore::collision::{Assessor, Own};

const TARGETS: u32 = 2000;
const ROUNDS: u64 = 100;

fn target(number: u32, metres_east: f64) -> Target {
    let mut motion = Motion::new(Duration::from_secs(3600));
    let east = metres_east / 78_847.0;
    motion.position = Some(Position::from_degrees(45.02, 7.0 + east).expect("a position"));
    motion.speed = Some(5.0);
    motion.course = Some(Angle::from_degrees(180.0));
    let at = Monotonic::from_millis(0);
    Target {
        mmsi: 244_000_000 + number,
        kind: Kind::ClassA,
        own: false,
        first_heard: at,
        last_heard: at,
        max_future: Duration::from_secs(1),
        motion: Some(Group {
            value: motion,
            source: SourceId::new("ais"),
            received: at,
            quality: Quality::Good,
        }),
        last_position: None,
        details: Arc::<TargetDetails>::default(),
        beacon: None,
    }
}

fn main() {
    let own = Own {
        position: Position::from_degrees(45.0, 7.0).expect("a position"),
        speed: Some(5.0),
        course: Some(Angle::from_degrees(0.0)),
    };
    for (name, apart) in [("clear", 5000.0), ("all dangerous", 0.0)] {
        let targets: Vec<Target> = (0..TARGETS).map(|n| target(n, apart)).collect();
        let (mut assessor, mut alerts) = (Assessor::default(), Alerts::default());
        let started = Instant::now();
        for round in 1..=ROUNDS {
            let now = Monotonic::from_millis(round * 1000);
            assessor.step(Some(own), targets.iter(), &mut alerts, now);
        }
        let each = started.elapsed() / u32::try_from(ROUNDS).expect("small");
        println!("{name}: {each:?} an assessment of {TARGETS} targets (proposed: under 5 ms)");
    }
}
