//! Tests for SPEC-0050. Payloads are built from the vendored layouts (`pgn::definitions`), never from a
//! second copy of them.

use super::*;
use crate::n2k::pgn::definitions;
use crate::n2k::typed::tests::{blank, code, info, write};
use crate::n2k::typed::{Typed, typed};

const ALERT: u32 = 126983;
const RESPONSE: u32 = 126984;
const CONFIG: u32 = 126986;
const THRESHOLD: u32 = 126987;
const VALUE: u32 = 126988;
const ALL: [u32; 5] = [ALERT, RESPONSE, CONFIG, THRESHOLD, VALUE];

fn alert(p: &[u8]) -> Alert {
    match typed(ALERT, p) {
        Some(Typed::Alert(v)) => v,
        other => panic!("expected 126983, got {other:?}"),
    }
}

fn response(p: &[u8]) -> AlertResponse {
    match typed(RESPONSE, p) {
        Some(Typed::AlertResponse(v)) => v,
        other => panic!("expected 126984, got {other:?}"),
    }
}

fn config(p: &[u8]) -> AlertConfiguration {
    match typed(CONFIG, p) {
        Some(Typed::AlertConfiguration(v)) => v,
        other => panic!("expected 126986, got {other:?}"),
    }
}

fn threshold(p: &[u8]) -> AlertThreshold {
    match typed(THRESHOLD, p) {
        Some(Typed::AlertThreshold(v)) => v,
        other => panic!("expected 126987, got {other:?}"),
    }
}

fn value(p: &[u8]) -> AlertValue {
    match typed(VALUE, p) {
        Some(Typed::AlertValue(v)) => v,
        other => panic!("expected 126988, got {other:?}"),
    }
}

/// The identity of any of the five.
fn id_of(pgn: u32, p: &[u8]) -> AlertId {
    match pgn {
        ALERT => alert(p).id,
        RESPONSE => response(p).id,
        CONFIG => config(p).id,
        THRESHOLD => threshold(p).id,
        _ => value(p).id,
    }
}

#[derive(Clone, Copy, Debug)]
enum Special {
    Unknown,
    OutOfRange,
    Reserved,
}

const SPECIALS: [Special; 3] = [Special::Unknown, Special::OutOfRange, Special::Reserved];

fn special(p: &mut [u8], pgn: u32, id: &str, which: Special) -> bool {
    let f = info(pgn, id);
    let raw = match which {
        Special::Unknown => f.unknown,
        Special::OutOfRange => f.out_of_range,
        Special::Reserved => f.reserved,
    };
    match raw {
        Some(raw) => {
            write(
                p,
                usize::from(f.bit_offset),
                usize::from(f.bit_length),
                raw as u64,
            );
            true
        }
        None => false,
    }
}

/// The width in bits of one repetition of a repeating set.
fn width(pgn: u32) -> usize {
    let d = definitions(pgn)[0];
    let repeat = d.repeat.expect("a repeating set");
    d.fields[usize::from(repeat.start_field) - 1..]
        .iter()
        .map(|f| usize::from(f.bit_length))
        .sum()
}

/// Sets a field of one repetition of a repeating set to a raw value.
fn code_in(p: &mut [u8], pgn: u32, id: &str, repetition: usize, raw: u64) {
    let f = info(pgn, id);
    write(
        p,
        usize::from(f.bit_offset) + repetition * width(pgn),
        usize::from(f.bit_length),
        raw,
    );
}

fn header(p: &mut [u8], pgn: u32) {
    code(p, pgn, "alertType", 5);
    code(p, pgn, "alertCategory", 1);
    code(p, pgn, "alertSystem", 7);
    code(p, pgn, "alertSubSystem", 8);
    code(p, pgn, "alertId", 0x1234);
    code(p, pgn, "dataSourceNetworkIdName", 0x0102_0304_0506_0708);
    code(p, pgn, "dataSourceInstance", 3);
    code(p, pgn, "dataSourceIndexSource", 4);
    code(p, pgn, "alertOccurrenceNumber", 9);
}

