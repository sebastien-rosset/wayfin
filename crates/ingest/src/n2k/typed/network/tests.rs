//! Tests for SPEC-0040. Payloads are built from the vendored layouts (`pgn::definitions`), never from a
//! second copy of them.

use super::*;
use crate::n2k::typed::tests::hand_written;
use crate::n2k::typed::tests::{blank, code, info, near, set};
use crate::n2k::typed::{Typed, typed};

const REQUEST: u32 = 59904;
const ACK: u32 = 59392;
const CLAIM: u32 = 60928;
const HEARTBEAT: u32 = 126993;
const PRODUCT: u32 = 126996;

fn request(p: &[u8]) -> IsoRequest {
    match typed(REQUEST, p) {
        Some(Typed::IsoRequest(v)) => v,
        other => panic!("expected 59904, got {other:?}"),
    }
}

fn ack(p: &[u8]) -> IsoAcknowledgement {
    match typed(ACK, p) {
        Some(Typed::IsoAcknowledgement(v)) => v,
        other => panic!("expected 59392, got {other:?}"),
    }
}

fn claim(p: &[u8]) -> AddressClaim {
    match typed(CLAIM, p) {
        Some(Typed::AddressClaim(v)) => v,
        other => panic!("expected 60928, got {other:?}"),
    }
}

fn heartbeat(p: &[u8]) -> Heartbeat {
    match typed(HEARTBEAT, p) {
        Some(Typed::Heartbeat(v)) => v,
        other => panic!("expected 126993, got {other:?}"),
    }
}

fn product(p: &[u8]) -> ProductInformation {
    match typed(PRODUCT, p) {
        Some(Typed::ProductInformation(v)) => v,
        other => panic!("expected 126996, got {other:?}"),
    }
}

/// Sets a field to the raw value the database gives for `what` ("unknown", "out of range" or
/// "reserved"); false when it gives none for that field.
fn special(payload: &mut [u8], pgn: u32, id: &str, what: &str) -> bool {
    let f = info(pgn, id);
    let raw = match what {
        "unknown" => f.unknown,
        "out of range" => f.out_of_range,
        _ => f.reserved,
    };
    match raw {
        Some(raw) => {
            code(payload, pgn, id, raw as u64);
            true
        }
        None => false,
    }
}

fn filled_ack() -> Vec<u8> {
    let mut p = blank(8);
    code(&mut p, ACK, "control", 1);
    code(&mut p, ACK, "groupFunction", 3);
    code(&mut p, ACK, "pgn", 126_996);
    p
}

fn filled_claim() -> Vec<u8> {
    let mut p = blank(8);
    code(&mut p, CLAIM, "uniqueNumber", 123_456);
    code(&mut p, CLAIM, "manufacturerCode", 275);
    code(&mut p, CLAIM, "deviceInstanceLower", 5);
    code(&mut p, CLAIM, "deviceInstanceUpper", 17);
    code(&mut p, CLAIM, "deviceFunction", 130);
    code(&mut p, CLAIM, "deviceClass", 60);
    code(&mut p, CLAIM, "systemInstance", 2);
    code(&mut p, CLAIM, "industryGroup", 4);
    code(&mut p, CLAIM, "arbitraryAddressCapable", 1);
    p
}

fn filled_heartbeat() -> Vec<u8> {
    let mut p = blank(8);
    set(&mut p, HEARTBEAT, "dataTransmitOffset", 1.5);
    code(&mut p, HEARTBEAT, "sequenceCounter", 9);
    code(&mut p, HEARTBEAT, "controller1State", 1);
    code(&mut p, HEARTBEAT, "controller2State", 2);
    code(&mut p, HEARTBEAT, "equipmentStatus", 1);
    p
}

/// Writes `text` (at most 32 bytes) into a text field, padded with `pad`.
fn put_text(p: &mut [u8], id: &str, text: &[u8], pad: u8) {
    let start = usize::from(info(PRODUCT, id).bit_offset) / 8;
    for (i, byte) in p[start..start + 32].iter_mut().enumerate() {
        *byte = text.get(i).copied().unwrap_or(pad);
    }
}

