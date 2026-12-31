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

// SPEC-0238, criteria 6 and 7.
#[test]
fn a_clock_shows_what_it_showed_and_what_has_run_since_at_its_speed() {
    let mut state = State {
        changed: Duration::from_secs(1),
        shown: Duration::from_secs(10),
        speed: 4.0,
        paused: false,
    };
    assert_eq!(state.at(Duration::from_secs(3)), Duration::from_secs(18));
    state.paused = true;
    assert_eq!(state.at(Duration::from_secs(3)), Duration::from_secs(10));
}

// SPEC-0238, criteria 6 and 7.
#[test]
fn a_clock_says_its_speed_and_whether_it_is_paused() {
    let clock = RunClock::new();
    assert!(!clock.paused());
    clock.set_speed(5.0);
    assert!((clock.speed() - 5.0).abs() < f64::EPSILON);
}
