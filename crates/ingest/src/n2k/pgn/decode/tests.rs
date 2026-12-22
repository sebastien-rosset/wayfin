//! Tests for SPEC-0027. Payloads are built by hand from the vendored definitions.

use super::*;
use crate::n2k::pgn::{FieldKind, all_definitions, definitions, lookup};

/// Writes `value` into `bits` bits at `offset` of `payload`, bit 0 being the least significant bit of byte 0.
fn put(payload: &mut [u8], offset: usize, bits: usize, value: u64) {
    for i in 0..bits {
        let bit = (value >> i) & 1;
        let at = offset + i;
        if bit == 1 {
            payload[at / 8] |= 1 << (at % 8);
        } else {
            payload[at / 8] &= !(1 << (at % 8));
        }
    }
}

fn signed(value: i64, bits: usize) -> u64 {
    (value as u64)
        & if bits == 64 {
            u64::MAX
        } else {
            (1 << bits) - 1
        }
}

fn field<'a, 'b>(d: &'b Decoded<'a>, id: &str) -> &'b DecodedField<'a> {
    d.fields
        .iter()
        .find(|f| f.info.id == id)
        .unwrap_or_else(|| panic!("no field {id}"))
}

fn number(d: &Decoded<'_>, id: &str) -> f64 {
    match field(d, id).value {
        Value::Number(n) => n,
        ref other => panic!("{id} is {other:?}"),
    }
}

// ---- read_bits (criterion 6)

const PATTERN: [u8; 16] = [
    0xA5, 0x3C, 0xF0, 0x0F, 0x81, 0x7E, 0xFF, 0x00, 0x12, 0x34, 0x56, 0x78, 0x9A, 0xBC, 0xDE, 0xF1,
];

fn reference(payload: &[u8], offset: usize, length: usize, signed: bool) -> i128 {
    let mut value: i128 = 0;
    for i in 0..length {
        let at = offset + i;
        let bit = (payload[at / 8] >> (at % 8)) & 1;
        value |= (bit as i128) << i;
    }
    if signed && (value >> (length - 1)) & 1 == 1 {
        value -= 1i128 << length;
    }
    value
}

#[test]
fn read_bits_matches_a_bit_by_bit_reference_at_every_offset_and_length() {
    for offset in 0..40 {
        for length in 1..=64usize {
            for signed in [false, true] {
                assert_eq!(
                    read_bits(&PATTERN, offset, length, signed),
                    Some(reference(&PATTERN, offset, length, signed)),
                    "offset {offset} length {length} signed {signed}"
                );
            }
        }
    }
}

#[test]
fn read_bits_reads_up_to_the_last_bit_and_not_past_it() {
    assert!(read_bits(&PATTERN, 120, 8, false).is_some());
    assert!(read_bits(&PATTERN, 121, 8, false).is_none());
    assert!(read_bits(&PATTERN, 128, 1, false).is_none());
    assert!(read_bits(&[], 0, 1, false).is_none());
    assert!(read_bits(&PATTERN, 1000, 8, false).is_none());
}

#[test]
fn read_bits_refuses_a_length_of_zero_or_over_64() {
    assert!(read_bits(&PATTERN, 0, 0, false).is_none());
    assert!(read_bits(&PATTERN, 0, 65, false).is_none());
    assert!(read_bits(&PATTERN, usize::MAX, 8, false).is_none());
}

#[test]
fn read_bits_gives_the_widest_unsigned_and_signed_values() {
    assert_eq!(read_bits(&[0xFF; 8], 0, 64, false), Some(u64::MAX as i128));
    assert_eq!(read_bits(&[0xFF; 8], 0, 64, true), Some(-1));
    assert_eq!(read_bits(&[0x00, 0x80], 0, 16, true), Some(-32768));
}

// ---- the table (criteria 1 to 5)

#[test]
fn the_table_has_the_definitions_the_generator_reported() {
    let all = all_definitions();
    assert_eq!(all.len(), 536);
    let mut numbers: Vec<u32> = all.iter().map(|d| d.pgn).collect();
    numbers.dedup();
    assert_eq!(numbers.len(), 299);
    assert_eq!(all.iter().map(|d| d.fields.len()).sum::<usize>(), 4212);
}