fn filled_product() -> Vec<u8> {
    let mut p = blank(134);
    set(&mut p, PRODUCT, "nmea2000Version", 2.1);
    code(&mut p, PRODUCT, "productCode", 1234);
    put_text(&mut p, "modelId", b"Depth Sounder", 0xFF);
    put_text(&mut p, "softwareVersionCode", b"1.2.3", 0);
    put_text(&mut p, "modelVersion", b"B", b'@');
    put_text(&mut p, "modelSerialCode", b"SN 0042", 0xFF);
    code(&mut p, PRODUCT, "certificationLevel", 1);
    code(&mut p, PRODUCT, "loadEquivalency", 3);
    p
}

// ---- criterion 1

#[test]
fn each_pgn_gives_its_own_variant() {
    assert!(matches!(
        typed(REQUEST, &[0; 3]),
        Some(Typed::IsoRequest(_))
    ));
    assert!(matches!(
        typed(ACK, &[0; 8]),
        Some(Typed::IsoAcknowledgement(_))
    ));
    assert!(matches!(
        typed(CLAIM, &[0; 8]),
        Some(Typed::AddressClaim(_))
    ));
    assert!(matches!(
        typed(HEARTBEAT, &[0; 8]),
        Some(Typed::Heartbeat(_))
    ));
    assert!(matches!(
        typed(PRODUCT, &[0; 134]),
        Some(Typed::ProductInformation(_))
    ));
    // The neighbours are not in the table.
    for pgn in [
        59391, 59393, 59903, 59905, 60927, 60929, 126994, 126995, 126997,
    ] {
        assert_eq!(hand_written(pgn, &[0; 134]), None, "{pgn}");
    }
}

// ---- criteria 2 and 3

#[test]
fn a_request_names_a_pgn() {
    for (raw, expected) in [
        (0u64, Some(0u32)),
        (126_996, Some(126_996)),
        (262_143, Some(262_143)),
        (262_144, None),
        (0xFF_FFFF, None),
    ] {
        let mut p = blank(3);
        code(&mut p, REQUEST, "pgn", raw);
        assert_eq!(request(&p).pgn, expected, "{raw}");
    }
    assert_eq!(request(&[]).pgn, None);
    assert_eq!(request(&[0x14, 0xF0]).pgn, None);
}

#[test]
fn the_acknowledgement_message() {
    let v = ack(&filled_ack());
    assert_eq!(v.control, Some(IsoControl::Nak));
    assert_eq!(v.group_function, Some(3));
    assert_eq!(v.pgn, Some(126_996));
}

#[test]
fn every_control_has_a_name_and_the_others_have_none() {
    let all = [
        IsoControl::Ack,
        IsoControl::Nak,
        IsoControl::AccessDenied,
        IsoControl::AddressBusy,
    ];
    for (raw, expected) in all.into_iter().enumerate() {
        let mut p = filled_ack();
        code(&mut p, ACK, "control", raw as u64);
        assert_eq!(ack(&p).control, Some(expected), "{raw}");
        assert_eq!(IsoControl::from_code(raw as u64), Some(expected));
    }
    for raw in [4u64, 10, 200, 253, 254, 255] {
        let mut p = filled_ack();
        code(&mut p, ACK, "control", raw);
        assert_eq!(ack(&p).control, None, "{raw}");
        assert_eq!(IsoControl::from_code(raw), None);
    }
}

#[test]
fn the_acknowledgement_limits_the_pgn_too() {
    let mut p = filled_ack();
    code(&mut p, ACK, "pgn", 262_144);
    let v = ack(&p);
    assert_eq!(v.pgn, None);
    assert_eq!(v.control, Some(IsoControl::Nak));
}

// ---- criterion 4

#[test]
fn the_address_claim_message() {
    let p = filled_claim();
    let v = claim(&p);
    assert_eq!(v.name, Some(u64::from_le_bytes(p[..8].try_into().unwrap())));
    assert_eq!(v.unique_number, Some(123_456));
    assert_eq!(v.manufacturer_code, Some(275));
    assert_eq!(v.ecu_instance, Some(5));
    assert_eq!(v.function_instance, Some(17));
    assert_eq!(v.device_function, Some(130));
    assert_eq!(v.device_class, Some(DeviceClass::Navigation));
    assert_eq!(v.system_instance, Some(2));
    assert_eq!(v.industry_group, Some(IndustryGroup::Marine));
    assert_eq!(v.arbitrary_address_capable, Some(true));
}

