//! Records that are well formed as a file, applied as an update to a small cell. The input is a run
//! of fields, each a tag, a length and that many bytes; the tag byte's top bit starts a new record.

#![no_main]

use libfuzzer_sys::fuzz_target;

const UNIT_END: u8 = 0x1f;
const FIELD_END: u8 = 0x1e;
const TAGS: [&str; 14] = [
    "VRID", "ATTV", "VRPC", "VRPT", "SGCC", "SG2D", "SG3D", "FRID", "FOID", "ATTF", "FFPC", "FFPT",
    "FSPC", "FSPT",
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

/// The `DSID` record of a base cell (purpose 1) or an update (purpose 2), with the given counts.
fn identification(purpose: u8, update: &str, counts: [u32; 8]) -> Vec<u8> {
    let mut id = vec![10, 1, 0, 0, 0, purpose, 5];
    for text in ["XX5FUZZ.000", "1", update] {
        id.extend(text.bytes());
        id.push(UNIT_END);
    }
    id.extend(b"202601012026010103.1");
    id.extend([1, UNIT_END, UNIT_END, purpose, 38, 2, UNIT_END]);
    let mut structure = vec![2, 1, 1];
    for count in counts {
        structure.extend(count.to_le_bytes());
    }
    record(b'D', &[("DSID", id), ("DSSI", structure)])
}

/// Two nodes, two edges between them and an area on the edges.
fn base() -> Vec<u8> {
    let mut file = record(b'L', &[]);
    file.extend(identification(1, "0", [0, 0, 1, 0, 0, 2, 2, 0]));
    let mut parameters = vec![20, 1, 0, 0, 0, 2, 16, 12];
    parameters.extend(12_000_u32.to_le_bytes());
    parameters.extend([1, 1, 1, 1]);
    parameters.extend(10_000_000_u32.to_le_bytes());
    parameters.extend(10_u32.to_le_bytes());
    parameters.push(UNIT_END);
    file.extend(record(b'D', &[("DSPM", parameters)]));
    let point = |y: i32, x: i32| [y.to_le_bytes(), x.to_le_bytes()].concat();
    for (id, at) in [(1, point(0, 0)), (2, point(1000, 1000))] {
        let name = vec![120, id, 0, 0, 0, 1, 0, 1];
        file.extend(record(b'D', &[("VRID", name), ("SG2D", at)]));
    }
    for (id, from, to, via) in [(1, 1, 2, point(0, 1000)), (2, 2, 1, point(1000, 0))] {
        let name = vec![130, id, 0, 0, 0, 1, 0, 1];
        let ends = vec![
            120, from, 0, 0, 0, 255, 255, 1, 255, 120, to, 0, 0, 0, 255, 255, 2, 255,
        ];
        file.extend(record(
            b'D',
            &[("VRID", name), ("VRPT", ends), ("SG2D", via)],
        ));
    }
    let name = vec![100, 1, 0, 0, 0, 3, 2, 42, 0, 1, 0, 1];
    let identifier = vec![38, 2, 1, 0, 0, 0, 1, 0];
    let spatial = vec![130, 1, 0, 0, 0, 1, 1, 2, 130, 2, 0, 0, 0, 1, 1, 2];
    file.extend(record(
        b'D',
        &[("FRID", name), ("FOID", identifier), ("FSPT", spatial)],
    ));
    file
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
    // Counted as DSSI counts them, so that the counts do not turn the update away first.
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
    file.extend(identification(2, "1", counts));
    for fields in &records {
        file.extend(record(b'D', fields));
    }
    let update = chart_compiler::s57::Update {
        number: 1,
        bytes: Some(&file),
        checksum: None,
    };
    let read = chart_compiler::s57::read_cell(&base(), None, &[update]);
    assert!(
        read.is_ok(),
        "an update never refuses a sound base: {read:?}"
    );
});
