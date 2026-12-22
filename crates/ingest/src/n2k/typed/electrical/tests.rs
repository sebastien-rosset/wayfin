//! Tests for SPEC-0052. Payloads are built from the vendored layouts (`pgn::definitions`).

use super::*;
use crate::n2k::pgn::definitions;
use crate::n2k::typed::tests::{blank, code, info, set, write};
use crate::n2k::typed::{Typed, typed};

const IN: u32 = 127503;
const OUT: u32 = 127504;
const POWER: [u32; 3] = [127744, 127745, 127746];
const VOLTS: [u32; 3] = [127747, 127748, 127749];
const CONV: u32 = 127750;
const DC: u32 = 127751;
/// The bits of one line of 127503 and 127504.
const LINE_BITS: usize = 144;

fn input(p: &[u8]) -> AcInputStatus {
    match typed(IN, p) {
        Some(Typed::AcInputStatus(v)) => v,
        other => panic!("{other:?}"),
    }
}

fn output(p: &[u8]) -> AcOutputStatus {
    match typed(OUT, p) {
        Some(Typed::AcOutputStatus(v)) => v,
        other => panic!("{other:?}"),
    }
}

fn power(pgn: u32, p: &[u8]) -> AcPower {
    match typed(pgn, p) {
        Some(Typed::AcPower(v)) => v,
        other => panic!("{other:?}"),
    }
}

fn volts(pgn: u32, p: &[u8]) -> AcVoltage {
    match typed(pgn, p) {
        Some(Typed::AcVoltage(v)) => v,
        other => panic!("{other:?}"),
    }
}

fn converter(p: &[u8]) -> ConverterStatus {
    match typed(CONV, p) {
        Some(Typed::ConverterStatus(v)) => v,
        other => panic!("{other:?}"),
    }
}

fn dc(p: &[u8]) -> DcVoltageCurrent {
    match typed(DC, p) {
        Some(Typed::DcVoltageCurrent(v)) => v,
        other => panic!("{other:?}"),
    }
}

fn is(a: Option<f64>, b: f64) -> bool {
    a.is_some_and(|a| (a - b).abs() < 1e-9)
}

/// Writes a physical value into a field of one line.
fn set_in(p: &mut [u8], pgn: u32, id: &str, line: usize, value: f64) {
    let f = info(pgn, id);
    let raw = ((value - f.offset) / f.resolution).round() as i64;
    write(
        p,
        usize::from(f.bit_offset) + line * LINE_BITS,
        usize::from(f.bit_length),
        raw as u64,
    );
}

/// Writes a raw value into a field of one line.
fn raw_in(p: &mut [u8], pgn: u32, id: &str, line: usize, raw: u64) {
    let f = info(pgn, id);
    write(
        p,
        usize::from(f.bit_offset) + line * LINE_BITS,
        usize::from(f.bit_length),
        raw,
    );
}

fn lines(pgn: u32, n: usize) -> Vec<u8> {
    let mut p = blank(2 + n * LINE_BITS / 8);
    code(&mut p, pgn, "instance", 1);
    code(&mut p, pgn, "numberOfLines", n as u64);
    for l in 0..n {
        let x = l as f64;
        raw_in(&mut p, pgn, "line", l, l as u64 % 3);
        set_in(&mut p, pgn, "voltage", l, 230.0 + x);
        set_in(&mut p, pgn, "current", l, 10.5 + x);
        set_in(&mut p, pgn, "frequency", l, 50.0 + x);
        set_in(&mut p, pgn, "breakerSize", l, 16.0 + x);
        set_in(&mut p, pgn, "realPower", l, 2000.0 + x);
        set_in(&mut p, pgn, "reactivePower", l, 300.0 + x);
        set_in(&mut p, pgn, "powerFactor", l, 0.95);
    }
    p
}

#[test]
fn the_widths_are_those_of_the_database() {
    for pgn in [IN, OUT] {
        let d = definitions(pgn)[0];
        let start = usize::from(d.repeat.expect("repeating").start_field) - 1;
        let width: usize = d.fields[start..]
            .iter()
            .map(|f| usize::from(f.bit_length))
            .sum();
        assert_eq!(width, LINE_BITS);
    }
}

