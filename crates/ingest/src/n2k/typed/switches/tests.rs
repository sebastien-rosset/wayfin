//! Tests for SPEC-0054. Payloads are built from the vendored layouts (`pgn::definitions`).

use super::*;
use crate::n2k::typed::tests::{blank, code, info, write};
use crate::n2k::typed::{Typed, typed};

const LOAD: u32 = 127500;
const STATUS: u32 = 127501;
const CONTROL: u32 = 127502;

fn status(p: &[u8]) -> SwitchBankStatus {
    match typed(STATUS, p) {
        Some(Typed::SwitchBankStatus(v)) => v,
        other => panic!("{other:?}"),
    }
}

fn control(p: &[u8]) -> SwitchBankControl {
    match typed(CONTROL, p) {
        Some(Typed::SwitchBankControl(v)) => v,
        other => panic!("{other:?}"),
    }
}

fn load(p: &[u8]) -> LoadController {
    match typed(LOAD, p) {
        Some(Typed::LoadController(v)) => v,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_switch_action_has_the_codes_of_the_database_and_reserved_is_none() {
    assert_eq!(SwitchAction::from_code(0), Some(SwitchAction::Off));
    assert_eq!(SwitchAction::from_code(1), Some(SwitchAction::On));
    assert_eq!(SwitchAction::from_code(3), Some(SwitchAction::NoChange));
    assert_eq!(SwitchAction::from_code(2), None);
    for raw in 4..=20 {
        assert_eq!(SwitchAction::from_code(raw), None);
    }
}

#[test]
fn each_indicator_is_read_from_its_own_bits() {
    for n in 1..=BANK_SIZE {
        for (raw, expected) in [(0, Some(false)), (1, Some(true)), (2, None), (3, None)] {
            // Every other indicator is the opposite, so a neighbour's bits cannot pass for these.
            let other = u64::from(raw != 1);
            let mut p = blank(8);
            code(&mut p, STATUS, "instance", 5);
            for m in 1..=BANK_SIZE {
                code(&mut p, STATUS, &format!("indicator{m}"), other);
            }
            code(&mut p, STATUS, &format!("indicator{n}"), raw);
            let v = status(&p);
            assert_eq!(v.instance, Some(5));
            for m in 1..=BANK_SIZE {
                let want = if m == n { expected } else { Some(other == 1) };
                assert_eq!(v.indicators[m - 1], want, "{n} {raw} {m}");
            }
        }
    }
}

#[test]
fn each_switch_is_read_from_its_own_bits() {
    for n in 1..=BANK_SIZE {
        for (raw, expected) in [
            (0, Some(SwitchAction::Off)),
            (1, Some(SwitchAction::On)),
            (2, None),
            (3, Some(SwitchAction::NoChange)),
        ] {
            let other = if raw == 1 { 0 } else { 1 };
            let mut p = blank(8);
            code(&mut p, CONTROL, "instance", 9);
            for m in 1..=BANK_SIZE {
                code(&mut p, CONTROL, &format!("switch{m}"), other);
            }
            code(&mut p, CONTROL, &format!("switch{n}"), raw);
            let v = control(&p);
            assert_eq!(v.instance, Some(9));
            for m in 1..=BANK_SIZE {
                let want = if m == n {
                    expected
                } else {
                    SwitchAction::from_code(other)
                };
                assert_eq!(v.switches[m - 1], want, "{n} {raw} {m}");
            }
        }
    }
}

#[test]
fn what_a_short_payload_does_not_hold_is_not_off() {
    let v = status(&[1, 0]);
    assert_eq!(v.indicators[..4], [Some(false); 4]);
    assert_eq!(v.indicators[4..], [None; 24]);
    let v = control(&[1]);
    assert_eq!(v.switches, [None; BANK_SIZE]);
    assert_eq!(status(&[]).instance, None);
}

#[test]
fn a_load_controller_has_every_field_as_sent() {
    let ids = [
        "sequenceId",
        "connectionId",
        "state",
        "status",
        "operationalStatusControl",
        "pwmDutyCycle",
        "timeon",
        "timeoff",
    ];
    let p: Vec<u8> = (1..=8).collect();
    let fields = |v: &LoadController| {
        [
            v.sequence_id,
            v.connection_id,
            v.state,
            v.status,
            v.operational_status_control,
            v.pwm_duty_cycle,
            v.time_on,
            v.time_off,
        ]
    };
    assert_eq!(
        fields(&load(&p)),
        core::array::from_fn(|i| Some(i as u8 + 1))
    );
    for (i, id) in ids.into_iter().enumerate() {
        let f = info(LOAD, id);
        for raw in [f.unknown, f.out_of_range, f.reserved] {
            let mut q = p.clone();
            write(
                &mut q,
                usize::from(f.bit_offset),
                usize::from(f.bit_length),
                raw.expect(id) as u64,
            );
            let mut expected = fields(&load(&p));
            expected[i] = None;
            assert_eq!(fields(&load(&q)), expected, "{id}");
        }
    }
    assert_eq!(load(&p[..7]).time_off, None);
}

#[test]
fn every_length_and_fill_decodes_without_a_panic() {
    for len in 0..=16 {
        for fill in [0x00, 0x01, 0x7F, 0x80, 0xAA, 0xFF] {
            for pgn in [LOAD, STATUS, CONTROL] {
                let _ = typed(pgn, &vec![fill; len]);
            }
        }
    }
}