#[test]
fn definitions_are_sorted_and_each_has_a_catalogue_row_of_the_same_id() {
    let all = all_definitions();
    assert!(all.windows(2).all(|w| w[0].pgn <= w[1].pgn));
    for d in all {
        assert!(
            lookup(d.pgn).iter().any(|row| row.id == d.id),
            "{} {}",
            d.pgn,
            d.id
        );
    }
}

#[test]
fn a_number_without_a_fixed_layout_has_no_definition() {
    assert!(definitions(1).is_empty());
    assert!(definitions(0x3FFFF).is_empty());
    // 126998 configuration information has variable-length strings (#160).
    assert!(definitions(126998).is_empty());
}

#[test]
fn position_rapid_update_has_two_signed_32_bit_fields_in_degrees() {
    let defs = definitions(129025);
    assert_eq!(defs.len(), 1);
    let d = &defs[0];
    assert_eq!(d.id, "positionRapidUpdate");
    assert_eq!(d.repeat, None);
    let lat = &d.fields[0];
    assert_eq!(
        (lat.id, lat.kind, lat.bit_offset, lat.bit_length),
        ("latitude", FieldKind::Number, 0, 32)
    );
    assert!(lat.signed);
    assert_eq!(lat.resolution, 1e-7);
    assert_eq!(lat.unit, "deg");
    assert_eq!(lat.unknown, Some(0x7FFF_FFFF));
    assert_eq!(lat.out_of_range, Some(0x7FFF_FFFE));
    assert_eq!(lat.reserved, Some(0x7FFF_FFFD));
    let lon = &d.fields[1];
    assert_eq!(
        (lon.id, lon.bit_offset, lon.bit_length),
        ("longitude", 32, 32)
    );
}

#[test]
fn only_the_acknowledge_group_function_has_a_fixed_layout() {
    // The request, command, read and write group functions have key/value fields (#160).
    let defs = definitions(126208);
    assert_eq!(defs.len(), 1);
    assert_eq!(defs[0].id, "nmeaAcknowledgeGroupFunction");
    assert_eq!(defs[0].fields[0].match_value, Some(2));
}

#[test]
fn a_repeating_set_is_the_last_fields_and_a_count_field_comes_before_it() {
    let mut repeating = 0;
    for d in all_definitions() {
        if let Some(r) = d.repeat {
            repeating += 1;
            assert!(r.start_field >= 1 && r.size >= 1, "{}", d.id);
            assert_eq!(
                r.start_field as usize - 1 + r.size as usize,
                d.fields.len(),
                "{}",
                d.id
            );
            if let Some(count) = r.count_field {
                assert!(count < r.start_field, "{}", d.id);
            }
        }
    }
    assert_eq!(repeating, 21);
}

#[test]
fn fields_follow_each_other_without_a_gap_or_an_overlap() {
    for d in all_definitions() {
        let mut next = 0;
        for f in d.fields {
            assert_eq!(f.bit_offset, next, "{} {}", d.id, f.id);
            assert!(f.bit_length > 0, "{} {}", d.id, f.id);
            next += f.bit_length;
        }
    }
}

// ---- decoding (criteria 7 to 12 and 15)

#[test]
fn position_rapid_update_decodes_to_radians() {
    let mut p = [0u8; 8];
    put(&mut p, 0, 32, signed((37.6f64 / 1e-7).round() as i64, 32));
    put(
        &mut p,
        32,
        32,
        signed((-122.5f64 / 1e-7).round() as i64, 32),
    );
    let d = decode(129025, &p).expect("decodes");
    assert_eq!(d.definition.id, "positionRapidUpdate");
    assert_eq!(field(&d, "latitude").unit, "rad");
    assert!((number(&d, "latitude") - 37.6f64.to_radians()).abs() < 1e-9);
    assert!((number(&d, "longitude") - (-122.5f64).to_radians()).abs() < 1e-9);
}

#[test]
fn a_heading_decodes_and_an_unknown_deviation_stays_unknown() {
    let mut p = [0u8; 8];
    put(&mut p, 0, 8, 7); // sid
    put(&mut p, 8, 16, 10_000); // heading 1.0 rad
    put(&mut p, 24, 16, 0x7FFF); // deviation: unknown (signed 16 bits)
    put(&mut p, 40, 16, signed(-500, 16)); // variation -0.05 rad
    put(&mut p, 56, 2, 1); // reference
    let d = decode(127250, &p).unwrap();
    assert_eq!(number(&d, "sid"), 7.0);
    assert!((number(&d, "heading") - 1.0).abs() < 1e-12);
    assert_eq!(field(&d, "deviation").value, Value::Unknown);
    assert!((number(&d, "variation") + 0.05).abs() < 1e-12);
    assert_eq!(field(&d, "reference").value, Value::Code(1));
}

