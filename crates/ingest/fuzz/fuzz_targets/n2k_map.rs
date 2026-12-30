//! Any sequence of messages through one mapper: no panic, and no value that is not finite.
//!
//! Also SPEC-0181 criterion 11 and SPEC-0182 criterion 12.

#![no_main]

use ingest::mapping::Origin;
use ingest::mapping::ais::said_n2k;
use ingest::mapping::n2k::{Mapper, ROWS};
use ingest::n2k::Message;
use libfuzzer_sys::fuzz_target;
use engine_api::{Monotonic, Value};
use navcore::store::Report;

fuzz_target!(|data: &[u8]| {
    let mut mapper = Mapper::new(Origin::new("fuzz"));
    // Each message is a row choice, an address, a time step, a length and that many payload bytes.
    let mut rest = data;
    let mut at = Monotonic::ZERO;
    while let [row, address, step, len, tail @ ..] = rest {
        let (payload, next) = tail.split_at(usize::from(*len).min(tail.len()));
        rest = next;
        at = at.plus(std::time::Duration::from_millis(u64::from(*step) * 100));
        // Past the rows come the AIS messages (SPEC-0072, SPEC-0080).
        const AIS: [u32; 12] = [
            129_038, 129_039, 129_040, 129_041, 129_793, 129_794, 129_809, 129_810, 129_798,
            129_801, 129_802, 129_813,
        ];
        // Then those of engines, tanks and batteries (SPEC-0092), and of AC lines, chargers, inverters
        // and switches (SPEC-0159).
        const POWER: [u32; 11] = [
            127_488, 127_489, 127_493, 127_505, 127_506, 127_508, 127_501, 127_503, 127_504, 127_507,
            127_509,
        ];
        // Past them come an address claim (SPEC-0081) and, last, product information.
        let pick = usize::from(*row) % (ROWS.len() + AIS.len() + POWER.len() + 2);
        let product = pick == ROWS.len() + AIS.len() + POWER.len() + 1;
        let pgn = ROWS
            .get(pick)
            .map_or_else(
                || {
                    let rest = pick - ROWS.len();
                    let extra = AIS.iter().chain(&POWER).nth(rest);
                    extra.copied().unwrap_or(60_928)
                },
                |row| row.pgn,
            );
        let pgn = if product { 126_996 } else { pgn };
        let message = Message {
            pgn,
            priority: 2,
            source: *address,
            destination: None,
            time: None,
            data: payload.to_vec(),
        };
        let _ = mapper.claim(&message);
        mapper.product(&message);
        let _ = mapper.devices().count();
        let _ = said_n2k(&message);
        for entry in mapper.entries(&message, at) {
            if let Report::Value {
                value: Value::Number(n),
                ..
            } = entry.report
            {
                assert!(n.is_finite());
            }
        }
    }
});
