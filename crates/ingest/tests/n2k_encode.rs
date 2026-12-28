//! SPEC-0149: random payloads of every definition.

#[path = "support/encode_payload_oracle.rs"]
mod oracle;

use ingest::n2k::pgn::all_definitions;

#[test]
fn what_is_read_from_random_bytes_is_written_back() {
    // A fixed linear congruential generator: the same payloads in every run.
    let mut state = 0x2545_F491_4F6C_DD1D_u64;
    let mut next = move || {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        (state >> 56) as u8
    };
    for definition in all_definitions() {
        for _ in 0..300 {
            let length = usize::from(next() % 64);
            let mut payload: Vec<u8> = (0..length).map(|_| next()).collect();
            // The match fields, or most payloads would be of no definition.
            for info in definition.fields {
                let Some(wanted) = info.match_value else {
                    continue;
                };
                for bit in 0..usize::from(info.bit_length) {
                    let at = usize::from(info.bit_offset) + bit;
                    if let Some(byte) = payload.get_mut(at / 8) {
                        let mask = 1 << (at % 8);
                        *byte = (*byte & !mask) | if (wanted >> bit) & 1 == 1 { mask } else { 0 };
                    }
                }
            }
            oracle::check(definition.pgn, &payload);
            oracle::check_values(definition.pgn, &payload);
        }
    }
}

#[test]
fn a_dump_with_several_records_is_written_back_record_by_record() {
    // SPEC-0177: two records of one table differ, so each is compared with its own.
    let mut payload = vec![
        0x13, 0x99, 0xff, 0xc6, 0, 11, 1, 0, 0, 0, 0, 0, 0x34, 0x12, 2, 0,
    ];
    for value in [1.5_f32, -0.25] {
        payload.push(4);
        payload.extend_from_slice(&value.to_le_bytes());
    }
    oracle::check(130_822, &payload);
}
