//! Tests for SPEC-0022 criteria 11 to 21 (the output guard).

use std::cell::Cell;
use std::time::Duration;

use super::*;

fn secs(s: f64) -> Duration {
    Duration::from_secs_f64(s)
}

fn guard() -> OutputGuard {
    OutputGuard::new(OutputPolicy::default()).unwrap()
}

/// A guard with every output on since time zero.
fn enabled() -> OutputGuard {
    let mut g = guard();
    for kind in OutputKind::ALL {
        g.set_enabled(Duration::ZERO, kind, true);
    }
    g
}

/// A sentence of `talker` with the formatter of `kind` and a right checksum.
fn made(talker: &str, formatter: &str) -> String {
    let body = format!("{talker}{formatter},test");
    format!("${body}*{:02X}", crate::nmea0183::checksum(&body))
}

fn text(kind: OutputKind) -> String {
    made("EC", &format!("{kind:?}").to_uppercase())
}

/// Submits a value of the engine that is `age` old, counting the calls of the encoder.
fn submit(
    g: &mut OutputGuard,
    now: f64,
    kind: OutputKind,
    origin: Origin,
    age: f64,
    calls: &Cell<u32>,
) -> Outcome {
    g.submit(secs(now), kind, origin, secs(age), |_| {
        calls.set(calls.get() + 1);
        Ok(text(kind))
    })
}

fn fresh(g: &mut OutputGuard, now: f64, kind: OutputKind) -> Outcome {
    submit(g, now, kind, Origin::Engine, 0.0, &Cell::new(0))
}

fn stopped(kind: OutputKind, reason: StopReason) -> Option<Notice> {
    Some(Notice::Stopped { kind, reason })
}

// --- criterion 11: off by default --------------------------------------------------------------------------

#[test]
fn every_output_is_off_in_a_new_guard() {
    let mut g = guard();
    for kind in OutputKind::ALL {
        assert!(!g.is_enabled(kind));
        let calls = Cell::new(0);
        let outcome = submit(&mut g, 10.0, kind, Origin::Engine, 0.0, &calls);
        assert_eq!(outcome.decision, Decision::Hold(Held::Disabled), "{kind:?}");
        assert_eq!(outcome.notice, None);
        assert_eq!(calls.get(), 0);
    }
    assert!(g.tick(secs(1000.0)).is_empty());
}

#[test]
fn an_output_is_enabled_on_its_own() {
    let mut g = guard();
    g.set_enabled(Duration::ZERO, OutputKind::Apb, true);
    for kind in OutputKind::ALL {
        assert_eq!(g.is_enabled(kind), kind == OutputKind::Apb, "{kind:?}");
    }
    assert_eq!(
        fresh(&mut g, 1.0, OutputKind::Rmb).decision,
        Decision::Hold(Held::Disabled)
    );
}

// --- criterion 12: a send --------------------------------------------------------------------------------------

#[test]
fn a_fresh_value_of_the_engine_is_sent_with_the_talker_of_the_policy() {
    let policy = OutputPolicy {
        talker: Talker::new("II").unwrap(),
        ..OutputPolicy::default()
    };
    let mut g = OutputGuard::new(policy).unwrap();
    g.set_enabled(Duration::ZERO, OutputKind::Apb, true);
    let mut seen = None;
    let outcome = g.submit(
        secs(1.0),
        OutputKind::Apb,
        Origin::Engine,
        Duration::ZERO,
        |talker| {
            seen = Some(talker);
            Ok(made("II", "APB"))
        },
    );
    assert_eq!(
        outcome.decision,
        Decision::Send(Sentence(made("II", "APB")))
    );
    assert_eq!(outcome.notice, None);
    assert_eq!(seen.unwrap().as_str(), "II");
}

// --- criterion 13: only the engine ----------------------------------------------------------------------------------

#[test]
fn a_value_that_is_not_the_engines_is_never_encoded_or_sent() {
    for origin in [Origin::Plugin, Origin::Ai, Origin::Replay] {
        let mut g = enabled();
        let calls = Cell::new(0);
        let outcome = submit(&mut g, 1.0, OutputKind::Apb, origin, 0.0, &calls);
        assert_eq!(
            outcome.decision,
            Decision::Hold(Held::NotEngine),
            "{origin:?}"
        );
        assert_eq!(outcome.notice, stopped(OutputKind::Apb, StopReason::Origin));
        assert_eq!(calls.get(), 0);
        // Once.
        let again = submit(&mut g, 2.0, OutputKind::Apb, origin, 0.0, &calls);
        assert_eq!(again.decision, Decision::Hold(Held::NotEngine));
        assert_eq!(again.notice, None);
        assert_eq!(calls.get(), 0);
    }
}