const HEADER_IDS: [&str; 9] = [
    "alertType",
    "alertCategory",
    "alertSystem",
    "alertSubSystem",
    "alertId",
    "dataSourceNetworkIdName",
    "dataSourceInstance",
    "dataSourceIndexSource",
    "alertOccurrenceNumber",
];

fn full(pgn: u32) -> Vec<u8> {
    match pgn {
        ALERT => full_alert(),
        RESPONSE => full_response(),
        CONFIG => full_config(),
        THRESHOLD => full_threshold(2),
        _ => full_value(2),
    }
}

fn full_alert() -> Vec<u8> {
    let mut p = blank(28);
    header(&mut p, ALERT);
    code(&mut p, ALERT, "temporarySilenceStatus", 1);
    code(&mut p, ALERT, "acknowledgeStatus", 0);
    code(&mut p, ALERT, "escalationStatus", 1);
    code(&mut p, ALERT, "temporarySilenceSupport", 0);
    code(&mut p, ALERT, "acknowledgeSupport", 1);
    code(&mut p, ALERT, "escalationSupport", 0);
    code(
        &mut p,
        ALERT,
        "acknowledgeSourceNetworkIdName",
        0x1112_1314_1516_1718,
    );
    code(&mut p, ALERT, "triggerCondition", 1);
    code(&mut p, ALERT, "thresholdStatus", 2);
    code(&mut p, ALERT, "alertPriority", 40);
    code(&mut p, ALERT, "alertState", 2);
    p
}

fn full_response() -> Vec<u8> {
    let mut p = blank(25);
    header(&mut p, RESPONSE);
    code(
        &mut p,
        RESPONSE,
        "acknowledgeSourceNetworkIdName",
        0x2122_2324_2526_2728,
    );
    code(&mut p, RESPONSE, "responseCommand", 1);
    p
}

fn full_config() -> Vec<u8> {
    let mut p = blank(20);
    header(&mut p, CONFIG);
    code(&mut p, CONFIG, "alertControl", 2);
    code(&mut p, CONFIG, "userDefinedAlertAssignment", 1);
    code(&mut p, CONFIG, "reactivationPeriod", 30);
    code(&mut p, CONFIG, "temporarySilencePeriod", 60);
    code(&mut p, CONFIG, "escalationPeriod", 90);
    p
}

/// A threshold with `n` repetitions; the payload has exactly that many.
fn full_threshold(n: usize) -> Vec<u8> {
    let mut p = blank(17 + n * 11);
    header(&mut p, THRESHOLD);
    code(&mut p, THRESHOLD, "numberOfParameters", n as u64);
    for r in 0..n {
        let r64 = r as u64;
        code_in(&mut p, THRESHOLD, "parameterNumber", r, 10 + r64);
        code_in(&mut p, THRESHOLD, "triggerMethod", r, 20 + r64);
        code_in(&mut p, THRESHOLD, "thresholdDataFormat", r, 30 + r64);
        code_in(
            &mut p,
            THRESHOLD,
            "thresholdLevel",
            r,
            0x0100_0000_0000_0000 + r64,
        );
    }
    p
}

fn full_value(n: usize) -> Vec<u8> {
    let mut p = blank(17 + n * 10);
    header(&mut p, VALUE);
    code(&mut p, VALUE, "numberOfParameters", n as u64);
    for r in 0..n {
        let r64 = r as u64;
        code_in(&mut p, VALUE, "valueParameterNumber", r, 10 + r64);
        code_in(&mut p, VALUE, "valueDataFormat", r, 30 + r64);
        code_in(&mut p, VALUE, "valueData", r, 0x0200_0000_0000_0000 + r64);
    }
    p
}

// ---- the dispatch and the lookups

#[test]
fn the_five_numbers_give_their_own_variants() {
    assert!(matches!(typed(ALERT, &full(ALERT)), Some(Typed::Alert(_))));
    assert!(matches!(
        typed(RESPONSE, &full(RESPONSE)),
        Some(Typed::AlertResponse(_))
    ));
    assert!(matches!(
        typed(CONFIG, &full(CONFIG)),
        Some(Typed::AlertConfiguration(_))
    ));
    assert!(matches!(
        typed(THRESHOLD, &full(THRESHOLD)),
        Some(Typed::AlertThreshold(_))
    ));
    assert!(matches!(
        typed(VALUE, &full(VALUE)),
        Some(Typed::AlertValue(_))
    ));
    for pgn in ALL {
        assert!(typed(pgn, &[]).is_some(), "{pgn}");
    }
}

