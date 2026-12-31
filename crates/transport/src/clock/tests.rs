use std::thread::sleep;

use super::*;

// SPEC-0238, criteria 6 and 7.
#[test]
fn a_clock_runs_at_its_speed_and_stands_while_paused() {
    let clock = RunClock::new();
    clock.set_speed(100.0);
    sleep(Duration::from_millis(20));
    let fast = clock.elapsed();
    assert!(fast >= Duration::from_secs(2), "{fast:?}");
    clock.set_paused(true);
    let stood = clock.elapsed();
    sleep(Duration::from_millis(20));
    assert_eq!(clock.elapsed(), stood);
    assert!(clock.paused());
    clock.set_speed(1.0);
    assert_eq!(clock.elapsed(), stood);
    clock.set_paused(false);
    assert!(clock.elapsed() >= stood);
    assert!((clock.speed() - 1.0).abs() < f64::EPSILON);
}