#[test]
fn out_of_range_and_reserved_raw_values_are_kept_apart_from_numbers() {
    for (raw, expected) in [
        (0xFFFF, Value::Unknown),
        (0xFFFE, Value::OutOfRange),
        (0xFFFD, Value::Reserved),
    ] {
        let mut p = [0u8; 8];
        put(&mut p, 8, 16, raw);
        let d = decode(127250, &p).unwrap();
        assert_eq!(field(&d, "heading").value, expected, "raw {raw:#x}");
    }
    let mut p = [0u8; 8];
    put(&mut p, 8, 16, 0xFFFC);
    assert!(matches!(
        field(&decode(127250, &p).unwrap(), "heading").value,
        Value::Number(_)
    ));
}

#[test]
fn reserved_and_spare_fields_are_not_values() {
    let d = decode(127250, &[0u8; 8]).unwrap();
    assert!(
        d.fields
            .iter()
            .all(|f| !matches!(f.info.kind, FieldKind::Reserved | FieldKind::Spare))
    );
    assert!(d.fields.iter().all(|f| f.info.id != "reserved"));
}

#[test]
fn water_depth_and_wind_speed_use_their_resolutions() {
    let mut depth = [0u8; 8];
    put(&mut depth, 8, 32, 1234); // 12.34 m
    put(&mut depth, 40, 16, signed(-250, 16)); // -0.25 m
    put(&mut depth, 56, 8, 5); // range 50 m
    let d = decode(128267, &depth).unwrap();
    assert!((number(&d, "depth") - 12.34).abs() < 1e-9);
    assert!((number(&d, "offset") + 0.25).abs() < 1e-9);
    assert_eq!(number(&d, "range"), 50.0);
    assert_eq!(field(&d, "depth").unit, "m");

    let mut wind = [0u8; 8];
    put(&mut wind, 8, 16, 515); // 5.15 m/s
    put(&mut wind, 24, 16, 12_345); // 1.2345 rad
    put(&mut wind, 40, 3, 2);
    let d = decode(130306, &wind).unwrap();
    assert!((number(&d, "windSpeed") - 5.15).abs() < 1e-9);
    assert!((number(&d, "windAngle") - 1.2345).abs() < 1e-9);
    assert_eq!(field(&d, "reference").value, Value::Code(2));
}

#[test]
fn a_one_bit_field_is_never_unknown() {
    let d = decode(60928, &[0xFF; 8]).unwrap();
    assert_eq!(field(&d, "arbitraryAddressCapable").value, Value::Code(1));
}

#[test]
fn an_address_claim_reads_fields_that_straddle_bytes() {
    let mut p = [0u8; 8];
    put(&mut p, 0, 21, 1_234_567);
    put(&mut p, 21, 11, 275); // manufacturer code
    put(&mut p, 32, 3, 5);
    put(&mut p, 35, 5, 17);
    put(&mut p, 40, 8, 130); // device function (an indirect lookup, kept as its number)
    put(&mut p, 49, 7, 25);
    put(&mut p, 56, 4, 3);
    put(&mut p, 60, 3, 4);
    put(&mut p, 63, 1, 1);
    let d = decode(60928, &p).unwrap();
    assert_eq!(number(&d, "uniqueNumber"), 1_234_567.0);
    assert_eq!(field(&d, "manufacturerCode").value, Value::Code(275));
    assert_eq!(number(&d, "deviceInstanceLower"), 5.0);
    assert_eq!(number(&d, "deviceInstanceUpper"), 17.0);
    assert_eq!(field(&d, "deviceFunction").value, Value::Code(130));
    assert_eq!(field(&d, "deviceClass").value, Value::Code(25));
    assert_eq!(number(&d, "systemInstance"), 3.0);
    assert_eq!(field(&d, "industryGroup").value, Value::Code(4));
}