#[test]
fn the_ten_numbers_give_their_own_variants() {
    assert!(matches!(typed(IN, &[]), Some(Typed::AcInputStatus(_))));
    assert!(matches!(typed(OUT, &[]), Some(Typed::AcOutputStatus(_))));
    for (pgn, phase) in POWER.into_iter().zip([AcPhase::A, AcPhase::B, AcPhase::C]) {
        assert_eq!(power(pgn, &[0; 8]).phase, phase);
    }
    for (pgn, phase) in VOLTS.into_iter().zip([AcPhase::A, AcPhase::B, AcPhase::C]) {
        assert_eq!(volts(pgn, &[0; 8]).phase, phase);
    }
    assert!(matches!(
        typed(CONV, &[0; 8]),
        Some(Typed::ConverterStatus(_))
    ));
    assert!(matches!(
        typed(DC, &[0; 8]),
        Some(Typed::DcVoltageCurrent(_))
    ));
}

#[test]
fn the_lookups_have_exactly_the_codes_of_the_database() {
    assert_eq!(AcLine::from_code(0), Some(AcLine::Line1));
    assert_eq!(AcLine::from_code(1), Some(AcLine::Line2));
    assert_eq!(AcLine::from_code(2), Some(AcLine::Line3));
    assert_eq!(Acceptability::from_code(0), Some(Acceptability::BadLevel));
    assert_eq!(
        Acceptability::from_code(1),
        Some(Acceptability::BadFrequency)
    );
    assert_eq!(
        Acceptability::from_code(2),
        Some(Acceptability::BeingQualified)
    );
    assert_eq!(Acceptability::from_code(3), Some(Acceptability::Good));
    assert_eq!(Waveform::from_code(0), Some(Waveform::SineWave));
    assert_eq!(Waveform::from_code(1), Some(Waveform::ModifiedSineWave));
    use ConverterState::*;
    let states = [
        Off,
        LowPowerMode,
        Fault,
        Bulk,
        Absorption,
        Float,
        Storage,
        Equalize,
        PassThrough,
        Inverting,
        Assisting,
    ];
    for (raw, state) in states.into_iter().enumerate() {
        assert_eq!(ConverterState::from_code(raw as u64), Some(state));
    }
    assert_eq!(
        ConverterCondition::from_code(0),
        Some(ConverterCondition::Good)
    );
    assert_eq!(
        ConverterCondition::from_code(1),
        Some(ConverterCondition::Warning)
    );
    assert_eq!(
        ConverterCondition::from_code(2),
        Some(ConverterCondition::Error)
    );
    for raw in 3..=20 {
        assert_eq!(AcLine::from_code(raw), None);
        assert_eq!(ConverterCondition::from_code(raw), None);
    }
    for raw in 4..=20 {
        assert_eq!(Acceptability::from_code(raw), None);
    }
    for raw in 2..=20 {
        assert_eq!(Waveform::from_code(raw), None);
    }
    for raw in 11..=300 {
        assert_eq!(ConverterState::from_code(raw), None);
    }
}

#[test]
fn an_ac_input_has_every_line() {
    let mut p = lines(IN, 3);
    raw_in(&mut p, IN, "acceptability", 1, 3);
    raw_in(&mut p, IN, "acceptability", 2, 2);
    let v = input(&p);
    assert_eq!(
        (v.instance, v.line_count, v.lines.len()),
        (Some(1), Some(3), 3)
    );
    for (l, line) in v.lines.iter().enumerate() {
        let x = l as f64;
        assert_eq!(line.line, AcLine::from_code(l as u64));
        assert!(is(line.voltage, 230.0 + x));
        assert!(is(line.current, 10.5 + x));
        assert!(is(line.frequency, 50.0 + x));
        assert!(is(line.breaker_size, 16.0 + x));
        assert!(is(line.real_power, 2000.0 + x));
        assert!(is(line.reactive_power, 300.0 + x));
        assert!(is(line.power_factor, 0.95));
    }
    assert_eq!(v.lines[0].acceptability, Some(Acceptability::BadLevel));
    assert_eq!(v.lines[1].acceptability, Some(Acceptability::Good));
    assert_eq!(
        v.lines[2].acceptability,
        Some(Acceptability::BeingQualified)
    );
}

#[test]
fn an_ac_output_has_every_line() {
    let mut p = lines(OUT, 2);
    raw_in(&mut p, OUT, "waveform", 1, 1);
    let v = output(&p);
    assert_eq!(
        (v.instance, v.line_count, v.lines.len()),
        (Some(1), Some(2), 2)
    );
    assert_eq!(v.lines[0].waveform, Some(Waveform::SineWave));
    assert_eq!(v.lines[1].waveform, Some(Waveform::ModifiedSineWave));
    assert_eq!(v.lines[1].line, Some(AcLine::Line2));
    assert!(is(v.lines[1].voltage, 231.0));
    assert!(is(v.lines[1].current, 11.5));
    assert!(is(v.lines[1].frequency, 51.0));
    assert!(is(v.lines[1].breaker_size, 17.0));
    assert!(is(v.lines[1].real_power, 2001.0));
    assert!(is(v.lines[1].reactive_power, 301.0));
    assert!(is(v.lines[1].power_factor, 0.95));
}

