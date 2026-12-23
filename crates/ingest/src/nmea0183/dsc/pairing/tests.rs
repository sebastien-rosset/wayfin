//! SPEC-0078 criteria 1 to 8: a call and its expansion.

use std::time::Duration;

use super::*;
use crate::nmea0183::checksum;
use crate::nmea0183::parse::{Sentence, parse};

fn framed(body: &str) -> String {
    format!("${body}*{:02X}", checksum(body))
}

fn dsc(body: &str) -> Dsc {
    match parse(&framed(body)) {
        Ok(Sentence::Dsc(d)) => d,
        other => panic!("expected a DSC from {body}, got {other:?}"),
    }
}

fn dse(body: &str) -> Dse {
    match parse(&framed(body)) {
        Ok(Sentence::Dse(d)) => d,
        other => panic!("expected a DSE from {body}, got {other:?}"),
    }
}

const ALERT: &str = "CDDSC,12,3380400790,12,06,00,1423108312,2019,,,S,E";
const EXPANSION: &str = "CDDSE,1,1,A,3380400790,00,45894494";

fn s(seconds: u64) -> Duration {
    Duration::from_secs(seconds)
}

fn ms(millis: u64) -> Duration {
    Duration::from_millis(millis)
}

fn received(call: &Dsc, expansion_expected: bool) -> CallEvent {
    CallEvent::Received {
        call: call.clone(),
        expansion_expected,
    }
}

fn missing(call: &Dsc) -> CallEvent {
    CallEvent::ExpansionMissing { call: call.clone() }
}

#[test]
fn a_call_with_no_expansion_is_only_received() {
    let call = dsc("CDDSC,20,3381581370,00,21,26,1423108312,1902,,,B,");
    let mut pairs = DscAssembler::default();
    assert_eq!(
        pairs.push_call(s(0), call.clone()),
        [received(&call, false)]
    );
    assert_eq!(pairs.expire(s(60)), []);
}

#[test]
fn a_call_is_reported_at_once_and_expanded_by_its_dse() {
    let (call, more) = (dsc(ALERT), dse(EXPANSION));
    let mut pairs = DscAssembler::default();
    assert_eq!(pairs.push_call(s(0), call.clone()), [received(&call, true)]);
    let expanded = CallEvent::Expanded {
        call: call.clone(),
        expansions: vec![more.clone()],
    };
    assert_eq!(pairs.push_expansion(s(1), more.clone()), [expanded]);
    assert_eq!(
        pairs.push_expansion(s(1), more.clone()),
        [CallEvent::Unmatched(more)]
    );
    assert_eq!(pairs.expire(s(60)), []);
}

#[test]
fn a_set_expands_the_call_when_its_last_sentence_arrives() {
    let call = dsc(ALERT);
    let first = dse("CDDSE,2,1,A,3380400790,00,45894494");
    let second = dse("CDDSE,2,2,A,3380400790,02,0050");
    let mut pairs = DscAssembler::default();
    pairs.push_call(s(0), call.clone());
    // Out of order, and a different total: refused, the call keeps waiting.
    assert_eq!(
        pairs.push_expansion(s(1), second.clone()),
        [CallEvent::Unmatched(second.clone())]
    );
    assert_eq!(pairs.push_expansion(s(2), first.clone()), []);
    let other_total = dse("CDDSE,3,2,A,3380400790,02,0050");
    assert_eq!(
        pairs.push_expansion(s(3), other_total.clone()),
        [CallEvent::Unmatched(other_total)]
    );
    // The wait is from the set's last accepted sentence (2 s), not from the call.
    let expanded = CallEvent::Expanded {
        call,
        expansions: vec![first, second.clone()],
    };
    assert_eq!(pairs.push_expansion(s(5), second), [expanded]);
}

#[test]
fn a_dse_of_another_address_or_talker_does_not_match() {
    let call = dsc(ALERT);
    let mut pairs = DscAssembler::default();
    pairs.push_call(s(0), call.clone());
    for body in [
        "CDDSE,1,1,A,3381581370,00,45894494",
        "VRDSE,1,1,A,3380400790,00,45894494",
        "CDDSE,1,1,A,,00,45894494",
    ] {
        let stray = dse(body);
        assert_eq!(
            pairs.push_expansion(s(1), stray.clone()),
            [CallEvent::Unmatched(stray)],
            "{body}"
        );
    }
    assert_eq!(pairs.expire(s(4)), [missing(&call)]);
}