#[test]
fn the_name_is_the_eight_bytes_as_one_number() {
    let p = [0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08];
    assert_eq!(claim(&p).name, Some(0x0807_0605_0403_0201));
    assert_eq!(claim(&p[..7]).name, None);
    assert_eq!(claim(&[]).name, None);
    // A payload longer than the message keeps the first eight bytes.
    let mut long = p.to_vec();
    long.push(0xFF);
    assert_eq!(claim(&long).name, Some(0x0807_0605_0403_0201));
}

#[test]
fn every_device_class_has_a_name_and_the_others_have_none() {
    let all = [
        (0u64, DeviceClass::Reserved),
        (10, DeviceClass::SystemTools),
        (20, DeviceClass::SafetySystems),
        (25, DeviceClass::InternetworkDevice),
        (30, DeviceClass::ElectricalDistribution),
        (35, DeviceClass::ElectricalGeneration),
        (40, DeviceClass::SteeringAndControlSurfaces),
        (50, DeviceClass::Propulsion),
        (60, DeviceClass::Navigation),
        (70, DeviceClass::Communication),
        (75, DeviceClass::SensorCommunicationInterface),
        (80, DeviceClass::Instrumentation),
        (85, DeviceClass::ExternalEnvironment),
        (90, DeviceClass::InternalEnvironment),
        (100, DeviceClass::DeckCargoFishing),
        (110, DeviceClass::HumanInterface),
        (120, DeviceClass::Display),
        (125, DeviceClass::Entertainment),
    ];
    for (raw, expected) in all {
        let mut p = filled_claim();
        code(&mut p, CLAIM, "deviceClass", raw);
        assert_eq!(claim(&p).device_class, Some(expected), "{raw}");
        assert_eq!(DeviceClass::from_code(raw), Some(expected));
    }
    for raw in [1u64, 5, 15, 65, 126, 127] {
        let mut p = filled_claim();
        code(&mut p, CLAIM, "deviceClass", raw);
        assert_eq!(claim(&p).device_class, None, "{raw}");
        assert_eq!(DeviceClass::from_code(raw), None);
    }
}

#[test]
fn every_industry_group_has_a_name_and_the_others_have_none() {
    let all = [
        IndustryGroup::Global,
        IndustryGroup::Highway,
        IndustryGroup::Agriculture,
        IndustryGroup::Construction,
        IndustryGroup::Marine,
        IndustryGroup::Industrial,
    ];
    for (raw, expected) in all.into_iter().enumerate() {
        let mut p = filled_claim();
        code(&mut p, CLAIM, "industryGroup", raw as u64);
        assert_eq!(claim(&p).industry_group, Some(expected), "{raw}");
        assert_eq!(IndustryGroup::from_code(raw as u64), Some(expected));
    }
    for raw in 6..8 {
        let mut p = filled_claim();
        code(&mut p, CLAIM, "industryGroup", raw);
        assert_eq!(claim(&p).industry_group, None, "{raw}");
        assert_eq!(IndustryGroup::from_code(raw), None);
    }
}

#[test]
fn arbitrary_address_capable_is_a_bool() {
    for (raw, expected) in [(0u64, false), (1, true)] {
        let mut p = filled_claim();
        code(&mut p, CLAIM, "arbitraryAddressCapable", raw);
        assert_eq!(claim(&p).arbitrary_address_capable, Some(expected), "{raw}");
    }
    assert_eq!(claim(&[0; 7]).arbitrary_address_capable, None);
}

// ---- criterion 5

#[test]
fn the_heartbeat_message() {
    let v = heartbeat(&filled_heartbeat());
    assert!(near(v.data_transmit_offset.unwrap(), 1.5));
    assert_eq!(v.sequence_counter, Some(9));
    assert_eq!(v.controller1_state, Some(ControllerState::ErrorPassive));
    assert_eq!(v.controller2_state, Some(ControllerState::BusOff));
    assert_eq!(v.equipment_status, Some(EquipmentStatus::Fault));
}

