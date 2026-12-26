//! Tests for SPEC-0043. Payloads are built from the vendored layouts (`pgn::definitions`) and the string
//! framing of SPEC-0042, never from a second copy of them.

use super::*;
use crate::n2k::typed::tests::hand_written;
use crate::n2k::typed::tests::{blank, code, info, near, set, unknown};
use crate::n2k::typed::{Typed, typed};
use core::f64::consts::PI;

const CONFIGURATION: u32 = 126998;
const ENGINE: u32 = 127498;
const ALERT: u32 = 126985;

fn configuration(p: &[u8]) -> ConfigurationInformation {
    match typed(CONFIGURATION, p) {
        Some(Typed::ConfigurationInformation(v)) => v,
        other => panic!("expected 126998, got {other:?}"),
    }
}

fn engine(p: &[u8]) -> EngineStatic {
    match typed(ENGINE, p) {
        Some(Typed::EngineStatic(v)) => v,
        other => panic!("expected 127498, got {other:?}"),
    }
}

fn alert(p: &[u8]) -> AlertText {
    match typed(ALERT, p) {
        Some(Typed::AlertText(v)) => v,
        other => panic!("expected 126985, got {other:?}"),
    }
}

/// A `STRING_LAU` of one-byte characters (SPEC-0042).
fn lau(text: &[u8]) -> Vec<u8> {
    let mut v = vec![(text.len() + 2) as u8, 1];
    v.extend_from_slice(text);
    v
}

/// A `STRING_LAU` that the length counts a zero byte of.
fn lau_zero(text: &[u8]) -> Vec<u8> {
    let mut v = vec![(text.len() + 3) as u8, 1];
    v.extend_from_slice(text);
    v.push(0);
    v
}

/// A `STRING_LAU` in UTF-16, little-endian.
fn lau_utf16(text: &str) -> Vec<u8> {
    let units: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let mut v = vec![(units.len() + 2) as u8, 0];
    v.extend(units);
    v
}

fn some(text: &str) -> Option<String> {
    Some(text.to_owned())
}

// ---- the lookups

#[test]
fn every_alert_type_of_the_table_has_a_name_and_no_other_code_has() {
    let named = [
        (1, AlertType::EmergencyAlarm),
        (2, AlertType::Alarm),
        (5, AlertType::Warning),
        (8, AlertType::Caution),
    ];
    for (code, expected) in named {
        assert_eq!(AlertType::from_code(code), Some(expected), "{code}");
    }
    for code in (0..=300u64).filter(|c| ![1, 2, 5, 8].contains(c)) {
        assert_eq!(AlertType::from_code(code), None, "{code}");
    }
}

#[test]
fn every_alert_category_of_the_table_has_a_name_and_no_other_code_has() {
    assert_eq!(
        AlertCategory::from_code(0),
        Some(AlertCategory::Navigational)
    );
    assert_eq!(AlertCategory::from_code(1), Some(AlertCategory::Technical));
    for code in 2..=300u64 {
        assert_eq!(AlertCategory::from_code(code), None, "{code}");
    }
}

// ---- 126998

#[test]
fn the_three_texts_of_the_configuration_are_read_in_order() {
    let p = [lau(b"Port engine room"), lau(b"Fitted 2024"), lau(b"Maker")].concat();
    assert_eq!(
        configuration(&p),
        ConfigurationInformation {
            installation_description1: some("Port engine room"),
            installation_description2: some("Fitted 2024"),
            manufacturer_information: some("Maker"),
        }
    );
}

#[test]
fn both_framings_and_utf16_give_the_same_text() {
    let a = [lau_zero(b"Bilge"), lau_zero(b"B"), lau_zero(b"C")].concat();
    assert_eq!(configuration(&a).installation_description1, some("Bilge"));
    assert_eq!(configuration(&a).manufacturer_information, some("C"));
    let b = [lau_utf16("Bilge \u{e6}"), lau(b"B"), lau(b"C")].concat();
    assert_eq!(
        configuration(&b).installation_description1,
        some("Bilge \u{e6}")
    );
}

#[test]
fn an_empty_text_is_absent_and_a_space_is_a_character() {
    let p = [lau(b""), lau(b" "), lau(b"@@\0")].concat();
    let c = configuration(&p);
    assert_eq!(c.installation_description1, None);
    assert_eq!(c.installation_description2, some(" "));
    assert_eq!(c.manufacturer_information, None);
}

#[test]
fn a_cut_payload_keeps_the_texts_before_the_cut_only() {
    let full = [lau(b"One"), lau(b"Two"), lau(b"Three")].concat();
    // Cut inside the third text: the first two stay.
    let c = configuration(&full[..full.len() - 2]);
    assert_eq!(c.installation_description1, some("One"));
    assert_eq!(c.installation_description2, some("Two"));
    assert_eq!(c.manufacturer_information, None);
    // Cut inside the second: the first stays and the third is lost with it.
    let c = configuration(&full[..9]);
    assert_eq!(c.installation_description1, some("One"));
    assert_eq!(c.installation_description2, None);
    assert_eq!(c.manufacturer_information, None);
    // Nothing at all.
    assert_eq!(
        configuration(&[]),
        ConfigurationInformation {
            installation_description1: None,
            installation_description2: None,
            manufacturer_information: None,
        }
    );
}