#[test]
fn system_time_has_a_date_in_days_and_a_time_in_seconds() {
    let mut p = [0u8; 8];
    put(&mut p, 0, 8, 1);
    put(&mut p, 8, 4, 0);
    put(&mut p, 16, 16, 20_000);
    put(&mut p, 32, 32, 432_000_000); // 43,200 s
    let d = decode(126992, &p).unwrap();
    assert_eq!(number(&d, "date"), 20_000.0);
    assert_eq!(field(&d, "date").unit, "d");
    assert!((number(&d, "time") - 43_200.0).abs() < 1e-6);
    assert_eq!(field(&d, "time").unit, "s");
    assert_eq!(field(&d, "source").value, Value::Code(0));
}

#[test]
fn a_string_loses_its_padding_and_keeps_its_text() {
    let mut p = vec![0xFFu8; 134];
    p[0] = 0x10;
    p[1] = 0x0B; // version 2.832 (0x0B10)
    p[4..4 + 7].copy_from_slice(b"Model X");
    p[4 + 7] = b'@';
    p[4 + 8] = 0;
    let d = decode(126996, &p).unwrap();
    assert_eq!(
        field(&d, "modelId").value,
        Value::Text("Model X".to_string())
    );
    assert_eq!(
        field(&d, "softwareVersionCode").value,
        Value::Text(String::new())
    );
}

#[test]
fn the_group_function_code_picks_the_definition_and_others_do_not_decode() {
    let mut p = [0u8; 11];
    p[0] = 2;
    assert_eq!(
        decode(126208, &p).unwrap().definition.id,
        "nmeaAcknowledgeGroupFunction"
    );
    for code in [0, 1, 3, 7, 255] {
        p[0] = code;
        assert!(decode(126208, &p).is_none(), "code {code}");
    }
}

#[test]
fn a_number_without_a_definition_does_not_decode() {
    assert!(decode(1, &[0u8; 8]).is_none());
    assert!(decode(126998, &[0u8; 20]).is_none());
}

#[test]
fn a_short_payload_decodes_as_far_as_it_goes() {
    let mut p = [0u8; 4];
    put(&mut p, 8, 16, 10_000);
    let d = decode(127250, &p).unwrap();
    assert!((number(&d, "heading") - 1.0).abs() < 1e-12);
    assert_eq!(field(&d, "deviation").value, Value::Unknown);
    assert_eq!(field(&d, "variation").value, Value::Unknown);
    assert_eq!(field(&d, "reference").value, Value::Unknown);
    assert_eq!(decode(127250, &[]).unwrap().fields.len(), 5);
}

#[test]
fn a_field_cut_in_two_by_the_end_of_the_payload_is_unknown() {
    let mut p = [0u8; 4];
    put(&mut p, 24, 8, 0x12);
    let d = decode(127250, &p).unwrap();
    assert_eq!(field(&d, "deviation").value, Value::Unknown);
}

#[test]
fn a_longer_payload_has_its_extra_bytes_ignored() {
    let mut p = [0xEEu8; 20];
    put(&mut p, 8, 16, 10_000);
    let d = decode(127250, &p).unwrap();
    assert!((number(&d, "heading") - 1.0).abs() < 1e-12);
    assert_eq!(d.fields.len(), 5);
}

#[test]
fn a_match_field_missing_from_the_payload_does_not_match() {
    assert!(decode(126208, &[]).is_none());
}

// ---- repeating sets (criterion 11)

#[test]
fn a_set_without_a_count_repeats_as_often_as_it_fits() {
    // 126464: a function code, then 24-bit PGNs.
    let mut p = vec![0u8; 1 + 3 * 3 + 2];
    for (i, pgn) in [127250u64, 129025, 130306].into_iter().enumerate() {
        put(&mut p, 8 + 24 * i, 24, pgn);
    }
    let d = decode(126464, &p).unwrap();
    let pgns: Vec<(usize, &Value)> = d
        .fields
        .iter()
        .filter(|f| f.info.id == "pgn")
        .map(|f| (f.repetition, &f.value))
        .collect();
    assert_eq!(
        pgns,
        [
            (0, &Value::Code(127250)),
            (1, &Value::Code(129025)),
            (2, &Value::Code(130306))
        ]
    );
    assert_eq!(field(&d, "functionCode").repetition, 0);
}