#[test]
fn the_origin_is_checked_before_the_age() {
    let mut g = enabled();
    let calls = Cell::new(0);
    let outcome = submit(&mut g, 1.0, OutputKind::Apb, Origin::Ai, 100.0, &calls);
    assert_eq!(outcome.decision, Decision::Hold(Held::NotEngine));
    assert_eq!(outcome.notice, stopped(OutputKind::Apb, StopReason::Origin));
}

// --- criterion 14: stale input ----------------------------------------------------------------------------------------

#[test]
fn a_value_older_than_two_seconds_is_held_and_never_sent_later() {
    let mut g = enabled();
    let calls = Cell::new(0);
    let outcome = submit(&mut g, 1.0, OutputKind::Rmb, Origin::Engine, 2.001, &calls);
    assert_eq!(outcome.decision, Decision::Hold(Held::Stale));
    assert_eq!(outcome.notice, stopped(OutputKind::Rmb, StopReason::Stale));
    assert_eq!(calls.get(), 0);
    let again = submit(&mut g, 2.0, OutputKind::Rmb, Origin::Engine, 5.0, &calls);
    assert_eq!(again.decision, Decision::Hold(Held::Stale));
    assert_eq!(again.notice, None);
    assert_eq!(calls.get(), 0);
}

#[test]
fn a_value_exactly_two_seconds_old_is_still_fresh() {
    let mut g = enabled();
    let outcome = submit(
        &mut g,
        1.0,
        OutputKind::Rmb,
        Origin::Engine,
        2.0,
        &Cell::new(0),
    );
    assert_eq!(
        outcome.decision,
        Decision::Send(Sentence(text(OutputKind::Rmb)))
    );
}

// --- criterion 15: rate limits ----------------------------------------------------------------------------------------------

#[test]
fn a_second_value_too_soon_is_held_without_a_notice() {
    let mut g = enabled();
    assert_eq!(
        fresh(&mut g, 10.0, OutputKind::Xte).decision,
        Decision::Send(Sentence(text(OutputKind::Xte)))
    );
    for now in [10.0, 10.5, 10.999] {
        let calls = Cell::new(0);
        let outcome = submit(&mut g, now, OutputKind::Xte, Origin::Engine, 0.0, &calls);
        assert_eq!(outcome.decision, Decision::Hold(Held::TooSoon), "{now}");
        assert_eq!(outcome.notice, None);
        assert_eq!(calls.get(), 0);
    }
    // The interval runs from the last send, not from the tries.
    assert_eq!(
        fresh(&mut g, 11.0, OutputKind::Xte).decision,
        Decision::Send(Sentence(text(OutputKind::Xte)))
    );
}

#[test]
fn each_output_has_its_own_interval_and_a_waypoint_waits_ten_seconds() {
    let mut g = enabled();
    assert!(matches!(
        fresh(&mut g, 10.0, OutputKind::Apb).decision,
        Decision::Send(_)
    ));
    assert!(matches!(
        fresh(&mut g, 10.0, OutputKind::Rmb).decision,
        Decision::Send(_)
    ));
    assert!(matches!(
        fresh(&mut g, 10.0, OutputKind::Wpl).decision,
        Decision::Send(_)
    ));
    assert_eq!(
        fresh(&mut g, 19.999, OutputKind::Wpl).decision,
        Decision::Hold(Held::TooSoon)
    );
    assert!(matches!(
        fresh(&mut g, 20.0, OutputKind::Wpl).decision,
        Decision::Send(_)
    ));
    assert!(matches!(
        fresh(&mut g, 11.0, OutputKind::Apb).decision,
        Decision::Send(_)
    ));
}

#[test]
fn a_hold_for_age_does_not_move_the_interval() {
    let mut g = enabled();
    assert!(matches!(
        fresh(&mut g, 10.0, OutputKind::Apb).decision,
        Decision::Send(_)
    ));
    let _ = submit(
        &mut g,
        10.5,
        OutputKind::Apb,
        Origin::Engine,
        9.0,
        &Cell::new(0),
    );
    assert!(matches!(
        fresh(&mut g, 11.0, OutputKind::Apb).decision,
        Decision::Send(_)
    ));
}

// --- criterion 16: resumed ---------------------------------------------------------------------------------------------------------