#[test]
fn a_text_with_an_unknown_control_byte_is_absent_and_the_next_one_is_read() {
    let p = [vec![4u8, 2, b'x', b'y'], lau(b"Two"), lau(b"Three")].concat();
    let c = configuration(&p);
    assert_eq!(c.installation_description1, None);
    assert_eq!(c.installation_description2, some("Two"));
    assert_eq!(c.manufacturer_information, some("Three"));
}

// ---- 127498

fn engine_payload(instance: u64, rpm: f64, vin: &[u8], software: &[u8]) -> Vec<u8> {
    let mut p = blank(3);
    code(&mut p, ENGINE, "instance", instance);
    set(&mut p, ENGINE, "ratedEngineSpeed", rpm);
    p.extend(lau(vin));
    p.extend(lau(software));
    p
}

#[test]
fn an_engines_static_data_has_its_speed_in_radians_per_second() {
    let e = engine(&engine_payload(1, 3600.0, b"VIN123", b"1.0.2"));
    assert_eq!(e.instance, Some(1));
    assert!(near(e.rated_speed.unwrap(), 3600.0 * PI / 30.0));
    assert_eq!(e.vin, some("VIN123"));
    assert_eq!(e.software_id, some("1.0.2"));
}

#[test]
fn an_engines_unknown_speed_and_instance_are_absent_and_the_texts_stay() {
    let mut p = engine_payload(0, 3000.0, b"V", b"S");
    unknown(&mut p, ENGINE, "ratedEngineSpeed");
    unknown(&mut p, ENGINE, "instance");
    let e = engine(&p);
    assert_eq!(e.rated_speed, None);
    assert_eq!(e.instance, None);
    assert_eq!(e.vin, some("V"));
    assert_eq!(e.software_id, some("S"));
}

#[test]
fn an_engines_zero_speed_is_a_speed() {
    let e = engine(&engine_payload(0, 0.0, b"V", b"S"));
    assert_eq!(e.rated_speed, Some(0.0));
    assert_eq!(e.instance, Some(0));
}

#[test]
fn an_engines_empty_texts_are_absent() {
    let e = engine(&engine_payload(0, 1000.0, b"", b""));
    assert_eq!(e.vin, None);
    assert_eq!(e.software_id, None);
    assert!(e.rated_speed.is_some());
}

#[test]
fn an_engines_cut_payload_keeps_the_fixed_fields_and_loses_the_texts() {
    let p = engine_payload(1, 2000.0, b"VIN", b"Soft");
    let e = engine(&p[..6]);
    assert_eq!(e.instance, Some(1));
    assert!(e.rated_speed.is_some());
    assert_eq!(e.vin, None);
    assert_eq!(e.software_id, None);
    // Only the first text is whole.
    let e = engine(&p[..p.len() - 2]);
    assert_eq!(e.vin, some("VIN"));
    assert_eq!(e.software_id, None);
    // Not even the speed.
    let e = engine(&p[..2]);
    assert_eq!(e.instance, Some(1));
    assert_eq!(e.rated_speed, None);
    assert_eq!(engine(&[]).instance, None);
}

// ---- 126985

/// An alert text with every field set to a value of its own.
fn alert_payload(description: &[u8], location: &[u8]) -> Vec<u8> {
    let mut p = blank(17);
    code(&mut p, ALERT, "alertType", 5);
    code(&mut p, ALERT, "alertCategory", 1);
    code(&mut p, ALERT, "alertSystem", 7);
    code(&mut p, ALERT, "alertSubSystem", 8);
    code(&mut p, ALERT, "alertId", 0x1234);
    let f = info(ALERT, "dataSourceNetworkIdName");
    for (i, b) in 0x0102_0304_0506_0708u64.to_le_bytes().iter().enumerate() {
        p[usize::from(f.bit_offset) / 8 + i] = *b;
    }
    code(&mut p, ALERT, "dataSourceInstance", 3);
    code(&mut p, ALERT, "dataSourceIndexSource", 4);
    code(&mut p, ALERT, "alertOccurrenceNumber", 9);
    code(&mut p, ALERT, "languageId", 8);
    p.extend(lau(description));
    p.extend(lau(location));
    p
}

#[test]
fn an_alert_text_has_every_field() {
    let a = alert(&alert_payload(b"Bilge pump on", b"Engine room"));
    assert_eq!(
        a,
        AlertText {
            alert_type: Some(AlertType::Warning),
            alert_category: Some(AlertCategory::Technical),
            system: Some(7),
            sub_system: Some(8),
            alert_id: Some(0x1234),
            data_source: Some(0x0102_0304_0506_0708),
            data_source_instance: Some(3),
            data_source_index: Some(4),
            occurrence: Some(9),
            language: Some(8),
            description: some("Bilge pump on"),
            location: some("Engine room"),
        }
    );
}