#[test]
fn the_lookups_have_exactly_the_codes_of_the_database() {
    use AlertState::*;
    for (raw, expected) in [
        (0, Disabled),
        (1, Normal),
        (2, Active),
        (3, Silenced),
        (4, Acknowledged),
        (5, AwaitingAcknowledge),
    ] {
        assert_eq!(AlertState::from_code(raw), Some(expected));
    }
    for (raw, expected) in [
        (0, AlertTrigger::Manual),
        (1, AlertTrigger::Auto),
        (2, AlertTrigger::Test),
        (3, AlertTrigger::Disabled),
    ] {
        assert_eq!(AlertTrigger::from_code(raw), Some(expected));
    }
    for (raw, expected) in [
        (0, AlertThresholdStatus::Normal),
        (1, AlertThresholdStatus::ThresholdExceeded),
        (2, AlertThresholdStatus::ExtremeThresholdExceeded),
        (3, AlertThresholdStatus::LowThresholdExceeded),
        (4, AlertThresholdStatus::Acknowledged),
        (5, AlertThresholdStatus::AwaitingAcknowledge),
    ] {
        assert_eq!(AlertThresholdStatus::from_code(raw), Some(expected));
    }
    for (raw, expected) in [
        (0, AlertResponseCommand::Acknowledge),
        (1, AlertResponseCommand::TemporarySilence),
        (2, AlertResponseCommand::TestOff),
        (3, AlertResponseCommand::TestOn),
    ] {
        assert_eq!(AlertResponseCommand::from_code(raw), Some(expected));
    }
    for raw in 6..=300 {
        assert_eq!(AlertState::from_code(raw), None, "{raw}");
        assert_eq!(AlertThresholdStatus::from_code(raw), None, "{raw}");
    }
    for raw in 4..=300 {
        assert_eq!(AlertTrigger::from_code(raw), None, "{raw}");
        assert_eq!(AlertResponseCommand::from_code(raw), None, "{raw}");
    }
}

// ---- the identity, in every one of the five

#[test]
fn every_alert_pgn_starts_with_the_same_identity() {
    for pgn in ALL {
        let id = id_of(pgn, &full(pgn));
        assert_eq!(id.alert_type, Some(AlertType::Warning), "{pgn}");
        assert_eq!(id.category, Some(AlertCategory::Technical), "{pgn}");
        assert_eq!(id.system, Some(7), "{pgn}");
        assert_eq!(id.sub_system, Some(8), "{pgn}");
        assert_eq!(id.alert_id, Some(0x1234), "{pgn}");
        assert_eq!(id.data_source, Some(0x0102_0304_0506_0708), "{pgn}");
        assert_eq!(id.data_source_instance, Some(3), "{pgn}");
        assert_eq!(id.data_source_index, Some(4), "{pgn}");
        assert_eq!(id.occurrence, Some(9), "{pgn}");
    }
}

#[test]
fn a_type_or_category_outside_the_table_is_absent_and_the_rest_stays() {
    for pgn in ALL {
        for (id, raw) in [("alertType", 3), ("alertType", 9), ("alertCategory", 2)] {
            let mut p = full(pgn);
            code(&mut p, pgn, id, raw);
            let got = id_of(pgn, &p);
            let mut expected = id_of(pgn, &full(pgn));
            if id == "alertType" {
                expected.alert_type = None;
            } else {
                expected.category = None;
            }
            assert_eq!(got, expected, "{pgn} {id} {raw}");
        }
    }
}

