//! Tests for SPEC-0020 criteria 19 to 23 (connection policy).

use std::time::Duration;

use proptest::prelude::*;

use super::*;

fn secs(s: u64) -> Duration {
    Duration::from_secs(s)
}

fn ms(m: u64) -> Duration {
    Duration::from_millis(m)
}

/// The documented numbers, without jitter and without a silence timeout.
fn plain() -> LinkPolicy {
    LinkPolicy {
        jitter_percent: 0,
        silence_timeout: None,
        ..LinkPolicy::default()
    }
}

#[test]
fn the_defaults_are_the_documented_ones() {
    let p = LinkPolicy::default();
    assert_eq!(p.initial_backoff, secs(1));
    assert_eq!(p.max_backoff, secs(30));
    assert_eq!(p.stable_after, secs(10));
    assert_eq!(p.silence_timeout, Some(secs(10)));
    assert_eq!(p.jitter_percent, 20);
}

// --- criterion 19 -------------------------------------------------------------------------------

#[test]
fn a_new_link_opens_at_once_whatever_the_time() {
    for now in [secs(0), secs(5), secs(100_000)] {
        assert_eq!(Link::new(plain()).poll(now), Action::Open);
    }
}

#[test]
fn while_the_open_is_in_progress_there_is_nothing_to_do() {
    let mut link = Link::new(plain());
    assert_eq!(link.poll(secs(0)), Action::Open);
    assert_eq!(link.poll(secs(1)), Action::Idle);
    assert_eq!(link.poll(secs(1000)), Action::Idle);
}

#[test]
fn an_open_link_with_no_timeout_is_idle() {
    let mut link = Link::new(plain());
    link.poll(secs(0));
    link.opened(secs(1));
    assert_eq!(link.poll(secs(2)), Action::Idle);
    assert_eq!(link.poll(secs(100_000)), Action::Idle);
}

// --- criterion 20 -------------------------------------------------------------------------------

#[test]
fn failures_back_off_by_doubling_to_the_cap() {
    let mut link = Link::new(plain());
    let mut now = secs(100);
    let mut delays = Vec::new();
    for _ in 0..8 {
        assert_eq!(link.poll(now), Action::Open);
        link.open_failed(now, 0);
        // Not yet.
        let Action::WaitUntil(until) = link.poll(now) else {
            panic!("expected a wait");
        };
        delays.push(until - now);
        assert_eq!(link.poll(until - ms(1)), Action::WaitUntil(until));
        now = until;
    }
    assert_eq!(delays, [1, 2, 4, 8, 16, 30, 30, 30].map(secs).to_vec());
}

#[test]
fn a_lost_connection_waits_the_first_delay_and_then_opens() {
    let mut link = Link::new(plain());
    link.poll(secs(0));
    link.opened(secs(0));
    link.lost(secs(5), 0);
    assert_eq!(link.poll(secs(5)), Action::WaitUntil(secs(6)));
    assert_eq!(link.poll(secs(6)), Action::Open);
    assert_eq!(link.poll(secs(6)), Action::Idle);
}

#[test]
fn a_success_does_not_reset_the_delay_by_itself() {
    // Up for 1 s, lost, up for 1 s, lost: a flapping link keeps growing (criterion 22).
    let mut link = Link::new(plain());
    let mut now = secs(0);
    let mut delays = Vec::new();
    for _ in 0..4 {
        assert_eq!(link.poll(now), Action::Open);
        link.opened(now);
        now += secs(1);
        link.lost(now, 0);
        let Action::WaitUntil(until) = link.poll(now) else {
            panic!("expected a wait");
        };
        delays.push(until - now);
        now = until;
    }
    assert_eq!(delays, [1, 2, 4, 8].map(secs).to_vec());
}

#[test]
fn the_cap_is_the_policys_cap() {
    let policy = LinkPolicy {
        initial_backoff: secs(2),
        max_backoff: secs(5),
        ..plain()
    };
    let mut link = Link::new(policy);
    let mut now = secs(0);
    let mut delays = Vec::new();
    for _ in 0..4 {
        link.poll(now);
        link.open_failed(now, 0);
        let Action::WaitUntil(until) = link.poll(now) else {
            panic!()
        };
        delays.push(until - now);
        now = until;
    }
    assert_eq!(delays, [2, 4, 5, 5].map(secs).to_vec());
}

#[test]
fn a_thousand_failures_never_overflow() {
    let mut link = Link::new(plain());
    let mut now = secs(0);
    for _ in 0..1000 {
        link.poll(now);
        link.open_failed(now, 0);
        let Action::WaitUntil(until) = link.poll(now) else {
            panic!()
        };
        assert!(until - now <= secs(30));
        now = until;
    }
}

// --- criterion 21 -------------------------------------------------------------------------------