#[test]
fn an_output_that_stopped_says_so_when_it_sends_again() {
    let mut g = enabled();
    let stale = submit(
        &mut g,
        1.0,
        OutputKind::Bod,
        Origin::Engine,
        3.0,
        &Cell::new(0),
    );
    assert_eq!(stale.notice, stopped(OutputKind::Bod, StopReason::Stale));
    let back = fresh(&mut g, 2.0, OutputKind::Bod);
    assert_eq!(
        back.decision,
        Decision::Send(Sentence(text(OutputKind::Bod)))
    );
    assert_eq!(
        back.notice,
        Some(Notice::Resumed {
            kind: OutputKind::Bod
        })
    );
    let next = fresh(&mut g, 3.0, OutputKind::Bod);
    assert_eq!(next.notice, None);
}

#[test]
fn another_output_is_not_affected_by_a_stop() {
    let mut g = enabled();
    let _ = submit(
        &mut g,
        1.0,
        OutputKind::Bod,
        Origin::Engine,
        3.0,
        &Cell::new(0),
    );
    let other = fresh(&mut g, 1.0, OutputKind::Apb);
    assert_eq!(other.notice, None);
}

// --- criterion 17: the encoder refuses ------------------------------------------------------------------------------------------------

#[test]
fn an_encoder_error_holds_the_output_and_stops_it_once() {
    let mut g = enabled();
    let refuse = |g: &mut OutputGuard, now: f64| {
        g.submit(
            secs(now),
            OutputKind::Rmb,
            Origin::Engine,
            Duration::ZERO,
            |_| Err(EncodeError::TooLong),
        )
    };
    let first = refuse(&mut g, 1.0);
    assert_eq!(
        first.decision,
        Decision::Hold(Held::Encode(EncodeError::TooLong))
    );
    assert_eq!(first.notice, stopped(OutputKind::Rmb, StopReason::Invalid));
    let second = refuse(&mut g, 3.0);
    assert_eq!(
        second.decision,
        Decision::Hold(Held::Encode(EncodeError::TooLong))
    );
    assert_eq!(second.notice, None);
    // A send does not count as one when the encoder refused: the interval is free.
    assert!(matches!(
        fresh(&mut g, 3.0, OutputKind::Rmb).decision,
        Decision::Send(_)
    ));
}

// --- criterion 18: the watchdog ------------------------------------------------------------------------------------------------------------

#[test]
fn an_enabled_autopilot_output_that_sends_nothing_raises_a_caution_after_five_seconds() {
    let mut g = guard();
    for kind in OutputKind::ALL {
        g.set_enabled(secs(10.0), kind, true);
    }
    assert!(g.tick(secs(14.999)).is_empty());
    let notices = g.tick(secs(15.0));
    let expected: Vec<Notice> = OutputKind::ALL
        .into_iter()
        .filter(|k| k.autopilot())
        .map(|kind| Notice::Stopped {
            kind,
            reason: StopReason::Silent,
        })
        .collect();
    assert_eq!(notices, expected);
    assert_eq!(notices.len(), 8);
    // Once.
    assert!(g.tick(secs(16.0)).is_empty());
    assert!(g.tick(secs(100.0)).is_empty());
}

#[test]
fn a_send_feeds_the_watchdog_of_its_own_output() {
    let mut g = enabled();
    assert!(matches!(
        fresh(&mut g, 4.0, OutputKind::Apb).decision,
        Decision::Send(_)
    ));
    let notices = g.tick(secs(5.0));
    assert!(!notices.contains(&Notice::Stopped {
        kind: OutputKind::Apb,
        reason: StopReason::Silent
    }));
    assert!(notices.contains(&Notice::Stopped {
        kind: OutputKind::Rmb,
        reason: StopReason::Silent
    }));
    assert!(g.tick(secs(8.999)).is_empty());
    assert_eq!(
        g.tick(secs(9.0)),
        vec![Notice::Stopped {
            kind: OutputKind::Apb,
            reason: StopReason::Silent
        }]
    );
}

#[test]
fn a_silent_output_that_sends_again_resumes_and_can_go_silent_again() {
    let mut g = enabled();
    let _ = g.tick(secs(5.0));
    let back = fresh(&mut g, 6.0, OutputKind::Apb);
    assert_eq!(
        back.notice,
        Some(Notice::Resumed {
            kind: OutputKind::Apb
        })
    );
    assert!(g.tick(secs(10.999)).iter().all(|n| !matches!(
        n,
        Notice::Stopped {
            kind: OutputKind::Apb,
            ..
        }
    )));
    assert_eq!(
        g.tick(secs(11.0)),
        vec![Notice::Stopped {
            kind: OutputKind::Apb,
            reason: StopReason::Silent
        }]
    );
}