#[test]
fn what_the_identity_does_not_know_is_absent_in_every_one_of_the_five() {
    let mut written = 0;
    for pgn in ALL {
        for id in HEADER_IDS {
            for which in SPECIALS {
                let mut p = full(pgn);
                if !special(&mut p, pgn, id, which) {
                    continue;
                }
                written += 1;
                let mut expected = id_of(pgn, &full(pgn));
                match id {
                    "alertType" => expected.alert_type = None,
                    "alertCategory" => expected.category = None,
                    "alertSystem" => expected.system = None,
                    "alertSubSystem" => expected.sub_system = None,
                    "alertId" => expected.alert_id = None,
                    "dataSourceNetworkIdName" => expected.data_source = None,
                    "dataSourceInstance" => expected.data_source_instance = None,
                    "dataSourceIndexSource" => expected.data_source_index = None,
                    _ => expected.occurrence = None,
                }
                assert_eq!(id_of(pgn, &p), expected, "{pgn} {id} {which:?}");
            }
        }
    }
    assert!(written >= 5 * 12, "{written}");
}

#[test]
fn an_iso_name_of_all_ones_is_absent() {
    for pgn in ALL {
        let mut p = full(pgn);
        code(&mut p, pgn, "dataSourceNetworkIdName", u64::MAX);
        assert_eq!(id_of(pgn, &p).data_source, None, "{pgn}");
        code(&mut p, pgn, "dataSourceNetworkIdName", 0);
        assert_eq!(id_of(pgn, &p).data_source, Some(0), "{pgn}");
    }
    let mut p = full(ALERT);
    code(&mut p, ALERT, "acknowledgeSourceNetworkIdName", u64::MAX);
    assert_eq!(alert(&p).acknowledge_source, None);
    let mut p = full(RESPONSE);
    code(&mut p, RESPONSE, "acknowledgeSourceNetworkIdName", u64::MAX);
    assert_eq!(response(&p).acknowledge_source, None);
}

// ---- 126983

#[test]
fn an_alert_has_every_field() {
    let v = alert(&full(ALERT));
    assert_eq!(v.temporary_silenced, Some(true));
    assert_eq!(v.acknowledged, Some(false));
    assert_eq!(v.escalated, Some(true));
    assert_eq!(v.silence_supported, Some(false));
    assert_eq!(v.acknowledge_supported, Some(true));
    assert_eq!(v.escalation_supported, Some(false));
    assert_eq!(v.acknowledge_source, Some(0x1112_1314_1516_1718));
    assert_eq!(v.trigger, Some(AlertTrigger::Auto));
    assert_eq!(
        v.threshold_status,
        Some(AlertThresholdStatus::ExtremeThresholdExceeded)
    );
    assert_eq!(v.priority, Some(40));
    assert_eq!(v.state, Some(AlertState::Active));
}

#[test]
fn every_flag_of_an_alert_reads_on_its_own_bit() {
    for (n, id) in [
        "temporarySilenceStatus",
        "acknowledgeStatus",
        "escalationStatus",
        "temporarySilenceSupport",
        "acknowledgeSupport",
        "escalationSupport",
    ]
    .into_iter()
    .enumerate()
    {
        let mut p = blank(28);
        code(&mut p, ALERT, id, 1);
        let v = alert(&p);
        let flags = [
            v.temporary_silenced,
            v.acknowledged,
            v.escalated,
            v.silence_supported,
            v.acknowledge_supported,
            v.escalation_supported,
        ];
        for (m, flag) in flags.into_iter().enumerate() {
            assert_eq!(flag, Some(m == n), "{id} {m}");
        }
    }
}

#[test]
fn a_code_outside_a_table_of_an_alert_is_absent() {
    for (id, raw) in [
        ("triggerCondition", 4),
        ("thresholdStatus", 6),
        ("alertState", 6),
        ("alertState", 200),
    ] {
        let mut p = full_alert();
        code(&mut p, ALERT, id, raw);
        let v = alert(&p);
        let full = alert(&full_alert());
        match id {
            "triggerCondition" => assert_eq!((v.trigger, v.state), (None, full.state)),
            "thresholdStatus" => assert_eq!((v.threshold_status, v.state), (None, full.state)),
            _ => assert_eq!((v.state, v.trigger), (None, full.trigger)),
        }
    }
}