#[test]
fn a_set_with_a_count_repeats_that_many_times() {
    // 126208 acknowledge: the count is "numberOfParameters"; each parameter is 4 bits.
    let mut p = vec![0u8; 8];
    p[0] = 2;
    put(&mut p, 40, 8, 3);
    put(&mut p, 48, 4, 1);
    put(&mut p, 52, 4, 2);
    put(&mut p, 56, 4, 3);
    put(&mut p, 60, 4, 4); // a fourth parameter the count does not ask for
    let d = decode(126208, &p).unwrap();
    let values: Vec<&Value> = d
        .fields
        .iter()
        .filter(|f| f.info.id == "parameter")
        .map(|f| &f.value)
        .collect();
    assert_eq!(values, [&Value::Code(1), &Value::Code(2), &Value::Code(3)]);
}

#[test]
fn a_count_larger_than_the_payload_holds_stops_at_the_payload() {
    let mut p = vec![0u8; 8];
    p[0] = 2;
    put(&mut p, 40, 8, 200);
    let d = decode(126208, &p).unwrap();
    assert_eq!(
        d.fields.iter().filter(|f| f.info.id == "parameter").count(),
        4
    );
}

#[test]
fn an_unknown_count_means_as_many_as_fit() {
    let mut p = vec![0u8; 8];
    p[0] = 2;
    put(&mut p, 40, 8, 255);
    let d = decode(126208, &p).unwrap();
    assert_eq!(
        d.fields.iter().filter(|f| f.info.id == "parameter").count(),
        4
    );
}

#[test]
fn repetitions_never_pass_the_cap() {
    // 4-bit parameters: 223 bytes hold 446, so the cap is what limits a payload of that size.
    let mut p = vec![0u8; 223];
    p[0] = 2;
    put(&mut p, 40, 8, 255);
    let d = decode(126208, &p).unwrap();
    assert_eq!(
        d.fields.iter().filter(|f| f.info.id == "parameter").count(),
        MAX_REPEATS
    );
}

#[test]
fn the_cap_is_255() {
    assert_eq!(MAX_REPEATS, 255);
}

// ---- units (criterion 9)

#[test]
fn units_convert_to_si() {
    let cases: [(&str, f64, &str); 9] = [
        ("deg", core::f64::consts::PI / 180.0, "rad"),
        ("semi-circle", core::f64::consts::PI, "rad"),
        ("semi-circle/s", core::f64::consts::PI, "rad/s"),
        ("%", 0.01, "ratio"),
        ("L", 0.001, "m3"),
        ("L/h", 0.001 / 3600.0, "m3/s"),
        ("km/h", 1.0 / 3.6, "m/s"),
        ("kWh", 3_600_000.0, "J"),
        ("rpm", core::f64::consts::PI / 30.0, "rad/s"),
    ];
    for (unit, factor, si) in cases {
        let (f, name) = to_si(unit).unwrap_or_else(|| panic!("{unit}"));
        assert!((f - factor).abs() <= factor * 1e-12, "{unit}");
        assert_eq!(name, si, "{unit}");
    }
    assert_eq!(to_si("Ah"), Some((3600.0, "C")));
}

#[test]
fn si_units_map_to_themselves() {
    for unit in [
        "m", "s", "rad", "rad/s", "V", "A", "K", "Pa", "m/s", "W", "Hz", "T", "dB", "VA", "VAR",
        "Cos Phi", "ppm", "ppt", "m/m", "s/s", "sqrt(m)", "d",
    ] {
        assert_eq!(to_si(unit), Some((1.0, unit)), "{unit}");
    }
}

#[test]
fn an_unknown_unit_is_not_converted() {
    assert_eq!(to_si("furlong"), None);
    assert_eq!(to_si(""), None);
}

#[test]
fn every_unit_the_table_uses_is_known_to_to_si() {
    for d in all_definitions() {
        for f in d.fields {
            if !f.unit.is_empty() {
                assert!(
                    to_si(f.unit).is_some(),
                    "{} {} has unit {:?}",
                    d.id,
                    f.id,
                    f.unit
                );
            }
        }
    }
}

// ---- safety (criterion 13)