#[test]
fn an_output_already_stopped_for_another_reason_does_not_stop_again() {
    let mut g = enabled();
    let _ = submit(
        &mut g,
        1.0,
        OutputKind::Apb,
        Origin::Engine,
        9.0,
        &Cell::new(0),
    );
    let notices = g.tick(secs(5.0));
    assert!(!notices.iter().any(|n| matches!(
        n,
        Notice::Stopped {
            kind: OutputKind::Apb,
            ..
        }
    )));
}

#[test]
fn a_waypoint_has_no_watchdog() {
    let mut g = guard();
    g.set_enabled(Duration::ZERO, OutputKind::Wpl, true);
    assert!(g.tick(secs(1000.0)).is_empty());
}

// --- criterion 19: disabling ------------------------------------------------------------------------------------------------------------------

#[test]
fn a_disabled_output_holds_at_once_and_raises_nothing() {
    let mut g = enabled();
    assert!(matches!(
        fresh(&mut g, 1.0, OutputKind::Apb).decision,
        Decision::Send(_)
    ));
    g.set_enabled(secs(2.0), OutputKind::Apb, false);
    assert!(!g.is_enabled(OutputKind::Apb));
    let outcome = fresh(&mut g, 3.0, OutputKind::Apb);
    assert_eq!(outcome.decision, Decision::Hold(Held::Disabled));
    assert_eq!(outcome.notice, None);
    let notices = g.tick(secs(100.0));
    assert!(!notices.iter().any(|n| matches!(
        n,
        Notice::Stopped {
            kind: OutputKind::Apb,
            ..
        }
    )));
}

#[test]
fn enabling_again_starts_the_watchdog_and_the_stop_afresh() {
    let mut g = enabled();
    let _ = g.tick(secs(5.0)); // everything is silent and stopped
    g.set_enabled(secs(50.0), OutputKind::Apb, false);
    g.set_enabled(secs(100.0), OutputKind::Apb, true);
    assert!(g.tick(secs(104.999)).iter().all(|n| !matches!(
        n,
        Notice::Stopped {
            kind: OutputKind::Apb,
            ..
        }
    )));
    assert_eq!(
        g.tick(secs(105.0))
            .into_iter()
            .filter(|n| matches!(
                n,
                Notice::Stopped {
                    kind: OutputKind::Apb,
                    ..
                }
            ))
            .count(),
        1
    );
    // A value after the re-enable is a send, and the interval of before is forgotten.
    let mut g = enabled();
    assert!(matches!(
        fresh(&mut g, 10.0, OutputKind::Apb).decision,
        Decision::Send(_)
    ));
    g.set_enabled(secs(10.1), OutputKind::Apb, false);
    g.set_enabled(secs(10.2), OutputKind::Apb, true);
    let outcome = fresh(&mut g, 10.3, OutputKind::Apb);
    assert_eq!(
        outcome.decision,
        Decision::Send(Sentence(text(OutputKind::Apb)))
    );
    assert_eq!(outcome.notice, None);
}

// --- criteria 20 and 21: the policy -------------------------------------------------------------------------------------------------------------

#[test]
fn the_engine_speaks_only_as_a_plotter() {
    for talker in [
        "GP", "GL", "GA", "GB", "GI", "GN", "GQ", "BD", "QZ", "HC", "HE", "GY", "SD", "SN", "WI",
        "AP", "SI", "YX", "VW", "RA", "AI", "XX",
    ] {
        let policy = OutputPolicy {
            talker: Talker::new(talker).unwrap(),
            ..OutputPolicy::default()
        };
        assert_eq!(
            OutputGuard::new(policy).err(),
            Some(PolicyError::NotOwnTalker(Talker::new(talker).unwrap())),
            "{talker}"
        );
    }
    for talker in ["EC", "II", "IN"] {
        let policy = OutputPolicy {
            talker: Talker::new(talker).unwrap(),
            ..OutputPolicy::default()
        };
        assert!(OutputGuard::new(policy).is_ok(), "{talker}");
    }
}

#[test]
fn the_default_policy_has_the_numbers_of_the_spec() {
    let p = OutputPolicy::default();
    assert_eq!(p.talker.as_str(), "EC");
    assert_eq!(p.max_age, Duration::from_secs(2));
    assert_eq!(p.watchdog, Duration::from_secs(5));
    assert_eq!(p.autopilot_interval, Duration::from_secs(1));
    assert_eq!(p.waypoint_interval, Duration::from_secs(10));
}