#[test]
fn what_an_alert_does_not_know_is_absent() {
    let mut written = 0;
    for id in [
        "acknowledgeSourceNetworkIdName",
        "triggerCondition",
        "thresholdStatus",
        "alertPriority",
        "alertState",
    ] {
        for which in SPECIALS {
            let mut p = full_alert();
            if !special(&mut p, ALERT, id, which) {
                continue;
            }
            written += 1;
            let mut expected = alert(&full_alert());
            match id {
                "acknowledgeSourceNetworkIdName" => expected.acknowledge_source = None,
                "triggerCondition" => expected.trigger = None,
                "thresholdStatus" => expected.threshold_status = None,
                "alertPriority" => expected.priority = None,
                _ => expected.state = None,
            }
            assert_eq!(alert(&p), expected, "{id} {which:?}");
        }
    }
    assert!(written >= 6, "{written}");
    assert_eq!(alert(&[]).state, None);
    // The state is the last byte.
    assert_eq!(alert(&full_alert()[..27]).state, None);
    assert_eq!(alert(&full_alert()[..28]).state, Some(AlertState::Active));
    assert_eq!(alert(&full_alert()[..26]).priority, None);
}

// ---- 126984

#[test]
fn an_alert_response_has_every_field() {
    let v = response(&full(RESPONSE));
    assert_eq!(v.acknowledge_source, Some(0x2122_2324_2526_2728));
    assert_eq!(v.command, Some(AlertResponseCommand::TemporarySilence));
}

#[test]
fn what_an_alert_response_does_not_know_is_absent() {
    let mut written = 0;
    for id in ["acknowledgeSourceNetworkIdName", "responseCommand"] {
        for which in SPECIALS {
            let mut p = full_response();
            if !special(&mut p, RESPONSE, id, which) {
                continue;
            }
            written += 1;
            let mut expected = response(&full_response());
            if id == "responseCommand" {
                expected.command = None;
            } else {
                expected.acknowledge_source = None;
            }
            assert_eq!(response(&p), expected, "{id} {which:?}");
        }
    }
    assert!(written >= 2, "{written}");
    let mut p = full_response();
    code(&mut p, RESPONSE, "responseCommand", 2);
    assert_eq!(response(&p).command, Some(AlertResponseCommand::TestOff));
    code(&mut p, RESPONSE, "responseCommand", 3);
    assert_eq!(response(&p).command, Some(AlertResponseCommand::TestOn));
    code(&mut p, RESPONSE, "responseCommand", 0);
    assert_eq!(
        response(&p).command,
        Some(AlertResponseCommand::Acknowledge)
    );
    assert_eq!(response(&[]).command, None);
    assert_eq!(response(&full_response()[..24]).command, None);
    assert!(response(&full_response()[..25]).command.is_some());
}

// ---- 126986

#[test]
fn an_alert_configuration_has_every_field_as_sent() {
    let v = config(&full(CONFIG));
    assert_eq!(v.control, Some(2));
    assert_eq!(v.user_defined_assignment, Some(1));
    assert_eq!(v.reactivation_period, Some(30));
    assert_eq!(v.temporary_silence_period, Some(60));
    assert_eq!(v.escalation_period, Some(90));
    let mut p = full_config();
    code(&mut p, CONFIG, "alertControl", 0);
    code(&mut p, CONFIG, "reactivationPeriod", 0);
    let v = config(&p);
    assert_eq!(v.control, Some(0));
    assert_eq!(v.reactivation_period, Some(0));
}

#[test]
fn what_an_alert_configuration_does_not_know_is_absent() {
    let mut written = 0;
    for id in [
        "alertControl",
        "userDefinedAlertAssignment",
        "reactivationPeriod",
        "temporarySilencePeriod",
        "escalationPeriod",
    ] {
        for which in SPECIALS {
            let mut p = full_config();
            if !special(&mut p, CONFIG, id, which) {
                continue;
            }
            written += 1;
            let mut expected = config(&full_config());
            match id {
                "alertControl" => expected.control = None,
                "userDefinedAlertAssignment" => expected.user_defined_assignment = None,
                "reactivationPeriod" => expected.reactivation_period = None,
                "temporarySilencePeriod" => expected.temporary_silence_period = None,
                _ => expected.escalation_period = None,
            }
            assert_eq!(config(&p), expected, "{id} {which:?}");
        }
    }
    assert!(written >= 8, "{written}");
    assert_eq!(config(&[]).control, None);
    assert_eq!(config(&full_config()[..19]).escalation_period, None);
    assert_eq!(config(&full_config()[..20]).escalation_period, Some(90));
}