#[test]
fn decode_does_not_panic_on_any_number_with_odd_payloads() {
    let payloads: Vec<Vec<u8>> = (0..=40usize)
        .flat_map(|len| [0x00u8, 0xFF, 0xA5].map(|b| vec![b; len]))
        .collect();
    for d in all_definitions() {
        for p in &payloads {
            if let Some(decoded) = decode(d.pgn, p) {
                assert!(decoded.fields.len() <= d.fields.len() * (MAX_REPEATS + 1));
            }
        }
    }
    for pgn in [0u32, 1, 126208, 0x3FFFF, u32::MAX] {
        for p in &payloads {
            let _ = decode(pgn, p);
        }
    }
}

// ---- one field at a time, with fields made for the test

const BASE: FieldInfo = FieldInfo {
    id: "x",
    name: "X",
    kind: FieldKind::Number,
    bit_offset: 0,
    bit_length: 16,
    signed: false,
    resolution: 1.0,
    offset: 0.0,
    unit: "",
    match_value: None,
    unknown: None,
    out_of_range: None,
    reserved: None,
};

fn one<'a>(info: &'static FieldInfo, payload: &'a [u8]) -> (Value<'a>, &'static str) {
    value_of(info, payload, 0)
}

#[test]
fn a_number_is_scaled_and_offset() {
    static F: FieldInfo = FieldInfo {
        resolution: 0.5,
        offset: 10.0,
        ..BASE
    };
    assert_eq!(one(&F, &[4, 0]).0, Value::Number(12.0));
}

#[test]
fn a_signed_number_may_be_negative() {
    static F: FieldInfo = FieldInfo {
        signed: true,
        resolution: 0.25,
        ..BASE
    };
    assert_eq!(one(&F, &[0xFC, 0xFF]).0, Value::Number(-1.0));
}

#[test]
fn a_quantity_of_52_bits_is_a_number_and_of_53_bits_a_code() {
    static NARROW: FieldInfo = FieldInfo {
        bit_length: 52,
        ..BASE
    };
    static WIDE: FieldInfo = FieldInfo {
        bit_length: 53,
        ..BASE
    };
    assert_eq!(
        one(&NARROW, &[0xFF; 8]).0,
        Value::Number(((1u64 << 52) - 1) as f64)
    );
    assert_eq!(one(&WIDE, &[0xFF; 8]).0, Value::Code((1u64 << 53) - 1));
}

#[test]
fn a_64_bit_number_keeps_its_bits_as_a_code() {
    static F: FieldInfo = FieldInfo {
        bit_length: 64,
        signed: true,
        ..BASE
    };
    assert_eq!(one(&F, &[0xFF; 8]).0, Value::Code(u64::MAX));
}

#[test]
fn a_32_bit_float_is_read_as_an_ieee_float() {
    static F: FieldInfo = FieldInfo {
        kind: FieldKind::Float,
        bit_length: 32,
        resolution: 2.0,
        offset: 1.0,
        unit: "rad",
        ..BASE
    };
    let bits = 1.5f32.to_bits().to_le_bytes();
    assert_eq!(one(&F, &bits), (Value::Number(4.0), "rad"));
}

#[test]
fn a_64_bit_float_is_read_as_an_ieee_float() {
    static F: FieldInfo = FieldInfo {
        kind: FieldKind::Float,
        bit_length: 64,
        ..BASE
    };
    assert_eq!(
        one(&F, &(-2.25f64).to_bits().to_le_bytes()).0,
        Value::Number(-2.25)
    );
}

#[test]
fn a_float_of_another_width_is_unknown() {
    static F: FieldInfo = FieldInfo {
        kind: FieldKind::Float,
        bit_length: 24,
        ..BASE
    };
    assert_eq!(one(&F, &[0, 0, 0]).0, Value::Unknown);
}

#[test]
fn a_float_that_is_not_finite_is_out_of_range() {
    static F: FieldInfo = FieldInfo {
        kind: FieldKind::Float,
        bit_length: 32,
        ..BASE
    };
    assert_eq!(
        one(&F, &f32::INFINITY.to_bits().to_le_bytes()).0,
        Value::OutOfRange
    );
    assert_eq!(
        one(&F, &f32::NAN.to_bits().to_le_bytes()).0,
        Value::OutOfRange
    );
    static G: FieldInfo = FieldInfo {
        kind: FieldKind::Float,
        bit_length: 32,
        resolution: 1e300,
        ..BASE
    };
    assert_eq!(
        one(&G, &1e30f32.to_bits().to_le_bytes()).0,
        Value::OutOfRange
    );
}

