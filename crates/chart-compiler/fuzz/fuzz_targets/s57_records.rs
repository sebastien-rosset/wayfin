//! Records that are well formed as a file, holding any bytes as their fields. Random bytes rarely
//! get past the container, so this is what reaches the reading of records, pointers and rings.
//!
//! The input is a run of fields, each a tag, a length and that many bytes. The tag byte's top bit
//! starts a new record. Every record that names a vector or a feature is counted in `DSSI`, so
//! that the counts do not turn the cell away first.

#![no_main]

use libfuzzer_sys::fuzz_target;

const UNIT_END: u8 = 0x1f;
const FIELD_END: u8 = 0x1e;
const TAGS: [&str; 10] = [
    "VRID", "ATTV", "VRPT", "SG2D", "SG3D", "FRID", "FOID", "ATTF", "NATF", "FSPT",
];

fn record(identifier: u8, fields: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut entries = Vec::new();
    let mut area = Vec::new();
    for (tag, data) in fields {
        entries.extend(format!("{tag}{:05}{:05}", data.len() + 1, area.len()).bytes());
        area.extend(data);
        area.push(FIELD_END);
    }
    entries.push(FIELD_END);
    let base = 24 + entries.len();
    let length = base + area.len();
    let mut record = format!(
        "{length:05}3{} 1 09{base:05}   5504",
        char::from(identifier)
    )
    .into_bytes();
    record.extend(entries);
    record.extend(area);
    record
}

/// The `DSID` record of a base cell, with the given counts.
fn identification(counts: [u32; 8]) -> Vec<u8> {
    let mut id = vec![10, 1, 0, 0, 0, 1, 5];
    for text in ["XX5FUZZ.000", "1", "0"] {
        id.extend(text.bytes());
        id.push(UNIT_END);
    }
    id.extend(b"202601012026010103.1");
    id.extend([1, UNIT_END, UNIT_END, 1, 38, 2, UNIT_END]);
    let mut structure = vec![2, 1, 1];
    for count in counts {
        structure.extend(count.to_le_bytes());
    }
    record(b'D', &[("DSID", id), ("DSSI", structure)])
}

fn parameters() -> Vec<u8> {
    let mut data = vec![20, 1, 0, 0, 0, 2, 16, 12];
    data.extend(12_000_u32.to_le_bytes());
    data.extend([1, 1, 1, 1]);
    data.extend(10_000_000_u32.to_le_bytes());
    data.extend(10_u32.to_le_bytes());
    data.push(UNIT_END);
    record(b'D', &[("DSPM", data)])
}

fuzz_target!(|bytes: &[u8]| {
    let mut records: Vec<Vec<(&str, Vec<u8>)>> = Vec::new();
    let mut rest = bytes;
    while let [tag, length, after @ ..] = rest {
        let (data, after) = after.split_at(usize::from(*length).min(after.len()));
        rest = after;
        if records.is_empty() || tag & 0x80 != 0 {
            records.push(Vec::new());
        }
        if let Some(fields) = records.last_mut() {
            fields.push((TAGS[usize::from(tag & 0x7f) % TAGS.len()], data.to_vec()));
        }
    }
    // Geographic features, isolated and connected nodes and edges, as DSSI counts them.
    let mut counts = [0; 8];
    for fields in &records {
        let named = |wanted| fields.iter().find(|(tag, _)| *tag == wanted);
        if let Some((_, name)) = named("VRID") {
            match name.first() {
                Some(110) => counts[4] += 1,
                Some(120) => counts[5] += 1,
                Some(130) => counts[6] += 1,
                _ => {}
            }
        } else if named("FRID").is_some() {
            counts[2] += 1;
        }
    }
    let mut file = record(b'L', &[]);
    file.extend(identification(counts));
    file.extend(parameters());
    for fields in &records {
        file.extend(record(b'D', fields));
    }
    let _ = chart_compiler::s57::read_cell(&file, None, &[]);
});
