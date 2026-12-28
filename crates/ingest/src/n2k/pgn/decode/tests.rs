//! Tests for SPEC-0027. Payloads are built by hand from the vendored definitions.

use super::*;
use crate::n2k::pgn::{FieldKind, Repeat, all_definitions, definitions, lookup};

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
    assert_eq!(all.len(), 690);
    let mut numbers: Vec<u32> = all.iter().map(|d| d.pgn).collect();
    numbers.dedup();
    assert_eq!(numbers.len(), 386);
    assert_eq!(all.iter().map(|d| d.fields.len()).sum::<usize>(), 5612);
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
    assert_eq!(definitions(126208).len(), 7);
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
    // The request, command, read and write group functions name fields of another PGN (SPEC-0093).
    let fixed: Vec<_> = definitions(126208)
        .iter()
        .filter(|d| !d.is_variable())
        .collect();
    assert_eq!(fixed.len(), 1);
    assert_eq!(fixed[0].id, "nmeaAcknowledgeGroupFunction");
    assert_eq!(fixed[0].fields[0].match_value, Some(2));
}

#[test]
fn a_repeating_set_is_the_last_fields_or_counted_and_followed_by_fields() {
    let mut repeating = 0;
    for d in all_definitions() {
        if let Some(r) = d.repeat {
            repeating += 1;
            assert!(r.start_field >= 1 && r.size >= 1, "{}", d.id);
            let end = r.start_field as usize - 1 + r.size as usize;
            // Fields after a set are only found by a count and a walk (SPEC-0091 criterion 9).
            assert!(
                end == d.fields.len()
                    || end < d.fields.len() && r.count_field.is_some() && d.is_variable(),
                "{}",
                d.id
            );
            if let Some(count) = r.count_field {
                assert!(count < r.start_field, "{}", d.id);
            }
        }
    }
    assert_eq!(repeating, 55);
}

#[test]
fn fields_follow_each_other_without_a_gap_or_an_overlap() {
    for d in all_definitions() {
        let mut next = 0;
        for (at, f) in d.fields.iter().enumerate() {
            // So do they up to the first field after those of a proprietary PGN (SPEC-0093).
            if at > 0
                && d.fields[at - 1].id == "manufacturerCode"
                && d.id.ends_with("GroupFunction")
            {
                break;
            }
            // The offsets of a variable definition mean something up to the first field that has no
            // width of its own (SPEC-0042 criterion 1, SPEC-0091).
            if has_no_width(f) {
                assert_eq!(f.bit_offset, next, "{} {}", d.id, f.id);
                assert_eq!(f.bit_length, 0, "{} {}", d.id, f.id);
                break;
            }
            assert_eq!(f.bit_offset, next, "{} {}", d.id, f.id);
            assert!(f.bit_length > 0, "{} {}", d.id, f.id);
            next += f.bit_length;
        }
    }
}

#[test]
fn a_definition_is_variable_when_a_field_has_no_width_and_the_fields_after_it_have_no_offset() {
    let variable: Vec<_> = all_definitions()
        .iter()
        .filter(|d| d.is_variable())
        .collect();
    assert_eq!(variable.len(), 96);
    for d in &variable {
        let first = d
            .fields
            .iter()
            .position(has_no_width)
            .expect("a field of variable length");
        for f in &d.fields[first + 1..] {
            assert_eq!(f.bit_offset, 0, "{} {}", d.id, f.id);
        }
    }
    assert!(
        all_definitions()
            .iter()
            .filter(|d| !d.is_variable())
            .all(|d| d.fields.iter().all(|f| f.bit_length > 0))
    );
}

/// Whether the length of a field is only in the payload.
fn has_no_width(f: &FieldInfo) -> bool {
    matches!(
        f.kind,
        FieldKind::StringLau | FieldKind::StringLz | FieldKind::DynamicValue | FieldKind::Variable
    ) || (f.kind == FieldKind::Binary && f.bit_length == 0)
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
    for code in [7, 255] {
        p[0] = code;
        assert!(decode(126208, &p).is_none(), "code {code}");
    }
}