#[test]
fn a_float_past_the_end_of_the_payload_is_unknown() {
    static F: FieldInfo = FieldInfo {
        kind: FieldKind::Float,
        bit_length: 32,
        ..BASE
    };
    assert_eq!(one(&F, &[0, 0, 0]).0, Value::Unknown);
}

#[test]
fn aligned_bytes_are_kept_and_unaligned_bits_become_a_code() {
    static ALIGNED: FieldInfo = FieldInfo {
        kind: FieldKind::Binary,
        bit_offset: 8,
        bit_length: 16,
        ..BASE
    };
    assert_eq!(one(&ALIGNED, &[1, 2, 3, 4]).0, Value::Bytes(&[2, 3]));
    static SHIFTED: FieldInfo = FieldInfo {
        kind: FieldKind::Binary,
        bit_offset: 4,
        bit_length: 16,
        ..BASE
    };
    assert_eq!(one(&SHIFTED, &[0x21, 0x43, 0x65]).0, Value::Code(0x5432));
    static SHORT: FieldInfo = FieldInfo {
        kind: FieldKind::Binary,
        bit_offset: 0,
        bit_length: 12,
        ..BASE
    };
    assert_eq!(one(&SHORT, &[0xFF, 0x0F]).0, Value::Code(0xFFF));
}

#[test]
fn bytes_past_the_end_are_unknown() {
    static F: FieldInfo = FieldInfo {
        kind: FieldKind::Binary,
        bit_offset: 8,
        bit_length: 32,
        ..BASE
    };
    assert_eq!(one(&F, &[1, 2, 3, 4]).0, Value::Unknown);
    static G: FieldInfo = FieldInfo {
        kind: FieldKind::StringFix,
        bit_offset: 0,
        bit_length: 32,
        ..BASE
    };
    assert_eq!(one(&G, b"ab").0, Value::Unknown);
}

#[test]
fn an_iso_name_is_eight_bytes() {
    static F: FieldInfo = FieldInfo {
        kind: FieldKind::IsoName,
        bit_length: 64,
        ..BASE
    };
    assert_eq!(
        one(&F, &[1, 2, 3, 4, 5, 6, 7, 8]).0,
        Value::Bytes(&[1, 2, 3, 4, 5, 6, 7, 8])
    );
}

#[test]
fn a_string_that_is_not_byte_aligned_is_a_code_not_text() {
    static F: FieldInfo = FieldInfo {
        kind: FieldKind::StringFix,
        bit_offset: 4,
        bit_length: 8,
        ..BASE
    };
    assert_eq!(one(&F, &[0xA0, 0x0B]).0, Value::Code(0xBA));
}

#[test]
fn text_loses_only_the_padding_at_its_end() {
    assert_eq!(text(b"AB"), "AB");
    assert_eq!(text(b"A B@@"), "A B");
    assert_eq!(text(b"A\xFF\xFF"), "A");
    assert_eq!(text(b"A\0\0"), "A");
    assert_eq!(text(b"@@\0\xFF"), "");
    assert_eq!(text(b"@A"), "@A");
    assert_eq!(text(b""), "");
    assert_eq!(text(&[b'A', 0xC3]), "A\u{fffd}");
}

#[test]
fn special_values_are_checked_in_the_order_unknown_range_reserved() {
    static F: FieldInfo = FieldInfo {
        unknown: Some(255),
        out_of_range: Some(254),
        reserved: Some(253),
        bit_length: 8,
        ..BASE
    };
    assert_eq!(one(&F, &[255]).0, Value::Unknown);
    assert_eq!(one(&F, &[254]).0, Value::OutOfRange);
    assert_eq!(one(&F, &[253]).0, Value::Reserved);
    assert_eq!(one(&F, &[252]).0, Value::Number(252.0));
    static ONLY_RANGE: FieldInfo = FieldInfo {
        out_of_range: Some(254),
        bit_length: 8,
        ..BASE
    };
    assert_eq!(one(&ONLY_RANGE, &[255]).0, Value::Number(255.0));
    static ONLY_RESERVED: FieldInfo = FieldInfo {
        reserved: Some(253),
        bit_length: 8,
        ..BASE
    };
    assert_eq!(one(&ONLY_RESERVED, &[254]).0, Value::Number(254.0));
}