#[test]
fn the_heartbeat_lookups_have_names_and_the_others_have_none() {
    let states = [
        ControllerState::ErrorActive,
        ControllerState::ErrorPassive,
        ControllerState::BusOff,
    ];
    for (raw, expected) in states.into_iter().enumerate() {
        let mut p = filled_heartbeat();
        code(&mut p, HEARTBEAT, "controller1State", raw as u64);
        code(&mut p, HEARTBEAT, "controller2State", raw as u64);
        let v = heartbeat(&p);
        assert_eq!(v.controller1_state, Some(expected), "{raw}");
        assert_eq!(v.controller2_state, Some(expected), "{raw}");
        assert_eq!(ControllerState::from_code(raw as u64), Some(expected));
    }
    assert_eq!(ControllerState::from_code(3), None);
    for (raw, expected) in [
        (0u64, EquipmentStatus::Operational),
        (1, EquipmentStatus::Fault),
    ] {
        let mut p = filled_heartbeat();
        code(&mut p, HEARTBEAT, "equipmentStatus", raw);
        assert_eq!(heartbeat(&p).equipment_status, Some(expected), "{raw}");
        assert_eq!(EquipmentStatus::from_code(raw), Some(expected));
    }
    let mut p = filled_heartbeat();
    code(&mut p, HEARTBEAT, "equipmentStatus", 2);
    assert_eq!(heartbeat(&p).equipment_status, None);
    assert_eq!(EquipmentStatus::from_code(2), None);
}

// ---- criterion 6

#[test]
fn the_product_information_message() {
    let v = product(&filled_product());
    assert!(near(v.nmea2000_version.unwrap(), 2.1));
    assert_eq!(v.product_code, Some(1234));
    assert_eq!(v.model_id.as_deref(), Some("Depth Sounder"));
    assert_eq!(v.software_version.as_deref(), Some("1.2.3"));
    assert_eq!(v.model_version.as_deref(), Some("B"));
    assert_eq!(v.model_serial.as_deref(), Some("SN 0042"));
    assert_eq!(v.certification_level, Some(CertificationLevel::B));
    assert_eq!(v.load_equivalency, Some(3));
}

#[test]
fn product_texts_lose_their_padding_only() {
    for (pad, expected) in [(0u8, "Model"), (0xFF, "Model"), (b'@', "Model")] {
        let mut p = filled_product();
        put_text(&mut p, "modelId", b"Model", pad);
        assert_eq!(product(&p).model_id.as_deref(), Some(expected), "{pad}");
    }
    // A space is a character.
    let mut p = filled_product();
    put_text(&mut p, "modelId", b"Model ", 0);
    assert_eq!(product(&p).model_id.as_deref(), Some("Model "));
    // Empty text is absent.
    for pad in [0u8, 0xFF, b'@'] {
        let mut p = filled_product();
        put_text(&mut p, "modelId", b"", pad);
        assert_eq!(product(&p).model_id, None, "{pad}");
    }
    // A text that fills the field is kept whole.
    let mut p = filled_product();
    put_text(&mut p, "modelSerialCode", &[b'A'; 32], 0);
    assert_eq!(product(&p).model_serial.as_deref(), Some(&*"A".repeat(32)));
}

#[test]
fn the_certification_levels_have_names_and_the_others_have_none() {
    for (raw, expected) in [(0u64, CertificationLevel::A), (1, CertificationLevel::B)] {
        let mut p = filled_product();
        code(&mut p, PRODUCT, "certificationLevel", raw);
        assert_eq!(product(&p).certification_level, Some(expected), "{raw}");
        assert_eq!(CertificationLevel::from_code(raw), Some(expected));
    }
    let mut p = filled_product();
    code(&mut p, PRODUCT, "certificationLevel", 2);
    assert_eq!(product(&p).certification_level, None);
    assert_eq!(CertificationLevel::from_code(2), None);
}

// ---- criterion 7

