//! Tests for SPEC-0127. Payloads are built from the vendored layouts (`pgn::definitions`).

use super::*;
use crate::n2k::typed::tests::{blank, code, near, set, unknown};
use crate::n2k::typed::{Typed, typed};

use AcPart::{Average, PhaseA, PhaseB, PhaseC, Total};
use AcSource::{Bus, Generator, Utility};

const BASIC: [(u32, AcSource, AcPart); 12] = [
    (65003, Bus, PhaseA),
    (65002, Bus, PhaseB),
    (65001, Bus, PhaseC),
    (65004, Bus, Average),
    (65014, Utility, PhaseA),
    (65011, Utility, PhaseB),
    (65008, Utility, PhaseC),
    (65017, Utility, Average),
    (65027, Generator, PhaseA),
    (65024, Generator, PhaseB),
    (65021, Generator, PhaseC),
    (65030, Generator, Average),
];
const REAL: [(u32, AcSource, AcPart); 8] = [
    (65013, Utility, PhaseA),
    (65010, Utility, PhaseB),
    (65007, Utility, PhaseC),
    (65016, Utility, Total),
    (65026, Generator, PhaseA),
    (65023, Generator, PhaseB),
    (65020, Generator, PhaseC),
    (65029, Generator, Total),
];
const REACTIVE: [(u32, AcSource, AcPart); 8] = [
    (65012, Utility, PhaseA),
    (65009, Utility, PhaseB),
    (65006, Utility, PhaseC),
    (65015, Utility, Total),
    (65025, Generator, PhaseA),
    (65022, Generator, PhaseB),
    (65019, Generator, PhaseC),
    (65028, Generator, Total),
];
const ENERGY: [(u32, AcSource); 2] = [(65005, Utility), (65018, Generator)];

#[test]
fn basic_quantities_are_read() {
    for (pgn, source, part) in BASIC {
        let mut p = blank(8);
        set(&mut p, pgn, "lineLineAcRmsVoltage", 400.0);
        set(&mut p, pgn, "lineNeutralAcRmsVoltage", 230.0);
        set(&mut p, pgn, "acFrequency", 50.0);
        if source != Bus {
            set(&mut p, pgn, "acRmsCurrent", 16.0);
        }
        let Some(Typed::AcBasicQuantities(v)) = typed(pgn, &p) else {
            panic!("{pgn}");
        };
        assert_eq!((v.source, v.part), (source, part), "{pgn}");
        assert_eq!(v.line_to_line, Some(400.0), "{pgn}");
        assert_eq!(v.line_to_neutral, Some(230.0), "{pgn}");
        assert_eq!(v.frequency, Some(50.0), "{pgn}");
        assert_eq!(v.current, (source != Bus).then_some(16.0), "{pgn}");
    }
}

#[test]
fn powers_are_the_raw_number_less_two_thousand_million() {
    for (pgn, source, part) in REAL {
        // 2 000 001 500 and 1 999 999 000, little-endian.
        let mut p = 2_000_001_500u32.to_le_bytes().to_vec();
        p.extend(1_999_999_000u32.to_le_bytes());
        let Some(Typed::AcRealPower(v)) = typed(pgn, &p) else {
            panic!("{pgn}");
        };
        assert_eq!((v.source, v.part), (source, part), "{pgn}");
        assert_eq!(v.real_power, Some(1500.0), "{pgn}");
        assert_eq!(v.apparent_power, Some(-1000.0), "{pgn}");
    }
}

#[test]
fn an_all_ones_power_is_absent_and_never_a_number() {
    for (pgn, ..) in REAL {
        for special in [0xFFu8, 0xFE, 0xFD] {
            let mut p = vec![special, 0xFF, 0xFF, 0xFF, special, 0xFF, 0xFF, 0xFF];
            let Some(Typed::AcRealPower(v)) = typed(pgn, &p) else {
                panic!("{pgn}");
            };
            assert_eq!((v.real_power, v.apparent_power), (None, None), "{pgn}");
            p.truncate(3);
            let Some(Typed::AcRealPower(v)) = typed(pgn, &p) else {
                panic!("{pgn}");
            };
            assert_eq!((v.real_power, v.apparent_power), (None, None), "{pgn}");
        }
    }
    for (pgn, ..) in REACTIVE {
        let Some(Typed::AcReactivePower(v)) = typed(pgn, &[0xFF; 8]) else {
            panic!("{pgn}");
        };
        assert_eq!(v.reactive_power, None, "{pgn}");
        assert_eq!(v.power_factor, None, "{pgn}");
        assert_eq!(v.direction, None, "{pgn}");
    }
}

#[test]
fn reactive_power_has_its_factor_and_direction() {
    for (pgn, source, part) in REACTIVE {
        let mut p = 1_999_999_500u32.to_le_bytes().to_vec();
        p.extend([0, 0, 0, 0]);
        set(&mut p, pgn, "powerFactor", 0.5);
        code(&mut p, pgn, "powerFactorLagging", 1);
        let Some(Typed::AcReactivePower(v)) = typed(pgn, &p) else {
            panic!("{pgn}");
        };
        assert_eq!((v.source, v.part), (source, part), "{pgn}");
        assert_eq!(v.reactive_power, Some(-500.0), "{pgn}");
        assert!(near(v.power_factor.unwrap(), 0.5), "{pgn}");
        assert_eq!(v.direction, Some(PowerFactorDirection::Lagging), "{pgn}");

        set(&mut p, pgn, "powerFactor", 1.5);
        code(&mut p, pgn, "powerFactorLagging", 2);
        let Some(Typed::AcReactivePower(v)) = typed(pgn, &p) else {
            panic!("{pgn}");
        };
        assert_eq!((v.power_factor, v.direction), (None, None), "{pgn}");
    }
}

#[test]
fn energy_is_in_joules_and_absent_when_unknown() {
    for (pgn, source) in ENERGY {
        let mut p = blank(8);
        set(&mut p, pgn, "totalEnergyExport", 2.0);
        unknown(&mut p, pgn, "totalEnergyImport");
        let Some(Typed::AcEnergy(v)) = typed(pgn, &p) else {
            panic!("{pgn}");
        };
        assert_eq!(v.source, source);
        assert_eq!(v.exported, Some(7_200_000.0));
        assert_eq!(v.imported, None);
    }
}

#[test]
fn no_payload_panics_and_a_missing_field_is_none() {
    for pgn in 65001..=65030 {
        for len in 0..12 {
            for fill in [0x00, 0x55, 0xfe, 0xff] {
                assert!(typed(pgn, &vec![fill; len]).is_some(), "{pgn}");
            }
        }
    }
    let Some(Typed::AcBasicQuantities(v)) = typed(65030, &[]) else {
        panic!();
    };
    assert_eq!(
        (v.line_to_line, v.line_to_neutral, v.frequency, v.current),
        (None, None, None, None)
    );
}