#[test]
fn a_special_value_of_a_signed_field_is_compared_signed() {
    static F: FieldInfo = FieldInfo {
        signed: true,
        unknown: Some(0x7FFF),
        out_of_range: Some(-2),
        ..BASE
    };
    assert_eq!(one(&F, &[0xFF, 0x7F]).0, Value::Unknown);
    assert_eq!(one(&F, &[0xFE, 0xFF]).0, Value::OutOfRange);
}

#[test]
fn the_codes_are_not_quantities() {
    for kind in [
        FieldKind::Lookup,
        FieldKind::IndirectLookup,
        FieldKind::BitLookup,
        FieldKind::Mmsi,
        FieldKind::Pgn,
        FieldKind::Address,
        FieldKind::Decimal,
    ] {
        let info: &'static FieldInfo = Box::leak(Box::new(FieldInfo {
            kind,
            resolution: 10.0,
            ..BASE
        }));
        assert_eq!(one(info, &[3, 0]).0, Value::Code(3), "{kind:?}");
    }
}

#[test]
fn the_quantities_are_numbers() {
    for kind in [
        FieldKind::Number,
        FieldKind::Duration,
        FieldKind::Time,
        FieldKind::Date,
    ] {
        let info: &'static FieldInfo = Box::leak(Box::new(FieldInfo {
            kind,
            resolution: 10.0,
            ..BASE
        }));
        assert_eq!(one(info, &[3, 0]).0, Value::Number(30.0), "{kind:?}");
    }
}

#[test]
fn a_known_unit_converts_and_an_unknown_one_stays() {
    static KNOWN: FieldInfo = FieldInfo {
        unit: "km/h",
        ..BASE
    };
    let (value, unit) = one(&KNOWN, &[36, 0]);
    assert_eq!(unit, "m/s");
    assert!(matches!(value, Value::Number(n) if (n - 10.0).abs() < 1e-12));
    static UNKNOWN: FieldInfo = FieldInfo {
        unit: "furlong",
        ..BASE
    };
    assert_eq!(one(&UNKNOWN, &[36, 0]), (Value::Number(36.0), "furlong"));
    static CODE: FieldInfo = FieldInfo {
        kind: FieldKind::Lookup,
        unit: "km/h",
        ..BASE
    };
    assert_eq!(one(&CODE, &[36, 0]), (Value::Code(36), "km/h"));
}

#[test]
fn a_field_in_a_later_repetition_is_read_further_on() {
    static F: FieldInfo = FieldInfo {
        bit_length: 8,
        ..BASE
    };
    assert_eq!(value_of(&F, &[1, 2, 3], 16).0, Value::Number(3.0));
    assert_eq!(value_of(&F, &[1, 2, 3], 24).0, Value::Unknown);
}

#[test]
fn a_wide_field_with_a_resolution_is_a_quantity_and_one_counted_in_ones_is_a_code() {
    static SCALED: FieldInfo = FieldInfo {
        bit_length: 64,
        signed: true,
        resolution: 1e-16,
        ..BASE
    };
    let raw = (37.6f64 / 1e-16).round() as i64;
    let Value::Number(n) = one(&SCALED, &raw.to_le_bytes()).0 else {
        panic!()
    };
    assert!((n - 37.6).abs() < 1e-12);
    static COUNTED: FieldInfo = FieldInfo {
        bit_length: 64,
        ..BASE
    };
    assert_eq!(one(&COUNTED, &raw.to_le_bytes()).0, Value::Code(raw as u64));
}

#[test]
fn gnss_position_data_decodes_its_64_bit_position() {
    let mut p = vec![0u8; 43];
    put(&mut p, 0, 8, 3); // sid
    put(&mut p, 8, 16, 20_000); // date
    put(&mut p, 24, 32, 432_000_000); // time
    let lat = (37.6f64 / 1e-16).round() as i64;
    let lon = (-122.5f64 / 1e-16).round() as i64;
    p[7..15].copy_from_slice(&lat.to_le_bytes());
    p[15..23].copy_from_slice(&lon.to_le_bytes());
    let d = decode(129029, &p).unwrap();
    assert!((number(&d, "latitude") - 37.6f64.to_radians()).abs() < 1e-12);
    assert!((number(&d, "longitude") + 122.5f64.to_radians()).abs() < 1e-12);
}