#[test]
fn a_number_without_a_definition_does_not_decode() {
    assert!(decode(1, &[0u8; 8]).is_none());
    // A group function of an unknown code has no layout.
    assert!(decode(126208, &[7u8; 20]).is_none());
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
    let cases: [(&str, f64, &str); 10] = [
        ("deg", core::f64::consts::PI / 180.0, "rad"),
        ("semi-circle", core::f64::consts::PI, "rad"),
        ("semi-circle/s", core::f64::consts::PI, "rad/s"),
        ("%", 0.01, "ratio"),
        ("L", 0.001, "m3"),
        ("L/h", 0.001 / 3600.0, "m3/s"),
        ("km/h", 1.0 / 3.6, "m/s"),
        ("kWh", 3_600_000.0, "J"),
        ("rpm", core::f64::consts::PI / 30.0, "rad/s"),
        ("Pa/hr", 1.0 / 3600.0, "Pa/s"),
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
        "Cos Phi", "ppm", "ppt", "m/m", "s/s", "sqrt(m)", "d", "m/s2",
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
    range: None,
    names: crate::n2k::pgn::Names::Unnamed,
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
    // Bytes that are not well formed UTF-8 are ISO 8859-1 (SPEC-0042 Decision 3).
    assert_eq!(text(&[b'A', 0xC3]), "A\u{c3}");
}

#[test]
fn special_values_are_checked_in_the_order_unknown_range_reserved() {
    static F: FieldInfo = FieldInfo {
        unknown: Some(255),
        out_of_range: Some(254),
        reserved: Some(253),
        range: None,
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
        range: None,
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

// ---- variable-length strings (SPEC-0042)

/// A `STRING_LAU` of one-byte characters, framed as the first device of the database's comment does.
fn lau(text: &[u8]) -> Vec<u8> {
    let mut v = vec![(text.len() + 2) as u8, 1];
    v.extend_from_slice(text);
    v
}

/// A `STRING_LAU` framed with a zero byte that the length counts (the second device of the comment).
fn lau_zero(text: &[u8]) -> Vec<u8> {
    let mut v = vec![(text.len() + 3) as u8, 1];
    v.extend_from_slice(text);
    v.push(0);
    v
}

/// A `STRING_LZ`.
fn lz(text: &[u8]) -> Vec<u8> {
    let mut v = vec![text.len() as u8];
    v.extend_from_slice(text);
    v.push(0);
    v
}

fn texts(d: &Decoded<'_>) -> Vec<Value<'static>> {
    d.fields
        .iter()
        .map(|f| match &f.value {
            Value::Text(t) => Value::Text(t.clone()),
            Value::Unknown => Value::Unknown,
            other => panic!("{} is {other:?}", f.info.id),
        })
        .collect()
}

fn text_value(s: &str) -> Value<'static> {
    Value::Text(s.to_owned())
}

#[test]
fn a_definition_of_strings_alone_is_read_string_by_string() {
    // 126998: three strings.
    let defs = definitions(126998);
    assert_eq!(defs.len(), 1);
    assert!(defs[0].is_variable());
    assert_eq!(defs[0].fields.len(), 3);
    assert!(
        defs[0]
            .fields
            .iter()
            .all(|f| f.kind == FieldKind::StringLau && f.bit_length == 0)
    );
    let mut p = lau(b"Port engine room");
    p.extend(lau(b""));
    p.extend(lau(b"Maker"));
    let d = decode(126998, &p).expect("decodes");
    assert_eq!(
        texts(&d),
        [
            text_value("Port engine room"),
            text_value(""),
            text_value("Maker")
        ]
    );
    assert!(d.fields.iter().all(|f| f.repetition == 0));
}

#[test]
fn both_framings_of_a_string_lau_give_the_same_text() {
    for p in [
        [lau(b"Bilge"), lau(b"A"), lau(b"B")].concat(),
        [lau_zero(b"Bilge"), lau_zero(b"A"), lau_zero(b"B")].concat(),
    ] {
        let d = decode(126998, &p).expect("decodes");
        assert_eq!(
            texts(&d),
            [text_value("Bilge"), text_value("A"), text_value("B")]
        );
    }
}

#[test]
fn a_text_is_utf8_when_it_is_well_formed_and_latin_1_otherwise() {
    // A Fusion sends C5 AB for U+016B; a B&G sends E6 for U+00E6 (the comment of the database).
    let p = [lau(&[0xC5, 0xAB]), lau(&[0xE6]), lau(&[b'A', 0xC3])].concat();
    let d = decode(126998, &p).expect("decodes");
    assert_eq!(
        texts(&d),
        [
            text_value("\u{16b}"),
            text_value("\u{e6}"),
            text_value("A\u{c3}")
        ]
    );
}

#[test]
fn the_padding_of_a_string_lau_is_removed_and_spaces_are_kept() {
    let p = [lau(b"AB \0\0"), lau(b"C@@"), lau(&[b'D', 0xFF])].concat();
    let d = decode(126998, &p).expect("decodes");
    assert_eq!(
        texts(&d),
        [text_value("AB "), text_value("C"), text_value("D")]
    );
}

#[test]
fn control_byte_0_is_utf16_little_endian() {
    // "A\u{e9}" then a zero unit of padding; a lone surrogate becomes U+FFFD.
    let mut utf16 = vec![10u8, 0, b'A', 0, 0xE9, 0, 0, 0];
    utf16.truncate(8);
    utf16[0] = 8;
    let surrogate = vec![6u8, 0, 0x00, 0xD8, b'B', 0];
    let p = [utf16, surrogate, lau(b"")].concat();
    let d = decode(126998, &p).expect("decodes");
    assert_eq!(
        texts(&d),
        [
            text_value("A\u{e9}"),
            text_value("\u{fffd}B"),
            text_value("")
        ]
    );
}

#[test]
fn an_unknown_control_byte_is_unknown_and_the_reading_goes_on() {
    let p = [vec![4u8, 2, b'x', b'y'], lau(b"Second"), lau(b"Third")].concat();
    let d = decode(126998, &p).expect("decodes");
    assert_eq!(
        texts(&d),
        [Value::Unknown, text_value("Second"), text_value("Third")]
    );
}

#[test]
fn a_length_below_two_ends_the_reading() {
    for first in [0u8, 1] {
        let p = [vec![first, 1], lau(b"Second"), lau(b"Third")].concat();
        let d = decode(126998, &p).expect("decodes");
        assert_eq!(
            texts(&d),
            [Value::Unknown, Value::Unknown, Value::Unknown],
            "{first}"
        );
    }
    // A length of 2 is the empty string and the reading goes on.
    let p = [lau(b""), lau(b"x"), lau(b"y")].concat();
    assert_eq!(
        texts(&decode(126998, &p).expect("decodes")),
        [text_value(""), text_value("x"), text_value("y")]
    );
}

#[test]
fn a_string_that_runs_past_the_payload_is_unknown_with_everything_after_it() {
    let full = [lau(b"First"), lau(b"Second"), lau(b"Third")].concat();
    // Cut inside the second string, at its header and at the end of the first.
    for end in [full.len() - 8, 8, 7, 1, 0] {
        let d = decode(126998, &full[..end]).expect("decodes");
        let got = texts(&d);
        assert_eq!(got.len(), 3, "{end}");
        let first_whole = end >= 7;
        assert_eq!(got[0] != Value::Unknown, first_whole, "{end}");
        assert_eq!(got[1], Value::Unknown, "{end}");
        assert_eq!(got[2], Value::Unknown, "{end}");
    }
    // Whole payloads of every length keep the three fields and read nothing wrong.
    for end in 0..=full.len() {
        let got = texts(&decode(126998, &full[..end]).expect("decodes"));
        assert_eq!(got.len(), 3);
    }
}

#[test]
fn fixed_fields_before_strings_are_read_at_their_offsets() {
    // 127498: instance (8 bits), rated speed (16 bits, 0.25 rpm), then two strings.
    let defs = definitions(127498);
    assert_eq!(defs.len(), 1);
    let mut p = vec![3u8];
    p.extend_from_slice(&4000u16.to_le_bytes());
    p.extend(lau(b"VIN123"));
    p.extend(lau(b"1.0"));
    let d = decode(127498, &p).expect("decodes");
    assert_eq!(field(&d, "instance").value, Value::Code(3));
    let rpm = 1000.0 * core::f64::consts::PI / 30.0;
    assert!((number(&d, "ratedEngineSpeed") - rpm).abs() < 1e-9);
    assert_eq!(field(&d, "vin").value, text_value("VIN123"));
    assert_eq!(field(&d, "softwareId").value, text_value("1.0"));
    // Cut inside the first string: the fixed fields stay, the strings are unknown.
    let cut = decode(127498, &p[..6]).expect("decodes");
    assert_eq!(field(&cut, "instance").value, Value::Code(3));
    assert_eq!(field(&cut, "vin").value, Value::Unknown);
    assert_eq!(field(&cut, "softwareId").value, Value::Unknown);
}

#[test]
fn a_string_lz_is_read_with_its_zero_byte() {
    // 130820 fusionTrackName: manufacturer 419, industry 4, message 32773, source, index, then the string.
    let mut p = vec![0u8; 9];
    put(&mut p, 0, 11, 419);
    put(&mut p, 13, 3, 4);
    put(&mut p, 16, 16, 32773);
    p[4] = 7;
    p[5..9].copy_from_slice(&12u32.to_le_bytes());
    let with = |tail: &[u8]| [p.clone(), tail.to_vec()].concat();
    for tail in [lz(b"Song"), {
        let mut v = lz(b"Song");
        v.pop();
        v
    }] {
        let payload = with(&tail);
        let d = decode(130820, &payload).expect("decodes");
        assert_eq!(d.definition.id, "fusionTrackName");
        assert_eq!(field(&d, "sourceId").value, Value::Number(7.0));
        assert_eq!(field(&d, "track").value, text_value("Song"));
    }
    // The text is cut short: unknown. A length of 0 is the empty string.
    let payload = with(&[9, b'a', b'b']);
    let d = decode(130820, &payload).expect("decodes");
    assert_eq!(field(&d, "track").value, Value::Unknown);
    let payload = with(&[0, 0]);
    let d = decode(130820, &payload).expect("decodes");
    assert_eq!(field(&d, "track").value, text_value(""));
    // Padding and the encoding rule are those of every string.
    let payload = with(&lz(&[b'S', 0xE6, b'@']));
    let d = decode(130820, &payload).expect("decodes");
    assert_eq!(field(&d, "track").value, text_value("S\u{e6}"));
}

/// 129285: the plain fields, then a set of (wpId, wpName, latitude, longitude) counted by `nitems`.
fn route(count: u16, waypoints: &[(u16, &[u8], f64, f64)]) -> Vec<u8> {
    let mut p = vec![0u8; 9];
    p[2..4].copy_from_slice(&count.to_le_bytes());
    p[4..6].copy_from_slice(&7u16.to_le_bytes());
    p[6..8].copy_from_slice(&9u16.to_le_bytes());
    // The route name starts at byte 9; the reserved byte that follows it comes before the set.
    p.extend(lau(b"Home"));
    p.push(0xFF);
    for (id, name, lat, lon) in waypoints {
        p.extend_from_slice(&id.to_le_bytes());
        p.extend(lau(name));
        p.extend_from_slice(&((lat / 1e-7).round() as i32).to_le_bytes());
        p.extend_from_slice(&((lon / 1e-7).round() as i32).to_le_bytes());
    }
    p
}

#[test]
fn a_repeating_set_with_a_string_is_read_repetition_by_repetition() {
    let wps: [(u16, &[u8], f64, f64); 2] =
        [(1, b"Alpha", 37.5, -122.25), (2, b"Bravo!", 38.0, -123.0)];
    let p = route(2, &wps);
    let d = decode(129285, &p).expect("decodes");
    assert_eq!(field(&d, "nitems").value, Value::Number(2.0));
    assert_eq!(field(&d, "routeName").value, text_value("Home"));
    let names: Vec<_> = d.fields.iter().filter(|f| f.info.id == "wpName").collect();
    assert_eq!(names.len(), 2);
    assert_eq!(names[0].repetition, 0);
    assert_eq!(names[1].repetition, 1);
    assert_eq!(names[0].value, text_value("Alpha"));
    assert_eq!(names[1].value, text_value("Bravo!"));
    let ids: Vec<_> = d
        .fields
        .iter()
        .filter(|f| f.info.id == "wpId")
        .map(|f| f.value.clone())
        .collect();
    assert_eq!(ids, [Value::Number(1.0), Value::Number(2.0)]);
    let lats: Vec<f64> = d
        .fields
        .iter()
        .filter(|f| f.info.id == "wpLatitude")
        .map(|f| match f.value {
            Value::Number(n) => n,
            _ => f64::NAN,
        })
        .collect();
    assert!((lats[0] - 37.5f64.to_radians()).abs() < 1e-9);
    assert!((lats[1] - 38.0f64.to_radians()).abs() < 1e-9);
}

#[test]
fn the_count_field_and_the_payload_bound_a_variable_set() {
    let wps: [(u16, &[u8], f64, f64); 2] =
        [(1, b"Alpha", 37.5, -122.25), (2, b"Bravo", 38.0, -123.0)];
    let count = |p: &[u8]| {
        decode(129285, p)
            .expect("decodes")
            .fields
            .iter()
            .filter(|f| f.info.id == "wpId")
            .count()
    };
    // The count says 5, the payload holds 2.
    assert_eq!(count(&route(5, &wps)), 2);
    // The count says 1, the payload holds 2.
    assert_eq!(count(&route(1, &wps)), 1);
    assert_eq!(count(&route(0, &wps)), 0);
    // A repetition that is cut is not returned, at every length.
    let full = route(2, &wps);
    let first_end = route(2, &wps[..1]).len();
    for end in 0..=full.len() {
        let n = count(&full[..end]);
        let expected = if end >= full.len() {
            2
        } else if end >= first_end {
            1
        } else {
            0
        };
        assert_eq!(n, expected, "{end}");
    }
}

#[test]
fn a_variable_set_is_bounded_by_the_most_repetitions() {
    let one: (u16, &[u8], f64, f64) = (1, b"", 0.0, 0.0);
    let many = vec![one; MAX_REPEATS + 40];
    let p = route(u16::MAX, &many);
    let d = decode(129285, &p).expect("decodes");
    assert_eq!(
        d.fields.iter().filter(|f| f.info.id == "wpId").count(),
        MAX_REPEATS
    );
}

#[test]
fn a_string_that_is_not_at_a_byte_boundary_is_unknown_with_everything_after_it() {
    static FIELDS: [FieldInfo; 3] = [
        FieldInfo {
            id: "a",
            kind: FieldKind::Number,
            bit_offset: 0,
            bit_length: 4,
            ..BASE
        },
        FieldInfo {
            id: "s",
            kind: FieldKind::StringLau,
            bit_offset: 4,
            bit_length: 0,
            ..BASE
        },
        FieldInfo {
            id: "b",
            kind: FieldKind::Number,
            bit_offset: 0,
            bit_length: 8,
            ..BASE
        },
    ];
    static DEFINITION: Definition = Definition {
        pgn: 1,
        id: "unaligned",
        fields: &FIELDS,
        repeat: None,
    };
    let payload = [0x05, 3, 1, b'x'];
    let d = read(&DEFINITION, &payload);
    assert_eq!(d.fields.len(), 3);
    assert_eq!(d.fields[0].value, Value::Number(5.0));
    assert_eq!(d.fields[1].value, Value::Unknown);
    assert_eq!(d.fields[2].value, Value::Unknown);
}

#[test]
fn the_fixed_definitions_read_as_before() {
    // 129025 and 127250 are fixed: the reader of a variable definition is not used.
    assert!(!definitions(129025)[0].is_variable());
    let mut p = [0u8; 8];
    put(&mut p, 0, 32, signed((37.6f64 / 1e-7).round() as i64, 32));
    let d = decode(129025, &p).expect("decodes");
    assert!((number(&d, "latitude") - 37.6f64.to_radians()).abs() < 1e-9);
}

#[test]
fn no_variable_definition_panics_or_runs_away_on_any_payload() {
    let payloads: Vec<Vec<u8>> = (0..=80usize)
        .flat_map(|len| [0x00u8, 0x01, 0x02, 0x7F, 0xFF, 0xA5].map(|b| vec![b; len]))
        .collect();
    let mut seen = 0;
    for d in all_definitions().iter().filter(|d| d.is_variable()) {
        for p in &payloads {
            let decoded = read(d, p);
            seen += 1;
            assert!(
                decoded.fields.len() <= d.fields.len() * (MAX_REPEATS + 1),
                "{}",
                d.id
            );
            for f in &decoded.fields {
                if let Value::Text(t) = &f.value {
                    assert!(t.len() <= p.len() * 3, "{} {}", d.id, f.info.id);
                }
            }
        }
    }
    assert!(seen > 70 * 400);
}

#[test]
fn a_repetition_that_does_not_move_the_cursor_ends_the_set() {
    // A string, then a set whose only field has no width: every repetition would read the same place.
    static FIELDS: [FieldInfo; 2] = [
        FieldInfo {
            id: "s",
            kind: FieldKind::StringLau,
            bit_length: 0,
            ..BASE
        },
        FieldInfo {
            id: "x",
            kind: FieldKind::Number,
            bit_offset: 0,
            bit_length: 0,
            ..BASE
        },
    ];
    static DEFINITION: Definition = Definition {
        pgn: 1,
        id: "still",
        fields: &FIELDS,
        repeat: Some(Repeat {
            start_field: 2,
            size: 1,
            count_field: None,
            inner: None,
        }),
    };
    let payload = lau(b"a");
    let d = read(&DEFINITION, &payload);
    assert_eq!(d.fields.iter().filter(|f| f.info.id == "x").count(), 1);
    assert_eq!(d.fields[0].value, text_value("a"));
}

#[test]
fn the_field_after_a_string_lz_is_read_after_its_zero_byte() {
    // A string, then one byte: nothing in the database follows an `STRING_LZ`, so a field made for the
    // test shows where the cursor lands.
    static FIELDS: [FieldInfo; 2] = [
        FieldInfo {
            id: "s",
            kind: FieldKind::StringLz,
            bit_length: 0,
            ..BASE
        },
        FieldInfo {
            id: "n",
            kind: FieldKind::Number,
            bit_offset: 0,
            bit_length: 8,
            ..BASE
        },
    ];
    static DEFINITION: Definition = Definition {
        pgn: 1,
        id: "lz then number",
        fields: &FIELDS,
        repeat: None,
    };
    fn after(payload: &[u8]) -> Option<f64> {
        match &read(&DEFINITION, payload).fields[1].value {
            Value::Number(n) => Some(*n),
            Value::Unknown => None,
            other => panic!("{other:?}"),
        }
    }
    assert_eq!(after(&[2, b'a', b'b', 0, 9]), Some(9.0));
    // Whatever the byte after the characters holds, it is skipped.
    assert_eq!(after(&[2, b'a', b'b', 0x55, 9]), Some(9.0));
    // No zero byte and nothing after: the string is read and the number is not there.
    assert_eq!(after(&[2, b'a', b'b']), None);
    // The empty string and its zero byte.
    assert_eq!(after(&[0, 0, 7]), Some(7.0));
}

#[test]
fn a_count_that_is_negative_gives_no_repetition() {
    // A signed count of -1 is not "as many as fit".
    static FIELDS: [FieldInfo; 3] = [
        FieldInfo {
            id: "count",
            kind: FieldKind::Number,
            bit_offset: 0,
            bit_length: 8,
            signed: true,
            ..BASE
        },
        FieldInfo {
            id: "s",
            kind: FieldKind::StringLau,
            bit_offset: 8,
            bit_length: 0,
            ..BASE
        },
        FieldInfo {
            id: "x",
            kind: FieldKind::Number,
            bit_offset: 0,
            bit_length: 8,
            ..BASE
        },
    ];
    static DEFINITION: Definition = Definition {
        pgn: 1,
        id: "negative",
        fields: &FIELDS,
        repeat: Some(Repeat {
            start_field: 3,
            size: 1,
            count_field: Some(1),
            inner: None,
        }),
    };
    let mut payload = vec![0xFFu8];
    payload.extend(lau(b"a"));
    payload.extend([1, 2, 3]);
    let d = read(&DEFINITION, &payload);
    assert_eq!(d.fields.iter().filter(|f| f.info.id == "x").count(), 0);
    payload[0] = 2;
    let d = read(&DEFINITION, &payload);
    assert_eq!(d.fields.iter().filter(|f| f.info.id == "x").count(), 2);
}

// ---- names of lookups (SPEC-0083)

/// A payload of `len` bytes, all zero, with the given fields of `pgn` set to raw numbers.
fn with_codes(pgn: u32, len: usize, codes: &[(&str, u64)]) -> Vec<u8> {
    let definition = &definitions(pgn)[0];
    let mut p = vec![0; len];
    for (id, code) in codes {
        let f = definition
            .fields
            .iter()
            .find(|f| f.id == *id)
            .unwrap_or_else(|| panic!("no field {id}"));
        put(&mut p, f.bit_offset.into(), f.bit_length.into(), *code);
    }
    p
}

fn named(pgn: u32, len: usize, codes: &[(&str, u64)], id: &str) -> Option<&'static str> {
    let p = with_codes(pgn, len, codes);
    let d = decode(pgn, &p).expect("a definition");
    d.name(field(&d, id))
}

#[test]
fn a_lookup_is_shown_by_name() {
    assert_eq!(
        named(127250, 8, &[("reference", 0)], "reference"),
        Some("True")
    );
    assert_eq!(
        named(127250, 8, &[("reference", 1)], "reference"),
        Some("Magnetic")
    );
    // Not available, and a number with no name.
    assert_eq!(named(127250, 8, &[("reference", 3)], "reference"), None);
    assert_eq!(named(60928, 8, &[("deviceClass", 1)], "deviceClass"), None);
    let p = with_codes(60928, 8, &[("deviceClass", 1)]);
    let d = decode(60928, &p).expect("address claim");
    assert_eq!(field(&d, "deviceClass").value, Value::Code(1));
    // A measurement has no name.
    assert_eq!(named(127250, 8, &[("heading", 0)], "heading"), None);
}

#[test]
fn the_set_bits_of_a_bit_lookup_are_named() {
    let p = with_codes(127489, 26, &[("discreteStatus1", 0b10)]);
    let d = decode(127489, &p).expect("engine parameters");
    let bits: Vec<_> = field(&d, "discreteStatus1").set_bits().collect();
    assert_eq!(bits, vec![(1, Some("Over Temperature"))]);
    let p = with_codes(127489, 26, &[("discreteStatus1", 0b101)]);
    let d = decode(127489, &p).expect("engine parameters");
    let bits: Vec<_> = field(&d, "discreteStatus1").set_bits().collect();
    assert_eq!(
        bits,
        vec![(0, Some("Check Engine")), (2, Some("Low Oil Pressure"))]
    );
    // A bit lookup has no single name; a lookup and a short payload have no bits.
    assert_eq!(d.name(field(&d, "discreteStatus1")), None);
    assert_eq!(field(&d, "instance").set_bits().count(), 0);
    let d = decode(127489, &p[..4]).expect("engine parameters");
    assert_eq!(field(&d, "discreteStatus1").set_bits().count(), 0);
}

#[test]
fn an_indirect_lookup_is_named_with_its_other_field() {
    let claim = |class, function| {
        named(
            60928,
            8,
            &[("deviceClass", class), ("deviceFunction", function)],
            "deviceFunction",
        )
    };
    assert_eq!(claim(10, 130), Some("Diagnostic"));
    assert_eq!(claim(10, 140), Some("Bus Traffic Logger"));
    assert_eq!(claim(10, 1), None);
    // The class is not available.
    assert_eq!(claim(127, 130), None);
}

#[test]
fn an_indirect_lookup_in_a_repeating_set_uses_its_own_repetition() {
    // Fusion settings: each repetition is a setting and its value; only setting 7 names its values.
    for (first, second, names) in [
        (1, 7, [None, Some("Japan")]),
        (7, 1, [Some("Europe"), None]),
    ] {
        let mut p = vec![0; 24];
        for (offset, bits, code) in [
            (0, 11, 419),
            (13, 3, 4),
            (16, 16, 32789),
            (32, 32, 2),
            (64, 32, first),
            (96, 32, 1),
        ] {
            put(&mut p, offset, bits, code);
        }
        put(&mut p, 128, 32, second);
        put(&mut p, 160, 32, 2);
        let d = decode(130820, &p).expect("fusion settings");
        assert_eq!(d.definition.id, "fusionSettings");
        let got: Vec<_> = d
            .fields
            .iter()
            .filter(|f| f.info.id == "value")
            .map(|f| d.name(f))
            .collect();
        assert_eq!(got, names, "{first} {second}");
    }
}

#[test]
fn every_lookup_field_of_the_database_has_a_sorted_table() {
    use crate::n2k::pgn::Names;
    let mut seen = 0;
    for definition in all_definitions() {
        for f in definition.fields {
            let sorted = match f.names {
                Names::Unnamed => {
                    assert!(
                        !matches!(
                            f.kind,
                            FieldKind::Lookup | FieldKind::BitLookup | FieldKind::IndirectLookup
                        ),
                        "{} {} {}",
                        definition.pgn,
                        definition.id,
                        f.id
                    );
                    continue;
                }
                Names::Values(table) => {
                    assert_eq!(f.kind, FieldKind::Lookup);
                    table.windows(2).all(|w| w[0].0 < w[1].0)
                }
                Names::Bits(table) => {
                    assert_eq!(f.kind, FieldKind::BitLookup);
                    table.windows(2).all(|w| w[0].0 < w[1].0)
                }
                Names::Keys(table) => {
                    assert_eq!(f.kind, FieldKind::DynamicKey);
                    table.windows(2).all(|w| w[0].0 < w[1].0)
                }
                Names::Indirect { by, names } => {
                    assert_eq!(f.kind, FieldKind::IndirectLookup);
                    assert!(definition.fields.get(usize::from(by) - 1).is_some());
                    names.windows(2).all(|w| w[0].0 < w[1].0)
                }
            };
            assert!(sorted, "{} {} {}", definition.pgn, definition.id, f.id);
            seen += 1;
        }
    }
    assert!(seen > 1000, "{seen}");
}

// ---- binary fields of variable length and key/value fields (SPEC-0091)

/// The first two bytes of a proprietary message: the manufacturer, reserved bits set and the marine
/// industry.
fn proprietary(manufacturer: u16) -> Vec<u8> {
    (manufacturer | 3 << 11 | 4 << 13).to_le_bytes().to_vec()
}

const BANDG: u16 = 381;
const SIMRAD: u16 = 1857;
const VICTRON: u16 = 358;
const NAVICO: u16 = 275;

/// A B&G record: a 12-bit key, a 4-bit length in bytes and the value.
fn bandg_record(key: u16, value: &[u8]) -> Vec<u8> {
    let mut v = (key | (value.len() as u16) << 12).to_le_bytes().to_vec();
    v.extend_from_slice(value);
    v
}

fn values<'a, 'b>(d: &'b Decoded<'a>) -> Vec<&'b DecodedField<'a>> {
    d.fields.iter().filter(|f| f.info.id == "value").collect()
}

fn assert_number(value: &Value<'_>, wanted: f64) {
    match value {
        Value::Number(n) => assert!((n - wanted).abs() < 1e-9, "{n} is not {wanted}"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_binary_field_takes_its_length_in_bits_from_the_field_before() {
    // 129792: the count of bits is at byte 15 and the data starts at byte 17.
    let mut p = vec![0u8; 17];
    put(&mut p, 120, 16, 20);
    p.extend_from_slice(&[0xAA, 0xBB, 0x0C, 0xEE]);
    let d = decode(129792, &p).expect("decodes");
    assert_eq!(
        field(&d, "binaryData").value,
        Value::Bytes(&[0xAA, 0xBB, 0x0C])
    );
    // More bits than the payload holds, and a count that is not available.
    for count in [33u64, 0xFFFF] {
        put(&mut p, 120, 16, count);
        let d = decode(129792, &p).expect("decodes");
        assert_eq!(field(&d, "binaryData").value, Value::Unknown, "{count}");
    }
}

// SPEC-0091 criterion 2: the SiriusXM presets count bytes, four for each preset. The payload is the one in
// canboat's recording `fusion-tuner-presets.raw`.
#[test]
fn the_siriusxm_presets_are_counted_in_bytes() {
    let mut p = vec![0xA3, 0x99, 0x2C, 0x80, 0x04, 0x04, 0x64, 0x00, 0x00, 0x00];
    let d = decode(130820, &p).expect("decodes");
    assert_eq!(d.definition.id, "fusionSiriusxmPresets");
    assert_eq!(field(&d, "values").value, Value::Bytes(&[0x64, 0, 0, 0]));
    // More bytes than the payload holds.
    p[5] = 5;
    let d = decode(130820, &p).expect("decodes");
    assert_eq!(field(&d, "values").value, Value::Unknown);
}

#[test]
fn a_key_value_record_is_read_as_its_key_says() {
    let mut p = proprietary(BANDG);
    p.extend(bandg_record(11, &(-1234i16).to_le_bytes()));
    p.extend(bandg_record(65, &512u16.to_le_bytes()));
    let d = decode(130824, &p).expect("decodes");
    let keys: Vec<_> = d
        .fields
        .iter()
        .filter(|f| f.info.id == "key")
        .map(|f| d.name(f))
        .collect();
    assert_eq!(keys, [Some("Rudder Angle"), Some("Water Speed")]);
    let v = values(&d);
    assert_eq!(v.len(), 2);
    assert_eq!((v[0].info.name, v[0].unit), ("Rudder Angle", "rad"));
    assert_number(&v[0].value, -0.1234);
    assert_eq!((v[1].info.name, v[1].unit), ("Water Speed", "m/s"));
    assert_number(&v[1].value, 5.12);
}

#[test]
fn a_value_without_a_length_field_takes_the_width_of_its_key() {
    // 130845: a signed duration of 16 bits in steps of a minute, sent in four bytes.
    let mut p = proprietary(SIMRAD);
    p.extend_from_slice(&[1, 0, 0, 1]); // address, instance, group, source
    p.extend_from_slice(&[41, 0, 0, 0]); // key 41 and the operation
    p.extend_from_slice(&(-360i16).to_le_bytes());
    p.extend_from_slice(&[0, 0]);
    let d = decode(130845, &p).expect("decodes");
    let v = values(&d);
    assert_eq!((v[0].info.name, v[0].unit), ("Timezone offset", "s"));
    assert_number(&v[0].value, -21_600.0);

    // Night mode is a lookup.
    p[6..9].copy_from_slice(&9983u32.to_le_bytes()[..3]);
    p[10] = 4;
    let d = decode(130845, &p).expect("decodes");
    let v = values(&d);
    assert_eq!(v[0].value, Value::Code(4));
    assert_eq!(d.name(v[0]), Some("Night"));
}

#[test]
fn a_value_at_the_top_of_its_width_is_not_a_reading() {
    // Water Speed is unsigned and 16 bits wide, Rudder Angle signed.
    for (key, raw, wanted) in [
        (65, 0xFFFF, Value::Unknown),
        (65, 0xFFFE, Value::OutOfRange),
        (65, 0xFFFD, Value::Reserved),
        (11, 0x7FFF, Value::Unknown),
        (11, 0x7FFE, Value::OutOfRange),
        (11, 0x7FFD, Value::Reserved),
    ] {
        let mut p = proprietary(BANDG);
        p.extend(bandg_record(key, &u16::to_le_bytes(raw)));
        let d = decode(130824, &p).expect("decodes");
        assert_eq!(values(&d)[0].value, wanted, "key {key} raw {raw:#x}");
    }
}

#[test]
fn an_unknown_key_keeps_the_bytes() {
    // 4000 is not in the B&G table.
    let mut p = proprietary(BANDG);
    p.extend(bandg_record(4000, &[1, 2, 3]));
    p.extend(bandg_record(65, &100u16.to_le_bytes()));
    let d = decode(130824, &p).expect("decodes");
    let v = values(&d);
    assert_eq!(v[0].value, Value::Bytes(&[1, 2, 3]));
    assert_eq!(v[0].info.id, "value");
    assert_number(&v[1].value, 1.0);

    // Without a length the value is the rest of the payload.
    let mut p = proprietary(VICTRON);
    p.extend_from_slice(&[0xFE, 0xFF, 9, 8, 7, 6]);
    let d = decode(61184, &p).expect("decodes");
    assert_eq!(values(&d)[0].value, Value::Bytes(&[9, 8, 7, 6]));
}

#[test]
fn a_record_that_is_cut_is_not_returned() {
    let mut p = proprietary(BANDG);
    p.extend(bandg_record(65, &100u16.to_le_bytes()));
    let mut cut = bandg_record(11, &[0, 0]);
    cut.truncate(3);
    p.extend(cut);
    let d = decode(130824, &p).expect("decodes");
    assert_eq!(values(&d).len(), 1);
    // The padding of a frame reads as a record that does not fit.
    let mut p = proprietary(BANDG);
    p.extend(bandg_record(65, &100u16.to_le_bytes()));
    p.extend_from_slice(&[0xFF, 0xFF]);
    let d = decode(130824, &p).expect("decodes");
    assert_eq!(values(&d).len(), 1);
}

#[test]
fn a_record_is_read_at_the_width_its_length_says() {
    // 130852: instance, then records of a field id, a length and a value.
    let mut p = proprietary(NAVICO);
    p.push(0);
    p.extend_from_slice(&[4, 4]);
    p.extend_from_slice(&7u32.to_le_bytes());
    p.extend_from_slice(&[5, 1, 9]);
    let d = decode(130852, &p).expect("decodes");
    let v = values(&d);
    assert_eq!(v[0].info.name, "Rx Messages");
    assert_eq!(v[0].value, Value::Number(7.0));
    // A record narrower than its key's width is read at the width it has.
    assert_eq!(v[1].info.name, "Tx Messages");
    assert_eq!(v[1].value, Value::Number(9.0));
}

#[test]
fn fields_after_a_repeating_set_follow_the_counted_repetitions() {
    // 130571: the count is at bytes 10 and 11; each repetition is an id type, an id and a name.
    let mut p = vec![0u8; 14];
    put(&mut p, 80, 16, 2);
    for (id, name) in [(1u32, b"One"), (2, b"Two")] {
        p.push(0);
        p.extend_from_slice(&id.to_le_bytes());
        p.extend(lau(name));
    }
    p.extend(lau(b"Artist"));
    let d = decode(130571, &p).expect("decodes");
    let names: Vec<_> = d
        .fields
        .iter()
        .filter(|f| f.info.id == "name")
        .map(|f| f.value.clone())
        .collect();
    assert_eq!(
        names,
        [Value::Text("One".into()), Value::Text("Two".into())]
    );
    assert_eq!(field(&d, "artist").value, Value::Text("Artist".into()));

    // More repetitions announced than there are, or a count that is not available.
    for count in [3u64, 0xFFFF] {
        put(&mut p, 80, 16, count);
        let d = decode(130571, &p).expect("decodes");
        assert_eq!(field(&d, "artist").value, Value::Unknown, "{count}");
    }
}

#[test]
fn a_record_length_covers_the_fields_between_it_and_the_value() {
    // 130823: report type 5, then records of a length, a type, a data type and a value. The length
    // counts the type and the data type, and these data types have no table: the value is bytes.
    let mut p = proprietary(NAVICO);
    p.extend_from_slice(&[0, 0, 5, 1, 0]);
    p.extend_from_slice(&[4, 2, 1, 0, 0xAB]);
    p.extend_from_slice(&[5, 2, 2, 0, 0xCD, 0xEF]);
    let d = decode(130823, &p).expect("decodes");
    let v: Vec<_> = values(&d).iter().map(|f| f.value.clone()).collect();
    assert_eq!(v, [Value::Bytes(&[0xAB]), Value::Bytes(&[0xCD, 0xEF])]);
}

#[test]
fn a_value_too_wide_for_a_number_is_bytes_and_an_empty_one_is_unknown() {
    let mut p = proprietary(BANDG);
    p.extend(bandg_record(65, &[1; 9]));
    p.extend(bandg_record(65, &[]));
    let d = decode(130824, &p).expect("decodes");
    let v: Vec<_> = values(&d).iter().map(|f| f.value.clone()).collect();
    assert_eq!(v, [Value::Bytes(&[1; 9]), Value::Unknown]);
}

#[test]
fn a_value_at_the_top_of_64_bits_is_not_a_reading() {
    for (low, wanted) in [
        (0xFF, Value::Unknown),
        (0xFE, Value::OutOfRange),
        (0xFD, Value::Reserved),
    ] {
        let mut value = [0xFF; 8];
        value[0] = low;
        let mut p = proprietary(BANDG);
        p.extend(bandg_record(65, &value));
        let d = decode(130824, &p).expect("decodes");
        assert_eq!(values(&d)[0].value, wanted, "{low:#x}");
    }
}

// ---- group functions (SPEC-0093)

mod group {
    use super::*;

    /// The ids and values of a 126208 payload.
    fn read_group(payload: &[u8]) -> Vec<(&'static str, usize, Value<'_>)> {
        decode(126208, payload)
            .expect("a group function")
            .fields
            .into_iter()
            .map(|f| (f.info.id, f.repetition, f.value))
            .collect()
    }

    /// A command of the heading in 127250: field 2 is the heading, 16 bits, and field 5 the reference,
    /// 2 bits, which is padded to a byte.
    #[test]
    fn a_command_reads_each_value_as_the_field_it_names() {
        let payload = [1, 0x12, 0xF1, 0x01, 0xF8, 2, 2, 0x10, 0x27, 5, 0x01];
        let got = read_group(&payload);
        let ids: Vec<_> = got.iter().map(|(id, rep, _)| (*id, *rep)).collect();
        assert_eq!(
            ids,
            [
                ("functionCode", 0),
                ("pgn", 0),
                ("priority", 0),
                ("numberOfParameters", 0),
                ("parameter", 0),
                ("heading", 0),
                ("parameter", 1),
                ("reference", 1),
            ]
        );
        let Value::Number(heading) = got[5].2 else {
            panic!("{got:?}");
        };
        assert!((heading - 1.0).abs() < 1e-9);
        assert_eq!(got[7].2, Value::Code(1));
    }

    /// Read fields of a proprietary PGN: the manufacturer picks the definition (65345 is one of many).
    #[test]
    fn a_proprietary_pgn_has_a_manufacturer_and_another_has_none() {
        // 65345 (Raymarine seatalk pilot wind datum), manufacturer 1851, industry 4.
        let raymarine = [3, 0x41, 0xFF, 0x00, 0x3B, 0x9F, 7, 0, 1, 4];
        let got = read_group(&raymarine);
        let ids: Vec<_> = got.iter().map(|(id, _, _)| *id).collect();
        assert_eq!(
            ids,
            [
                "functionCode",
                "pgn",
                "manufacturerCode",
                "industryCode",
                "uniqueId",
                "numberOfSelectionPairs",
                "numberOfParameters",
                "parameter",
            ]
        );
        assert_eq!(got[2].2, Value::Code(1851));
        let standard = [3, 0x12, 0xF1, 0x01, 7, 0, 1, 2];
        let got = read_group(&standard);
        assert!(got.iter().all(|(id, _, _)| *id != "manufacturerCode"));
        assert_eq!(got.last().map(|g| &g.2), Some(&Value::Code(2)));
    }

    #[test]
    fn selection_pairs_come_before_the_parameters() {
        // Write 127250: select where the sequence id (field 1) is 7, write the reference (field 5).
        let payload = [5, 0x12, 0xF1, 0x01, 9, 1, 1, 1, 7, 5, 0x00];
        let got = read_group(&payload);
        let tail: Vec<_> = got
            .iter()
            .skip(5)
            .map(|(id, _, value)| (*id, value.clone()))
            .collect();
        assert_eq!(
            tail,
            [
                ("selectionParameter", Value::Code(1)),
                ("sid", Value::Number(7.0)),
                ("parameter", Value::Code(5)),
                ("reference", Value::Code(0)),
            ]
        );
    }

    #[test]
    fn a_value_that_cannot_be_read_ends_the_message() {
        // An unknown PGN, a field number past the definition, and a value that is cut.
        for payload in [
            &[1, 0x01, 0x00, 0x00, 0xF8, 1, 2, 0x10, 0x27][..],
            &[1, 0x12, 0xF1, 0x01, 0xF8, 1, 99, 0x10, 0x27],
            &[1, 0x12, 0xF1, 0x01, 0xF8, 1, 2, 0x10],
        ] {
            let got = read_group(payload);
            assert_eq!(got.last().map(|g| &g.2), Some(&Value::Unknown), "{got:?}");
            assert_eq!(got.len(), 6, "{got:?}");
        }
    }

    /// The id and value of the last field read.
    fn last(payload: &[u8]) -> (&'static str, Value<'_>) {
        let (id, _, value) = read_group(payload).pop().expect("a field");
        (id, value)
    }

    #[test]
    fn a_proprietary_value_is_read_from_the_definition_of_its_manufacturer() {
        // A command names the manufacturer (field 1) and industry (field 3) among its parameters, then
        // field 4 of 65345 (Raymarine), 16 bits.
        let payload = [
            1, 0x41, 0xFF, 0x00, 0xF8, 3, 1, 0x3B, 0x07, 3, 4, 4, 0x10, 0x27,
        ];
        let (id, value) = last(&payload);
        assert_eq!(id, definitions(65345)[0].fields[3].id);
        assert!(!matches!(value, Value::Unknown), "{value:?}");
        // The same number of another manufacturer is nothing we know.
        let other = [
            1, 0x41, 0xFF, 0x00, 0xF8, 3, 1, 0x41, 0x07, 3, 4, 4, 0x10, 0x27,
        ];
        // A read names them in its header.
        let write = [5, 0x41, 0xFF, 0x00, 0x3B, 0x9F, 7, 0, 1, 4, 0x10, 0x27];
        assert_eq!(last(&write).0, definitions(65345)[0].fields[3].id);
        assert_eq!(last(&other), ("value", Value::Unknown));
    }

    #[test]
    fn a_string_value_has_its_own_length() {
        // Command field 1 of 126998, a description, then field 2.
        let payload = [
            1, 0x16, 0xF0, 0x01, 0xF8, 2, 1, 4, 1, b'a', b'b', 2, 3, 1, b'c',
        ];
        let got = read_group(&payload);
        assert_eq!(got[got.len() - 3].2, Value::Text("ab".into()));
        assert_eq!(got[got.len() - 1].2, Value::Text("c".into()));
    }

    #[test]
    fn a_width_that_cannot_be_known_ends_the_message() {
        // More than one definition: 126208 itself. A field without a width of its own: the data of
        // 129797. A payload that ends right after the number of the field.
        let binary = definitions(129_797)[0]
            .fields
            .iter()
            .position(|f| f.kind == FieldKind::Binary && f.bit_length == 0)
            .expect("a counted field");
        let binary = u8::try_from(binary + 1).expect("a number");
        for payload in [
            &[1, 0x00, 0xED, 0x01, 0xF8, 1, 1, 0, 0][..],
            &[1, 0x05, 0xFB, 0x01, 0xF8, 1, binary, 0, 0],
            &[1, 0x12, 0xF1, 0x01, 0xF8, 1, 2],
        ] {
            assert!(
                matches!(last(payload).1, Value::Unknown),
                "{:?}",
                read_group(payload)
            );
        }
    }

    #[test]
    fn the_proprietary_numbers_are_the_ranges_of_the_standard() {
        for (pgn, expected) in [
            (61_183, false),
            (61_184, true),
            (61_185, false),
            (65_279, false),
            (65_280, true),
            (65_535, true),
            (65_536, false),
            (126_720, true),
            (130_815, false),
            (130_816, true),
            (131_071, true),
        ] {
            assert_eq!(super::super::is_proprietary(pgn), expected, "{pgn}");
        }
    }
}