#[test]
fn the_jitter_moves_a_delay_within_the_percentage() {
    let policy = LinkPolicy {
        jitter_percent: 20,
        ..plain()
    };
    let mut lowest = Duration::MAX;
    let mut highest = Duration::ZERO;
    for jitter in 0..41 {
        let mut link = Link::new(policy);
        link.poll(secs(0));
        link.open_failed(secs(0), jitter);
        let Action::WaitUntil(until) = link.poll(secs(0)) else {
            panic!()
        };
        lowest = lowest.min(until);
        highest = highest.max(until);
    }
    assert_eq!(lowest, ms(800));
    assert_eq!(highest, ms(1200));
}

#[test]
fn the_same_jitter_gives_the_same_delay() {
    let policy = LinkPolicy {
        jitter_percent: 20,
        ..plain()
    };
    let delay = |jitter| {
        let mut link = Link::new(policy);
        link.poll(secs(0));
        link.open_failed(secs(0), jitter);
        link.poll(secs(0))
    };
    assert_eq!(delay(7), delay(7));
    assert_ne!(delay(0), delay(20));
}

proptest! {
    #[test]
    fn a_delay_never_leaves_its_band_or_passes_the_cap(
        jitter in any::<u32>(),
        percent in 0u8..=100,
        failures in 0usize..20,
    ) {
        let policy = LinkPolicy { jitter_percent: percent, ..plain() };
        let mut link = Link::new(policy);
        let mut now = secs(0);
        for _ in 0..failures {
            link.poll(now);
            link.open_failed(now, 0);
            if let Action::WaitUntil(t) = link.poll(now) { now = t; }
        }
        let nominal = {
            let mut d = secs(1);
            for _ in 0..failures { d = (d * 2).min(secs(30)); }
            d
        };
        link.poll(now);
        link.open_failed(now, jitter);
        // A jitter that takes the whole delay away (100 percent, lowest offset) is "open now".
        let delay = match link.poll(now) {
            Action::WaitUntil(until) => until - now,
            Action::Open => Duration::ZERO,
            other => panic!("unexpected {other:?}"),
        };
        let low = nominal.mul_f64(f64::from(100 - u32::from(percent)) / 100.0);
        let high = nominal.mul_f64(f64::from(100 + u32::from(percent)) / 100.0).min(secs(30));
        prop_assert!(delay + ms(1) >= low, "{delay:?} < {low:?}");
        prop_assert!(delay <= high + ms(1), "{delay:?} > {high:?}");
        prop_assert!(delay <= secs(30));
    }
}

#[test]
fn a_jitter_of_a_hundred_percent_can_take_the_whole_delay_away() {
    // 1050570921 % 201 == 0: the lowest offset of a band of -100 to +100 percent.
    let policy = LinkPolicy {
        jitter_percent: 100,
        ..plain()
    };
    let mut link = Link::new(policy);
    link.poll(secs(0));
    link.open_failed(secs(0), 1_050_570_921);
    assert_eq!(link.poll(secs(0)), Action::Open);
    // The same jitter at 20 percent leaves a delay.
    let mut link = Link::new(plain());
    link.poll(secs(0));
    link.open_failed(secs(0), 1_050_570_921);
    assert!(matches!(link.poll(secs(0)), Action::WaitUntil(_)));
}

// --- criterion 22 -------------------------------------------------------------------------------

#[test]
fn a_connection_that_was_stable_resets_the_delay() {
    let mut link = Link::new(plain());
    // Three failures: the next delay would be 8 s.
    let mut now = secs(0);
    for _ in 0..3 {
        link.poll(now);
        link.open_failed(now, 0);
        let Action::WaitUntil(t) = link.poll(now) else {
            panic!()
        };
        now = t;
    }
    assert_eq!(link.poll(now), Action::Open);
    link.opened(now);
    link.lost(now + secs(10), 0);
    // Up for exactly the stable time: reset.
    assert_eq!(link.poll(now + secs(10)), Action::WaitUntil(now + secs(11)));
}

#[test]
fn a_connection_just_short_of_stable_does_not() {
    let mut link = Link::new(plain());
    let mut now = secs(0);
    for _ in 0..3 {
        link.poll(now);
        link.open_failed(now, 0);
        let Action::WaitUntil(t) = link.poll(now) else {
            panic!()
        };
        now = t;
    }
    assert_eq!(link.poll(now), Action::Open);
    link.opened(now);
    link.lost(now + secs(10) - ms(1), 0);
    assert_eq!(
        link.poll(now + secs(10)),
        Action::WaitUntil(now + secs(10) - ms(1) + secs(8))
    );
}

#[test]
fn data_does_not_make_a_short_connection_stable() {
    let mut link = Link::new(plain());
    link.poll(secs(0));
    link.open_failed(secs(0), 0);
    link.poll(secs(1));
    link.opened(secs(1));
    for t in 2..8 {
        link.data(secs(t));
    }
    link.lost(secs(8), 0);
    // One failure before; the connection lasted 7 s: the delay doubles to 2 s.
    assert_eq!(link.poll(secs(8)), Action::WaitUntil(secs(10)));
}