#[test]
fn every_alert_type_and_category_is_named_in_a_message() {
    for (raw, expected) in [
        (1, Some(AlertType::EmergencyAlarm)),
        (2, Some(AlertType::Alarm)),
        (5, Some(AlertType::Warning)),
        (8, Some(AlertType::Caution)),
        (0, None),
        (3, None),
        (15, None),
    ] {
        let mut p = alert_payload(b"x", b"y");
        code(&mut p, ALERT, "alertType", raw);
        assert_eq!(alert(&p).alert_type, expected, "type {raw}");
    }
    for (raw, expected) in [
        (0, Some(AlertCategory::Navigational)),
        (1, Some(AlertCategory::Technical)),
        (2, None),
        (15, None),
    ] {
        let mut p = alert_payload(b"x", b"y");
        code(&mut p, ALERT, "alertCategory", raw);
        assert_eq!(alert(&p).alert_category, expected, "category {raw}");
    }
}

#[test]
fn an_alerts_unknown_numbers_are_absent_and_its_texts_stay() {
    let mut p = alert_payload(b"Text", b"Place");
    for id in [
        "alertSystem",
        "alertSubSystem",
        "alertId",
        "dataSourceInstance",
        "dataSourceIndexSource",
        "alertOccurrenceNumber",
        "languageId",
    ] {
        unknown(&mut p, ALERT, id);
    }
    let a = alert(&p);
    assert_eq!(a.system, None);
    assert_eq!(a.sub_system, None);
    assert_eq!(a.alert_id, None);
    assert_eq!(a.data_source_instance, None);
    assert_eq!(a.data_source_index, None);
    assert_eq!(a.occurrence, None);
    assert_eq!(a.language, None);
    assert_eq!(a.description, some("Text"));
    assert_eq!(a.location, some("Place"));
    // Zero is a value, not an absence.
    let mut p = alert_payload(b"Text", b"Place");
    for id in ["alertSystem", "alertId", "languageId"] {
        code(&mut p, ALERT, id, 0);
    }
    let a = alert(&p);
    assert_eq!(a.system, Some(0));
    assert_eq!(a.alert_id, Some(0));
    assert_eq!(a.language, Some(0));
}

#[test]
fn an_alerts_data_source_of_all_ones_is_not_a_device() {
    let mut p = alert_payload(b"x", b"y");
    let at = usize::from(info(ALERT, "dataSourceNetworkIdName").bit_offset) / 8;
    p[at..at + 8].fill(0xFF);
    assert_eq!(alert(&p).data_source, None);
    // A NAME of zeros is as sent.
    p[at..at + 8].fill(0);
    assert_eq!(alert(&p).data_source, Some(0));
    // One bit short of all ones is a NAME.
    p[at..at + 8].fill(0xFF);
    p[at + 7] = 0x7F;
    assert_eq!(alert(&p).data_source, Some(0x7FFF_FFFF_FFFF_FFFF));
}

#[test]
fn an_alerts_empty_location_is_absent() {
    let a = alert(&alert_payload(b"Engine overheating", b""));
    assert_eq!(a.description, some("Engine overheating"));
    assert_eq!(a.location, None);
}

#[test]
fn an_alerts_cut_payload_keeps_only_what_it_holds() {
    let p = alert_payload(b"Text", b"Place");
    // The fixed part is 17 bytes; the language is byte 16.
    let a = alert(&p[..16]);
    assert_eq!(a.occurrence, Some(9));
    assert_eq!(a.language, None);
    assert_eq!(a.description, None);
    let a = alert(&p[..17]);
    assert_eq!(a.language, Some(8));
    assert_eq!(a.description, None);
    assert_eq!(a.location, None);
    // The description is whole and the location is cut.
    let a = alert(&p[..p.len() - 1]);
    assert_eq!(a.description, some("Text"));
    assert_eq!(a.location, None);
    // The data source needs its eight bytes: the NAME ends at byte 13.
    assert_eq!(alert(&p[..12]).data_source, None);
    assert!(alert(&p[..13]).data_source.is_some());
    assert_eq!(alert(&p[..4]).alert_id, None);
    assert_eq!(alert(&p[..5]).alert_id, Some(0x1234));
    assert_eq!(alert(&[]).alert_type, None);
}

// ---- the dispatch and safety

#[test]
fn each_number_gives_its_own_variant_and_the_others_are_not_changed() {
    assert!(matches!(
        typed(CONFIGURATION, &[]),
        Some(Typed::ConfigurationInformation(_))
    ));
    assert!(matches!(typed(ENGINE, &[]), Some(Typed::EngineStatic(_))));
    assert!(matches!(typed(ALERT, &[]), Some(Typed::AlertText(_))));
    // Other numbers near these are not typed here (the alert PGNs are typed by SPEC-0050).
    for pgn in [130060, 130061] {
        assert_eq!(hand_written(pgn, &[0; 40]), None, "{pgn}");
    }
}

#[test]
fn nothing_panics_on_any_length_of_any_number() {
    for pgn in [CONFIGURATION, ENGINE, ALERT] {
        for len in 0..80 {
            for fill in [0x00u8, 0x01, 0x02, 0x55, 0xFF] {
                let _ = typed(pgn, &vec![fill; len]);
            }
        }
    }
}