#[test]
fn what_a_line_does_not_know_is_absent() {
    let mut p = lines(IN, 2);
    for id in [
        "voltage",
        "current",
        "frequency",
        "breakerSize",
        "realPower",
        "reactivePower",
        "powerFactor",
    ] {
        let f = info(IN, id);
        for raw in [f.unknown, f.out_of_range, f.reserved] {
            let mut p = lines(IN, 2);
            raw_in(&mut p, IN, id, 1, raw.expect(id) as u64);
            let mut expected = input(&lines(IN, 2));
            let line = &mut expected.lines[1];
            match id {
                "voltage" => line.voltage = None,
                "current" => line.current = None,
                "frequency" => line.frequency = None,
                "breakerSize" => line.breaker_size = None,
                "realPower" => line.real_power = None,
                "reactivePower" => line.reactive_power = None,
                _ => line.power_factor = None,
            }
            assert_eq!(input(&p), expected, "{id} {raw:?}");
        }
    }
    raw_in(&mut p, IN, "line", 0, 3);
    assert_eq!(input(&p).lines[0].line, None);
    let mut p = lines(OUT, 1);
    raw_in(&mut p, OUT, "waveform", 0, 7);
    assert_eq!(output(&p).lines[0].waveform, None);
    raw_in(&mut p, OUT, "waveform", 0, 2);
    assert_eq!(output(&p).lines[0].waveform, None);
}

#[test]
fn a_power_factor_is_within_one() {
    for (value, expected) in [
        (1.0, Some(1.0)),
        (-1.0, Some(-1.0)),
        (0.0, Some(0.0)),
        (1.01, None),
        (-1.01, None),
    ] {
        let mut i = lines(IN, 1);
        set_in(&mut i, IN, "powerFactor", 0, value);
        assert_eq!(input(&i).lines[0].power_factor, expected, "{value}");
        let mut o = lines(OUT, 1);
        set_in(&mut o, OUT, "powerFactor", 0, value);
        assert_eq!(output(&o).lines[0].power_factor, expected, "{value}");
    }
}

#[test]
fn the_count_and_the_payload_bound_the_lines() {
    let none = input(&lines(IN, 0));
    assert_eq!((none.line_count, none.lines.len()), (Some(0), 0));
    let mut p = lines(IN, 3);
    code(&mut p, IN, "numberOfLines", 1);
    assert_eq!(input(&p).lines.len(), 1);
    code(&mut p, IN, "numberOfLines", 9);
    assert_eq!(input(&p).lines.len(), 3);
    assert_eq!(input(&p).line_count, Some(9));
    code(&mut p, IN, "numberOfLines", 255);
    assert_eq!(input(&p).lines.len(), 3);
    assert_eq!(input(&p).line_count, None);
    let p = lines(OUT, 2);
    assert_eq!(output(&p[..p.len() - 1]).lines.len(), 1);
    assert_eq!(output(&p[..2]).lines.len(), 0);
    assert_eq!(output(&p[..1]).line_count, None);
}

#[test]
fn power_and_current_of_a_phase() {
    for pgn in POWER {
        let mut p = blank(8);
        code(&mut p, pgn, "sid", 3);
        code(&mut p, pgn, "connectionNumber", 2);
        set(&mut p, pgn, "acRmsCurrent", 12.5);
        set(&mut p, pgn, "power", -1500.0);
        let v = power(pgn, &p);
        assert_eq!((v.sid, v.connection), (Some(3), Some(2)));
        assert!(is(v.rms_current, 12.5));
        assert!(is(v.power, -1500.0));
        for id in ["sid", "connectionNumber", "acRmsCurrent", "power"] {
            let f = info(pgn, id);
            for raw in [f.unknown, f.out_of_range, f.reserved] {
                let mut q = p.clone();
                write(
                    &mut q,
                    usize::from(f.bit_offset),
                    usize::from(f.bit_length),
                    raw.expect(id) as u64,
                );
                let mut expected = v.clone();
                match id {
                    "sid" => expected.sid = None,
                    "connectionNumber" => expected.connection = None,
                    "acRmsCurrent" => expected.rms_current = None,
                    _ => expected.power = None,
                }
                assert_eq!(power(pgn, &q), expected, "{pgn} {id}");
            }
        }
        assert_eq!(power(pgn, &p[..7]).power, None);
    }
}