// --- criterion 23 -------------------------------------------------------------------------------

fn quiet(timeout: u64) -> LinkPolicy {
    LinkPolicy {
        silence_timeout: Some(secs(timeout)),
        ..plain()
    }
}

#[test]
fn silence_closes_the_link_once() {
    let mut link = Link::new(quiet(10));
    link.poll(secs(0));
    link.opened(secs(0));
    assert_eq!(link.poll(secs(5)), Action::WaitUntil(secs(10)));
    assert_eq!(link.poll(secs(10) - ms(1)), Action::WaitUntil(secs(10)));
    assert_eq!(link.poll(secs(10)), Action::Close);
    // Once: until the caller reports the loss there is nothing more to say.
    assert_eq!(link.poll(secs(10)), Action::Idle);
    assert_eq!(link.poll(secs(11)), Action::Idle);
    link.lost(secs(11), 0);
    assert_eq!(link.poll(secs(11)), Action::WaitUntil(secs(12)));
    assert_eq!(link.poll(secs(12)), Action::Open);
}

#[test]
fn data_moves_the_deadline() {
    let mut link = Link::new(quiet(10));
    link.poll(secs(0));
    link.opened(secs(0));
    link.data(secs(8));
    assert_eq!(link.poll(secs(10)), Action::WaitUntil(secs(18)));
    link.data(secs(17));
    assert_eq!(link.poll(secs(18)), Action::WaitUntil(secs(27)));
    assert_eq!(link.poll(secs(27)), Action::Close);
}

#[test]
fn the_deadline_counts_from_the_open_when_no_data_came() {
    let mut link = Link::new(quiet(10));
    link.poll(secs(100));
    link.opened(secs(103));
    assert_eq!(link.poll(secs(104)), Action::WaitUntil(secs(113)));
}

#[test]
fn a_link_that_closed_for_silence_counts_its_up_time_for_stability() {
    let mut link = Link::new(quiet(15));
    link.poll(secs(0));
    link.open_failed(secs(0), 0);
    link.poll(secs(1));
    link.opened(secs(1));
    assert_eq!(link.poll(secs(16)), Action::Close);
    link.lost(secs(16), 0);
    // It was up 15 s, which is stable: the delay starts again at 1 s.
    assert_eq!(link.poll(secs(16)), Action::WaitUntil(secs(17)));
}

#[test]
fn without_a_timeout_silence_is_never_a_reason() {
    let mut link = Link::new(plain());
    link.poll(secs(0));
    link.opened(secs(0));
    for t in [10, 1000, 1_000_000] {
        assert_eq!(link.poll(secs(t)), Action::Idle);
    }
}

#[test]
fn events_in_the_wrong_state_are_harmless() {
    let mut link = Link::new(plain());
    // Data, a loss, an open and a failed open before the caller was told to open: nothing changes.
    let before = link.state;
    link.data(secs(1));
    link.lost(secs(2), 0);
    link.opened(secs(3));
    link.open_failed(secs(4), 0);
    assert_eq!(link.state, before);
    assert_eq!(link.poll(secs(5)), Action::Open);
    // A second `opened` does not restart the connection's clock, and data before the first is
    // ignored.
    link.opened(secs(6));
    link.opened(secs(100));
    link.open_failed(secs(101), 0);
    assert!(matches!(link.state, State::Up { since, .. } if since == secs(6)));
    // Data older than the last is not a step back.
    link.data(secs(50));
    link.data(secs(10));
    assert!(matches!(link.state, State::Up { last_data, .. } if last_data == secs(50)));
}

// --- SPEC-0030 criterion 13: nothing to open yet --------------------------------------------------

#[test]
fn nothing_to_open_yet_is_not_a_failure() {
    let mut link = Link::new(plain());
    assert_eq!(link.poll(ms(0)), Action::Open);
    // Many times over: each says `Open` again at once, with no back-off and no failure counted.
    for step in 1..50 {
        link.not_ready();
        assert_eq!(link.poll(ms(step)), Action::Open, "step {step}");
    }
    // A real failure afterwards starts the back-off from the first delay, not from a long one.
    link.open_failed(ms(60), 0);
    assert_eq!(
        link.poll(ms(60)),
        Action::WaitUntil(ms(60) + plain().initial_backoff)
    );
}

#[test]
fn not_ready_only_applies_while_opening() {
    let mut link = Link::new(plain());
    // Before any open: still due at once, unchanged.
    link.not_ready();
    assert_eq!(link.poll(ms(0)), Action::Open);
    link.opened(ms(1));
    // Up: ignored.
    link.not_ready();
    assert_eq!(link.poll(ms(2)), Action::Idle);
    link.lost(ms(3), 0);
    // Down with a back-off: ignored, the delay stands.
    link.not_ready();
    assert_eq!(
        link.poll(ms(4)),
        Action::WaitUntil(ms(3) + plain().initial_backoff)
    );
}