// ---- 126987

#[test]
fn a_threshold_has_one_parameter_for_each_repetition() {
    let v = threshold(&full_threshold(2));
    assert_eq!(v.parameter_count, Some(2));
    assert_eq!(v.parameters.len(), 2);
    for (r, parameter) in v.parameters.iter().enumerate() {
        let r = r as u64;
        assert_eq!(parameter.number, Some(10 + r as u8));
        assert_eq!(parameter.trigger_method, Some(20 + r as u8));
        assert_eq!(parameter.data_format, Some(30 + r as u8));
        assert_eq!(parameter.level, Some(0x0100_0000_0000_0000 + r));
    }
    let none = threshold(&full_threshold(0));
    assert_eq!(none.parameter_count, Some(0));
    assert!(none.parameters.is_empty());
    assert_eq!(threshold(&full_threshold(1)).parameters.len(), 1);
    assert_eq!(threshold(&full_threshold(5)).parameters.len(), 5);
}

#[test]
fn a_level_is_the_whole_64_bits_and_all_ones_is_a_level() {
    let mut p = full_threshold(1);
    code_in(&mut p, THRESHOLD, "thresholdLevel", 0, u64::MAX);
    assert_eq!(threshold(&p).parameters[0].level, Some(u64::MAX));
    code_in(&mut p, THRESHOLD, "thresholdLevel", 0, 0);
    assert_eq!(threshold(&p).parameters[0].level, Some(0));
    code_in(&mut p, THRESHOLD, "thresholdLevel", 0, 1 << 63);
    assert_eq!(threshold(&p).parameters[0].level, Some(1 << 63));
}

#[test]
fn the_declared_count_and_the_payload_bound_the_repetitions() {
    // The sender says fewer than the payload holds: the count wins.
    let mut p = full_threshold(3);
    code(&mut p, THRESHOLD, "numberOfParameters", 1);
    assert_eq!(threshold(&p).parameters.len(), 1);
    assert_eq!(threshold(&p).parameter_count, Some(1));
    // The sender says more than the payload holds: the payload wins, and the count stays as sent.
    let mut p = full_threshold(2);
    code(&mut p, THRESHOLD, "numberOfParameters", 9);
    let v = threshold(&p);
    assert_eq!(v.parameters.len(), 2);
    assert_eq!(v.parameter_count, Some(9));
    // The count is not known: what fits is returned and the count is absent.
    let mut p = full_threshold(2);
    code(&mut p, THRESHOLD, "numberOfParameters", 255);
    let v = threshold(&p);
    assert_eq!(v.parameters.len(), 2);
    assert_eq!(v.parameter_count, None);
}

#[test]
fn a_repetition_that_the_payload_cuts_is_not_returned() {
    let p = full_threshold(2);
    for cut in 1..11 {
        let v = threshold(&p[..p.len() - cut]);
        assert_eq!(v.parameters.len(), 1, "{cut}");
        assert_eq!(v.parameters[0].level, Some(0x0100_0000_0000_0000));
    }
    assert_eq!(threshold(&p[..p.len() - 11]).parameters.len(), 1);
    assert_eq!(threshold(&p[..17]).parameters.len(), 0);
    assert_eq!(threshold(&p[..16]).parameter_count, None);
}