#[test]
fn only_waypoint_names_are_not_autopilot_outputs() {
    for kind in OutputKind::ALL {
        let names = matches!(kind, OutputKind::Wpl | OutputKind::RoutePgn);
        assert_eq!(kind.autopilot(), !names, "{kind:?}");
    }
}

// --- criterion 23: the guard checks the sentence it is given ------------------------------------------------

/// Submits an APB made by `encode` to a guard with every output on, at time 10 s.
fn submit_text(encode: impl FnOnce(Talker) -> Result<String, EncodeError>) -> Outcome {
    enabled().submit(
        secs(10.0),
        OutputKind::Apb,
        Origin::Engine,
        Duration::ZERO,
        encode,
    )
}

#[test]
fn a_sentence_of_another_talker_is_not_sent() {
    for wrong in ["GP", "II", "AP", "EX"] {
        let outcome = submit_text(|_| Ok(made(wrong, "APB")));
        assert_eq!(outcome.decision, Decision::Hold(Held::Rejected), "{wrong}");
        assert_eq!(
            outcome.notice,
            stopped(OutputKind::Apb, StopReason::Invalid),
            "{wrong}"
        );
    }
}

#[test]
fn a_sentence_of_another_kind_is_not_sent() {
    for wrong in ["RMB", "XTE", "APX", "AP"] {
        let outcome = submit_text(|_| Ok(made("EC", wrong)));
        assert_eq!(outcome.decision, Decision::Hold(Held::Rejected), "{wrong}");
    }
}

#[test]
fn a_sentence_with_a_wrong_checksum_or_framing_is_not_sent() {
    let good = made("EC", "APB");
    let wrong_sum = format!("{}00", &good[..good.len() - 2]);
    let cases = [
        wrong_sum,
        good.replacen('$', "!", 1),
        good[1..].to_string(),
        format!("{good}\r\n"),
        format!("{good} "),
        String::new(),
    ];
    for case in cases {
        let outcome = submit_text(|_| Ok(case.clone()));
        assert_eq!(outcome.decision, Decision::Hold(Held::Rejected), "{case:?}");
    }
}

#[test]
fn a_sentence_over_80_characters_is_not_sent() {
    let body_of = |n: usize| format!("ECAPB,{}", "1".repeat(n));
    let sentence_of = |n: usize| {
        let body = body_of(n);
        format!("${body}*{:02X}", crate::nmea0183::checksum(&body))
    };
    let at_limit = sentence_of(80 - "$ECAPB,*00".len());
    assert_eq!(at_limit.len(), 80);
    assert_eq!(
        submit_text(|_| Ok(at_limit.clone())).decision,
        Decision::Send(Sentence(at_limit))
    );
    let over = sentence_of(80 - "$ECAPB,*00".len() + 1);
    assert_eq!(over.len(), 81);
    assert_eq!(
        submit_text(|_| Ok(over)).decision,
        Decision::Hold(Held::Rejected)
    );
}

#[test]
fn a_rejected_sentence_does_not_take_the_place_of_the_last_send() {
    let mut g = enabled();
    let sent = g.submit(
        secs(10.0),
        OutputKind::Apb,
        Origin::Engine,
        Duration::ZERO,
        |_| Ok(made("EC", "APB")),
    );
    assert!(matches!(sent.decision, Decision::Send(_)));
    let rejected = g.submit(
        secs(11.5),
        OutputKind::Apb,
        Origin::Engine,
        Duration::ZERO,
        |_| Ok(made("GP", "APB")),
    );
    assert_eq!(rejected.decision, Decision::Hold(Held::Rejected));
    // The next good sentence is sent at once (the rejected one did not start the interval) and says
    // that the output is back.
    let again = g.submit(
        secs(11.6),
        OutputKind::Apb,
        Origin::Engine,
        Duration::ZERO,
        |_| Ok(made("EC", "APB")),
    );
    assert!(matches!(again.decision, Decision::Send(_)));
    assert_eq!(
        again.notice,
        Some(Notice::Resumed {
            kind: OutputKind::Apb
        })
    );
}

#[test]
fn a_sentence_gives_its_text() {
    let mut g = enabled();
    let outcome = fresh(&mut g, 10.0, OutputKind::Apb);
    assert!(
        matches!(&outcome.decision, Decision::Send(sentence) if sentence.as_str() == text(OutputKind::Apb)),
        "{:?}",
        outcome.decision
    );
}