/// Whether the value of `id` in the decoded message is absent.
fn absent(t: &Typed, id: &str) -> bool {
    match t {
        Typed::IsoAcknowledgement(v) => match id {
            "control" => v.control.is_none(),
            "groupFunction" => v.group_function.is_none(),
            _ => v.pgn.is_none(),
        },
        Typed::AddressClaim(v) => match id {
            "uniqueNumber" => v.unique_number.is_none(),
            "manufacturerCode" => v.manufacturer_code.is_none(),
            "deviceFunction" => v.device_function.is_none(),
            "deviceClass" => v.device_class.is_none(),
            "systemInstance" => v.system_instance.is_none(),
            _ => v.industry_group.is_none(),
        },
        Typed::Heartbeat(v) => match id {
            "dataTransmitOffset" => v.data_transmit_offset.is_none(),
            "sequenceCounter" => v.sequence_counter.is_none(),
            "controller1State" => v.controller1_state.is_none(),
            "controller2State" => v.controller2_state.is_none(),
            _ => v.equipment_status.is_none(),
        },
        Typed::ProductInformation(v) => match id {
            "nmea2000Version" => v.nmea2000_version.is_none(),
            "productCode" => v.product_code.is_none(),
            "certificationLevel" => v.certification_level.is_none(),
            _ => v.load_equivalency.is_none(),
        },
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_special_value_is_absent_in_every_field() {
    let cases: [(u32, Vec<u8>, &[&str]); 4] = [
        (ACK, filled_ack(), &["control", "groupFunction"]),
        (
            CLAIM,
            filled_claim(),
            &[
                "uniqueNumber",
                "manufacturerCode",
                "deviceFunction",
                "deviceClass",
                "systemInstance",
                "industryGroup",
            ],
        ),
        (
            HEARTBEAT,
            filled_heartbeat(),
            &[
                "dataTransmitOffset",
                "sequenceCounter",
                "controller1State",
                "controller2State",
                "equipmentStatus",
            ],
        ),
        (
            PRODUCT,
            filled_product(),
            &[
                "nmea2000Version",
                "productCode",
                "certificationLevel",
                "loadEquivalency",
            ],
        ),
    ];
    let mut tried = 0;
    for (pgn, filled, ids) in cases {
        for id in ids {
            assert!(!absent(&typed(pgn, &filled).unwrap(), id), "{pgn} {id}");
            for what in ["unknown", "out of range", "reserved"] {
                let mut p = filled.clone();
                if !special(&mut p, pgn, id, what) {
                    continue;
                }
                tried += 1;
                assert!(absent(&typed(pgn, &p).unwrap(), id), "{pgn} {id} {what}");
            }
        }
    }
    assert!(tried >= 19, "only {tried} special values were tried");
}

#[test]
fn a_short_payload_has_only_what_it_holds() {
    // 126996: the version is bytes 0 and 1, the code bytes 2 and 3, each text 32 bytes after them.
    let p = filled_product();
    assert_eq!(product(&p[..1]).nmea2000_version, None);
    assert!(product(&p[..2]).nmea2000_version.is_some());
    assert_eq!(product(&p[..3]).product_code, None);
    assert!(product(&p[..4]).product_code.is_some());
    assert_eq!(product(&p[..35]).model_id, None);
    assert!(product(&p[..36]).model_id.is_some());
    assert_eq!(product(&p[..131]).model_serial, None);
    assert!(product(&p[..132]).model_serial.is_some());
    assert_eq!(product(&p[..132]).certification_level, None);
    assert!(product(&p[..133]).certification_level.is_some());
    assert_eq!(product(&p[..133]).load_equivalency, None);
    assert!(product(&p[..134]).load_equivalency.is_some());
    // 126993: the states are in byte 3.
    let p = filled_heartbeat();
    assert_eq!(heartbeat(&p[..3]).controller1_state, None);
    assert!(heartbeat(&p[..4]).controller1_state.is_some());
    assert_eq!(heartbeat(&[]).sequence_counter, None);
}

#[test]
fn nothing_panics_on_any_length_of_any_number() {
    for pgn in [REQUEST, ACK, CLAIM, HEARTBEAT, PRODUCT] {
        for len in 0..150 {
            for fill in [0x00u8, 0x55, 0xFF] {
                let _ = typed(pgn, &vec![fill; len]);
            }
        }
    }
}