#[test]
fn what_a_threshold_parameter_does_not_know_is_absent() {
    let mut written = 0;
    for id in ["parameterNumber", "triggerMethod", "thresholdDataFormat"] {
        for which in SPECIALS {
            for r in 0..2 {
                let mut p = full_threshold(2);
                let f = info(THRESHOLD, id);
                let raw = match which {
                    Special::Unknown => f.unknown,
                    Special::OutOfRange => f.out_of_range,
                    Special::Reserved => f.reserved,
                };
                let Some(raw) = raw else { continue };
                written += 1;
                code_in(&mut p, THRESHOLD, id, r, raw as u64);
                let mut expected = threshold(&full_threshold(2));
                let target = &mut expected.parameters[r];
                match id {
                    "parameterNumber" => target.number = None,
                    "triggerMethod" => target.trigger_method = None,
                    _ => target.data_format = None,
                }
                assert_eq!(threshold(&p), expected, "{id} {which:?} {r}");
            }
        }
    }
    assert!(written >= 18, "{written}");
}

// ---- 126988

#[test]
fn a_value_has_one_parameter_for_each_repetition() {
    let v = value(&full_value(2));
    assert_eq!(v.parameter_count, Some(2));
    assert_eq!(v.values.len(), 2);
    for (r, item) in v.values.iter().enumerate() {
        let r = r as u64;
        assert_eq!(item.number, Some(10 + r as u8));
        assert_eq!(item.data_format, Some(30 + r as u8));
        assert_eq!(item.data, Some(0x0200_0000_0000_0000 + r));
    }
    let none = value(&full_value(0));
    assert_eq!(none.parameter_count, Some(0));
    assert!(none.values.is_empty());
    assert_eq!(value(&full_value(1)).values.len(), 1);
    assert_eq!(value(&full_value(4)).values.len(), 4);
}

#[test]
fn the_data_is_the_whole_64_bits_and_the_counts_bound_the_repetitions() {
    let mut p = full_value(1);
    code_in(&mut p, VALUE, "valueData", 0, u64::MAX);
    assert_eq!(value(&p).values[0].data, Some(u64::MAX));
    let mut p = full_value(3);
    code(&mut p, VALUE, "numberOfParameters", 2);
    assert_eq!(value(&p).values.len(), 2);
    let mut p = full_value(2);
    code(&mut p, VALUE, "numberOfParameters", 9);
    assert_eq!(value(&p).values.len(), 2);
    assert_eq!(value(&p).parameter_count, Some(9));
    code(&mut p, VALUE, "numberOfParameters", 255);
    assert_eq!(value(&p).values.len(), 2);
    assert_eq!(value(&p).parameter_count, None);
}

#[test]
fn a_value_repetition_that_the_payload_cuts_is_not_returned() {
    let p = full_value(2);
    for cut in 1..10 {
        let v = value(&p[..p.len() - cut]);
        assert_eq!(v.values.len(), 1, "{cut}");
    }
    assert_eq!(value(&p[..17]).values.len(), 0);
    assert_eq!(value(&p[..16]).parameter_count, None);
}

#[test]
fn what_a_value_parameter_does_not_know_is_absent() {
    let mut written = 0;
    for id in ["valueParameterNumber", "valueDataFormat"] {
        for which in SPECIALS {
            for r in 0..2 {
                let mut p = full_value(2);
                let f = info(VALUE, id);
                let raw = match which {
                    Special::Unknown => f.unknown,
                    Special::OutOfRange => f.out_of_range,
                    Special::Reserved => f.reserved,
                };
                let Some(raw) = raw else { continue };
                written += 1;
                code_in(&mut p, VALUE, id, r, raw as u64);
                let mut expected = value(&full_value(2));
                let target = &mut expected.values[r];
                if id == "valueParameterNumber" {
                    target.number = None;
                } else {
                    target.data_format = None;
                }
                assert_eq!(value(&p), expected, "{id} {which:?} {r}");
            }
        }
    }
    assert!(written >= 12, "{written}");
}

// ---- no panics

#[test]
fn every_prefix_and_every_fill_decodes_without_a_panic() {
    for len in 0..=300 {
        for fill in [0x00, 0x01, 0x7F, 0x80, 0xAA, 0xFF] {
            let p = vec![fill; len];
            for pgn in ALL {
                let _ = typed(pgn, &p);
            }
        }
    }
}
