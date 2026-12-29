//! Records that are well formed as a file, applied as an update to a small S-101 cell. The input
//! is a run of fields, each a tag, a length and that many bytes; the tag byte's top bit starts a new
//! record.

#![no_main]

use libfuzzer_sys::fuzz_target;

const UNIT_END: u8 = 0x1f;
const FIELD_END: u8 = 0x1e;
const TAGS: [&str; 20] = [
    "IRID", "PRID", "MRID", "CRID", "CCID", "SRID", "FRID", "ATTR", "INAS", "C2IT", "C3IL", "COCC",
    "SECC", "SEGH", "C2IL", "PTAS", "CUCO", "RIAS", "SPAS", "FASC",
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

/// The `DSID` record of the file of an edition and update, with its counts and code tables.
fn identification(update: &str, counts: [u32; 7]) -> Vec<u8> {
    let mut id = vec![10, 1, 0, 0, 0];
    for text in [
        "S-100 Part 10a",
        "5.2.0",
        "INT.IHO.S-101.2.0",
        "2.0",
        "1",
        "101FUZZ.000",
        "A test",
    ] {
        id.extend(text.bytes());
        id.push(UNIT_END);
    }
    id.extend(b"20260101EN");
    id.push(UNIT_END);
    id.push(UNIT_END);
    id.extend(update.bytes());
    id.push(UNIT_END);
    id.push(14);
    let mut structure = vec![0; 24];
    for factor in [10_000_000_u32, 10_000_000, 100] {
        structure.extend(factor.to_le_bytes());
    }
    for count in counts {
        structure.extend(count.to_le_bytes());
    }
    let codes = |name: &str| {
        let mut table = name.as_bytes().to_vec();
        table.extend([UNIT_END, 1, 0]);
        table
    };
    record(
        b'D',
        &[
            ("DSID", id),
            ("DSSI", structure),
            ("ATCS", codes("colour")),
            ("ITCS", codes("SpatialQuality")),
            ("FTCS", codes("DepthArea")),
        ],
    )
}

/// The coordinate reference system, two points, a curve between them and back, and an area on it.
fn base() -> Vec<u8> {
    let mut file = record(b'L', &[]);
    file.extend(identification("1.0", [0, 1, 0, 1, 0, 1, 1]));
    let mut header = vec![1, 1, 1];
    header.extend(b"WGS84\x1f4326\x1f");
    header.extend([2, UNIT_END]);
    file.extend(record(
        b'D',
        &[("CSID", vec![15, 1, 0, 0, 0, 1]), ("CRSH", header)],
    ));
    let name = |kind: u8| vec![kind, 1, 0, 0, 0, 1, 0, 1];
    let tuples = |list: &[i32]| -> Vec<u8> { list.iter().flat_map(|v| v.to_le_bytes()).collect() };
    file.extend(record(
        b'D',
        &[("PRID", name(110)), ("C2IT", tuples(&[0, 0]))],
    ));
    let ends = vec![110, 1, 0, 0, 0, 3];
    file.extend(record(
        b'D',
        &[
            ("CRID", name(120)),
            ("PTAS", ends),
            ("SEGH", vec![4]),
            ("C2IL", tuples(&[0, 0, 0, 100, 100, 100, 0, 0])),
        ],
    ));
    file.extend(record(
        b'D',
        &[
            ("SRID", name(130)),
            ("RIAS", vec![120, 1, 0, 0, 0, 1, 1, 1]),
        ],
    ));
    let feature = vec![100, 1, 0, 0, 0, 1, 0, 1, 0, 1];
    let mut spatial = vec![130, 1, 0, 0, 0, 1];
    spatial.extend([255; 8]);
    spatial.push(1);
    file.extend(record(
        b'D',
        &[
            ("FRID", feature),
            ("FOID", vec![38, 2, 1, 0, 0, 0, 1, 0]),
            ("SPAS", spatial),
        ],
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
    let mut counts = [0; 7];
    for fields in &records {
        let identifiers = ["IRID", "PRID", "MRID", "CRID", "CCID", "SRID", "FRID"];
        for (count, wanted) in counts.iter_mut().zip(identifiers) {
            *count += u32::from(fields.iter().any(|(tag, _)| *tag == wanted));
        }
    }
    let mut file = record(b'L', &[]);
    file.extend(identification("1.1", counts));
    for fields in &records {
        file.extend(record(b'D', fields));
    }
    let update = chart_compiler::s57::Update {
        number: 1,
        bytes: Some(&file),
        checksum: None,
    };
    let read = chart_compiler::s101::read_cell(&base(), None, &[update]);
    assert!(
        read.is_ok(),
        "an update never refuses a sound base: {read:?}"
    );
});