#[test]
fn voltage_and_frequency_of_a_phase() {
    for pgn in VOLTS {
        let mut p = blank(8);
        code(&mut p, pgn, "sid", 4);
        code(&mut p, pgn, "connectionNumber", 1);
        set(&mut p, pgn, "acVoltageLineToNeutral", 230.5);
        set(&mut p, pgn, "acVoltageLineToLine", 400.1);
        set(&mut p, pgn, "frequency", 49.9);
        let v = volts(pgn, &p);
        assert_eq!((v.sid, v.connection), (Some(4), Some(1)));
        assert!(is(v.line_to_neutral, 230.5));
        assert!(is(v.line_to_line, 400.1));
        assert!(is(v.frequency, 49.9));
        for id in [
            "sid",
            "connectionNumber",
            "acVoltageLineToNeutral",
            "acVoltageLineToLine",
            "frequency",
        ] {
            let f = info(pgn, id);
            let mut q = p.clone();
            write(
                &mut q,
                usize::from(f.bit_offset),
                usize::from(f.bit_length),
                f.unknown.expect(id) as u64,
            );
            let mut expected = v.clone();
            match id {
                "sid" => expected.sid = None,
                "connectionNumber" => expected.connection = None,
                "acVoltageLineToNeutral" => expected.line_to_neutral = None,
                "acVoltageLineToLine" => expected.line_to_line = None,
                _ => expected.frequency = None,
            }
            assert_eq!(volts(pgn, &q), expected, "{pgn} {id}");
        }
        assert_eq!(volts(pgn, &p[..7]).frequency, None);
    }
}

#[test]
fn a_converter_status_reads_each_condition_on_its_own_bits() {
    let mut p = blank(8);
    code(&mut p, CONV, "sid", 5);
    code(&mut p, CONV, "connectionNumber", 6);
    code(&mut p, CONV, "operatingState", 9);
    code(&mut p, CONV, "temperatureState", 0);
    code(&mut p, CONV, "overloadState", 1);
    code(&mut p, CONV, "lowDcVoltageState", 2);
    code(&mut p, CONV, "rippleState", 3);
    let v = converter(&p);
    assert_eq!((v.sid, v.connection), (Some(5), Some(6)));
    assert_eq!(v.state, Some(ConverterState::Inverting));
    assert_eq!(v.temperature, Some(ConverterCondition::Good));
    assert_eq!(v.overload, Some(ConverterCondition::Warning));
    assert_eq!(v.low_dc_voltage, Some(ConverterCondition::Error));
    assert_eq!(v.ripple, None);
    code(&mut p, CONV, "rippleState", 1);
    code(&mut p, CONV, "operatingState", 255);
    let v = converter(&p);
    assert_eq!(v.ripple, Some(ConverterCondition::Warning));
    assert_eq!(v.state, None);
    assert_eq!(converter(&p[..3]).temperature, None);
    assert_eq!(converter(&[]).state, None);
}

#[test]
fn a_dc_voltage_and_a_signed_current() {
    let mut p = blank(8);
    code(&mut p, DC, "sid", 7);
    code(&mut p, DC, "connectionNumber", 8);
    set(&mut p, DC, "dcVoltage", 13.8);
    set(&mut p, DC, "dcCurrent", -42.25);
    let v = dc(&p);
    assert_eq!((v.sid, v.connection), (Some(7), Some(8)));
    assert!(is(v.voltage, 13.8));
    assert!(is(v.current, -42.25));
    for id in ["sid", "connectionNumber", "dcVoltage", "dcCurrent"] {
        let f = info(DC, id);
        for raw in [f.unknown, f.out_of_range, f.reserved] {
            let mut q = p.clone();
            write(
                &mut q,
                usize::from(f.bit_offset),
                usize::from(f.bit_length),
                raw.expect(id) as u64,
            );
            let mut expected = v.clone();
            match id {
                "sid" => expected.sid = None,
                "connectionNumber" => expected.connection = None,
                "dcVoltage" => expected.voltage = None,
                _ => expected.current = None,
            }
            assert_eq!(dc(&q), expected, "{id}");
        }
    }
    assert_eq!(dc(&p[..6]).current, None);
}

#[test]
fn every_length_and_fill_decodes_without_a_panic() {
    for len in 0..=120 {
        for fill in [0x00, 0x01, 0x7F, 0x80, 0xAA, 0xFF] {
            let p = vec![fill; len];
            for pgn in [IN, OUT, CONV, DC].into_iter().chain(POWER).chain(VOLTS) {
                let _ = typed(pgn, &p);
            }
        }
    }
}