#[test]
fn a_dse_that_does_not_come_is_reported_once_after_three_seconds() {
    let call = dsc(ALERT);
    let mut pairs = DscAssembler::default();
    pairs.push_call(s(10), call.clone());
    assert_eq!(pairs.expire(s(13)), [], "exactly 3 s is still in time");
    assert_eq!(pairs.expire(ms(13_001)), [missing(&call)]);
    assert_eq!(pairs.expire(s(60)), []);
}

#[test]
fn a_late_dse_reports_the_call_missing_and_is_unmatched() {
    let (call, more) = (dsc(ALERT), dse(EXPANSION));
    let mut pairs = DscAssembler::default();
    pairs.push_call(s(0), call.clone());
    assert_eq!(
        pairs.push_expansion(s(4), more.clone()),
        [missing(&call), CallEvent::Unmatched(more)]
    );
}

#[test]
fn a_late_call_reports_the_one_waiting_before_it() {
    let call = dsc(ALERT);
    let next = dsc("CDDSC,12,3381581370,12,06,00,1423108312,0236,,,S,E");
    let mut pairs = DscAssembler::default();
    pairs.push_call(s(0), call.clone());
    assert_eq!(
        pairs.push_call(s(4), next.clone()),
        [missing(&call), received(&next, true)]
    );
}

#[test]
fn a_call_with_no_address_cannot_be_expanded() {
    let call = dsc("CDDSC,12,,12,06,00,1423108312,2019,,,S,E");
    let mut pairs = DscAssembler::default();
    assert_eq!(
        pairs.push_call(s(0), call.clone()),
        [received(&call, true), missing(&call)]
    );
    assert_eq!(pairs.expire(s(60)), []);
}

#[test]
fn a_repeated_call_restarts_the_wait() {
    let (call, more) = (dsc(ALERT), dse(EXPANSION));
    let mut pairs = DscAssembler::default();
    pairs.push_call(s(0), call.clone());
    assert_eq!(pairs.push_call(s(2), call.clone()), [received(&call, true)]);
    assert_eq!(pairs.push_call(s(4), call.clone()), [received(&call, true)]);
    let expanded = CallEvent::Expanded {
        call,
        expansions: vec![more.clone()],
    };
    assert_eq!(pairs.push_expansion(s(7), more), [expanded]);
}

#[test]
fn a_different_call_of_the_same_station_replaces_the_waiting_one() {
    let call = dsc(ALERT);
    let later = dsc("CDDSC,12,3380400790,12,05,00,1423108312,2020,,,S,E");
    let mut pairs = DscAssembler::default();
    pairs.push_call(s(0), call.clone());
    assert_eq!(
        pairs.push_call(s(1), later.clone()),
        [missing(&call), received(&later, true)]
    );
    assert_eq!(pairs.expire(s(60)), [missing(&later)]);
}

#[test]
fn at_most_sixteen_calls_wait() {
    let calls: Vec<Dsc> = (0..17)
        .map(|i| {
            dsc(&format!(
                "CDDSC,12,3380400{i:02}0,12,06,00,1423108312,2019,,,S,E"
            ))
        })
        .collect();
    let mut pairs = DscAssembler::default();
    for call in &calls[..16] {
        assert_eq!(pairs.push_call(s(0), call.clone()), [received(call, true)]);
    }
    assert_eq!(
        pairs.push_call(s(1), calls[16].clone()),
        [missing(&calls[0]), received(&calls[16], true)]
    );
    assert_eq!(pairs.pending(), 16);
    assert_eq!(pairs.expire(s(60)).len(), 16);
    assert_eq!(pairs.pending(), 0);
}

#[test]
fn a_repeat_keeps_the_sentences_of_the_set_already_received() {
    let call = dsc(ALERT);
    let first = dse("CDDSE,2,1,A,3380400790,00,45894494");
    let second = dse("CDDSE,2,2,A,3380400790,02,0050");
    let mut pairs = DscAssembler::default();
    pairs.push_call(s(0), call.clone());
    pairs.push_expansion(s(1), first.clone());
    pairs.push_call(s(2), call.clone());
    let expanded = CallEvent::Expanded {
        call,
        expansions: vec![first, second.clone()],
    };
    assert_eq!(pairs.push_expansion(s(3), second), [expanded]);
}

#[test]
fn a_clock_that_steps_back_does_not_shorten_the_wait() {
    let call = dsc(ALERT);
    let first = dse("CDDSE,2,1,A,3380400790,00,45894494");
    let mut pairs = DscAssembler::default();
    pairs.push_call(s(10), call.clone());
    pairs.push_call(s(2), call.clone());
    assert_eq!(pairs.expire(s(13)), []);
    pairs.push_expansion(s(2), first);
    assert_eq!(pairs.expire(s(13)), []);
    assert_eq!(pairs.expire(s(14)), [missing(&call)]);
}
