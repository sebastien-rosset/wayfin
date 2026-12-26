//! SPEC-0150 criteria 5 and 6: the guard over NMEA 2000 messages.

#![allow(clippy::expect_used)] // A helper outside a test makes the guard.

use std::time::Duration;

use ingest::n2k::course::{CROSS_TRACK_ERROR, NAVIGATION_DATA, cross_track_error};
use ingest::output::{Decision, Held, Notice, Origin, OutputGuard, OutputKind, OutputPolicy};

fn guard() -> OutputGuard {
    let mut guard = OutputGuard::new(OutputPolicy::default()).expect("guard");
    guard.set_enabled(Duration::ZERO, OutputKind::CrossTrackPgn, true);
    guard
}

fn secs(n: u64) -> Duration {
    Duration::from_secs(n)
}

fn submit(
    guard: &mut OutputGuard,
    now: Duration,
    kind: OutputKind,
    origin: Origin,
    age: Duration,
) -> Decision {
    guard
        .submit_message(now, kind, origin, age, || cross_track_error(1, 5.0))
        .decision
}

#[test]
fn a_message_is_allowed_for_its_output() {
    let mut guard = guard();
    let now = secs(1);
    let decision = submit(
        &mut guard,
        now,
        OutputKind::CrossTrackPgn,
        Origin::Engine,
        secs(0),
    );
    let Decision::Message(message) = decision else {
        unreachable_decision(&decision);
        return;
    };
    assert_eq!(message.pgn(), CROSS_TRACK_ERROR);
    assert_eq!(message.priority(), 3);
    assert_eq!(message.data().len(), 8);
    assert!(OutputKind::CrossTrackPgn.autopilot());
    assert!(OutputKind::NavigationPgn.autopilot());
}

/// `panic!` is denied also in tests.
fn unreachable_decision(decision: &Decision) {
    assert!(matches!(decision, Decision::Message(_)), "{decision:?}");
}

#[test]
fn the_rules_of_an_output_hold_for_messages() {
    let kind = OutputKind::CrossTrackPgn;
    let mut off = OutputGuard::new(OutputPolicy::default()).expect("guard");
    let hold = Decision::Hold;
    assert_eq!(
        submit(&mut off, secs(1), kind, Origin::Engine, secs(0)),
        hold(Held::Disabled)
    );
    let mut guard = guard();
    assert_eq!(
        submit(&mut guard, secs(1), kind, Origin::Ai, secs(0)),
        hold(Held::NotEngine)
    );
    assert_eq!(
        submit(&mut guard, secs(1), kind, Origin::Engine, secs(3)),
        hold(Held::Stale)
    );
    assert!(matches!(
        submit(&mut guard, secs(2), kind, Origin::Engine, secs(0)),
        Decision::Message(_)
    ));
    assert_eq!(
        submit(&mut guard, secs(2), kind, Origin::Engine, secs(0)),
        hold(Held::TooSoon)
    );
    let notices = guard.tick(secs(7));
    assert!(
        matches!(notices[..], [Notice::Stopped { .. }]),
        "{notices:?}"
    );
}

#[test]
fn only_the_message_of_the_output_passes() {
    let mut guard = guard();
    guard.set_enabled(Duration::ZERO, OutputKind::NavigationPgn, true);
    guard.set_enabled(Duration::ZERO, OutputKind::Xte, true);
    // Cross track error where navigation data is wanted, and a message where a sentence is.
    for kind in [OutputKind::NavigationPgn, OutputKind::Xte] {
        assert_eq!(
            submit(&mut guard, secs(1), kind, Origin::Engine, secs(0)),
            Decision::Hold(Held::Rejected),
            "{kind:?}"
        );
    }
    let sentence = guard.submit(
        secs(1),
        OutputKind::CrossTrackPgn,
        Origin::Engine,
        secs(0),
        |_| Ok("$ECXTE,A,A,0.000,L,N,A*00".to_owned()),
    );
    assert_eq!(sentence.decision, Decision::Hold(Held::Rejected));
    assert_eq!(NAVIGATION_DATA, 129_284);
}
