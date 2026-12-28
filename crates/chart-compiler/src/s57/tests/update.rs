//! SPEC-0186, criteria 1 to 9 and 11: update files applied to a base cell.

use chart::model::{Behind, Staleness, Value};

use super::build::{self, CONNECTED, CellFile, EDGE, FT, Feature, ISOLATED, UT, Vector};
use super::*;

const INSERT: u8 = 1;
const DELETE: u8 = 2;
const MODIFY: u8 = 3;

/// A field's tag and bytes.
type Raw = (&'static str, Vec<u8>);

fn ended(mut data: Vec<u8>) -> Vec<u8> {
    data.push(FT);
    data
}

fn name(kind: u8, id: u32) -> Vec<u8> {
    let mut name = vec![kind];
    name.extend(id.to_le_bytes());
    name
}

fn record(fields: &[Raw]) -> Vec<u8> {
    let mut all: Vec<(&str, &[u8])> = vec![("0001", &[7, 0, FT])];
    all.extend(fields.iter().map(|(tag, data)| (*tag, data.as_slice())));
    build::record(b'D', &all)
}

fn vrid(kind: u8, id: u32, version: u16, instruction: u8) -> Raw {
    let mut data = name(kind, id);
    data.extend(version.to_le_bytes());
    data.push(instruction);
    ("VRID", ended(data))
}

fn frid(id: u32, primitive: u8, class: u16, version: u16, instruction: u8) -> Raw {
    let mut data = name(100, id);
    data.extend([primitive, 2]);
    data.extend(class.to_le_bytes());
    data.extend(version.to_le_bytes());
    data.push(instruction);
    ("FRID", ended(data))
}

fn foid(number: u32) -> Raw {
    let mut data = 550_u16.to_le_bytes().to_vec();
    data.extend(number.to_le_bytes());
    data.extend([1, 0]);
    ("FOID", ended(data))
}

fn attributes(tag: &'static str, list: &[(u16, &str)]) -> Raw {
    let mut data = Vec::new();
    for (code, text) in list {
        data.extend(code.to_le_bytes());
        data.extend(text.bytes());
        data.push(UT);
    }
    (tag, ended(data))
}

/// A control field: instruction, index from 1 and count.
fn control(tag: &'static str, instruction: u8, index: u16, count: u16) -> Raw {
    let mut data = vec![instruction];
    data.extend(index.to_le_bytes());
    data.extend(count.to_le_bytes());
    (tag, ended(data))
}

#[allow(clippy::cast_possible_truncation)]
fn scaled(value: f64, factor: u32) -> [u8; 4] {
    ((value * f64::from(factor)).round() as i32).to_le_bytes()
}

fn sg2d(points: &[(f64, f64)]) -> Raw {
    let mut data = Vec::new();
    for &(latitude, longitude) in points {
        data.extend(scaled(latitude, build::COMF));
        data.extend(scaled(longitude, build::COMF));
    }
    ("SG2D", ended(data))
}

fn sg3d(points: &[(f64, f64, f64)]) -> Raw {
    let mut data = Vec::new();
    for &(latitude, longitude, depth) in points {
        data.extend(scaled(latitude, build::COMF));
        data.extend(scaled(longitude, build::COMF));
        data.extend(scaled(depth, build::SOMF));
    }
    ("SG3D", ended(data))
}

fn fspt(pointers: &[(u32, u8, u8, u8)]) -> Raw {
    let mut data = Vec::new();
    for &(id, orientation, usage, mask) in pointers {
        data.extend(name(EDGE, id));
        data.extend([orientation, usage, mask]);
    }
    ("FSPT", ended(data))
}

fn vrpt(ends: &[(u32, u8)]) -> Raw {
    let mut data = Vec::new();
    for &(node, topology) in ends {
        data.extend(name(CONNECTED, node));
        data.extend([255, 255, topology, 255]);
    }
    ("VRPT", ended(data))
}

fn ffpt(links: &[(u32, u8)]) -> Raw {
    let mut data = Vec::new();
    for &(number, relation) in links {
        data.extend(550_u16.to_le_bytes());
        data.extend(number.to_le_bytes());
        data.extend([1, 0, relation, UT]);
    }
    ("FFPT", ended(data))
}

/// An update file being built. Without records it is a cancellation or a new edition notice.
#[derive(Clone)]
pub(crate) struct Change {
    pub(crate) number: u32,
    pub(crate) exchange_purpose: u8,
    pub(crate) file: &'static str,
    pub(crate) agency: u16,
    pub(crate) edition: &'static str,
    pub(crate) miscount: u32,
    pub(crate) records: Vec<Vec<u8>>,
}

pub(crate) fn change(number: u32, records: &[&[Raw]]) -> Change {
    Change {
        number,
        exchange_purpose: 2,
        file: "XX5TEST1",
        agency: 550,
        edition: "3",
        miscount: 0,
        records: records.iter().map(|fields| record(fields)).collect(),
    }
}

impl Change {
    pub(crate) fn bytes(&self) -> Vec<u8> {
        let mut id = vec![10];
        id.extend(1_u32.to_le_bytes());
        id.extend([self.exchange_purpose, 5]);
        let file = format!("{}.{:03}", self.file, self.number);
        for text in [file.as_str(), self.edition, &self.number.to_string()] {
            id.extend(text.bytes());
            id.push(UT);
        }
        let day = 1 + self.number % 28;
        id.extend(format!("        202612{day:02}03.1").bytes());
        id.extend([1, UT, UT, 2]);
        id.extend(self.agency.to_le_bytes());
        id.extend([UT, FT]);
        // Counts of features, isolated and connected nodes and edges, from the records.
        let mut counts = [0_u32; 8];
        for record in &self.records {
            let has = |tag: &[u8]| record.windows(4).position(|w| w == tag);
            if has(b"FRID").is_some() {
                counts[2] += 1;
            } else if has(b"VRID").is_some() {
                let area: usize = std::str::from_utf8(&record[12..17])
                    .unwrap()
                    .parse()
                    .unwrap();
                match record[area + 3] {
                    ISOLATED => counts[4] += 1,
                    CONNECTED => counts[5] += 1,
                    _ => counts[6] += 1,
                }
            }
        }
        counts[2] += self.miscount;
        let mut structure = vec![2, 1, 1];
        for count in counts {
            structure.extend(count.to_le_bytes());
        }
        structure.push(FT);
        let mut records = vec![build::record(
            b'D',
            &[("0001", &[1, 0, FT]), ("DSID", &id), ("DSSI", &structure)],
        )];
        records.extend(self.records.iter().cloned());
        build::file(&records)
    }
}

/// A square of water with a depth area on it, and two soundings.
pub(crate) fn base() -> CellFile {
    let mut cell = CellFile::default();
    cell.node(CONNECTED, 1, 48.0, -123.0);
    cell.node(CONNECTED, 2, 48.1, -122.9);
    cell.edge(1, 1, 2, &[(48.0, -122.9)]);
    cell.edge(2, 2, 1, &[(48.1, -123.0)]);
    cell.vectors.push(Vector {
        kind: ISOLATED,
        id: 9,
        soundings: vec![(48.02, -122.98, 3.0), (48.03, -122.97, 4.0)],
        instruction: 1,
        ..Vector::default()
    });
    cell.feature(Feature {
        primitive: 3,
        class: 42,
        attributes: vec![(87, "1.8"), (88, "5.4"), (116, "old")],
        spatial: vec![(EDGE, 1, 1, 1, 2), (EDGE, 2, 1, 1, 2)],
        ..Feature::default()
    });
    cell.feature(Feature {
        primitive: 1,
        class: 129,
        spatial: vec![(ISOLATED, 9, 255, 255, 255)],
        ..Feature::default()
    });
    cell
}

fn apply(cell: &CellFile, changes: &[Change]) -> Read {
    try_apply(cell, changes).unwrap()
}

fn try_apply(cell: &CellFile, changes: &[Change]) -> Result<Read, Refusal> {
    let files: Vec<Vec<u8>> = changes.iter().map(Change::bytes).collect();
    let updates: Vec<Update<'_>> = changes
        .iter()
        .zip(&files)
        .map(|(change, bytes)| Update {
            number: change.number,
            bytes: Some(bytes),
            checksum: None,
        })
        .collect();
    read_cell(&cell.bytes(), None, &updates)
}

/// The content of two reads is the same, whatever their headers say of updates.
fn assert_holds(read: &Read, expected: &CellFile) {
    let expected = read_cell(&expected.bytes(), None, &[]).unwrap().cell;
    assert_eq!(read.cell.nodes(), expected.nodes());
    assert_eq!(read.cell.edges(), expected.edges());
    assert_eq!(read.cell.sounding_groups(), expected.sounding_groups());
    assert_eq!(read.cell.features(), expected.features());
}

fn behind(read: &Read) -> Option<(u32, Staleness)> {
    read.cell
        .header()
        .behind
        .map(|Behind { next, why }| (next, why))
}

/// Renames the area, so that a test can see whether an update was applied.
pub(crate) fn rename(number: u32, version: u16, text: &'static str) -> Change {
    change(
        number,
        &[&[
            frid(1, 3, 42, version, MODIFY),
            foid(1),
            attributes("ATTF", &[(116, text)]),
        ]],
    )
}

fn named(read: &Read) -> &str {
    &read.cell.features()[0].attributes[0].text
}

#[test]
fn features_and_nodes_are_inserted_and_deleted() {
    let update = change(
        1,
        &[
            &[vrid(ISOLATED, 20, 1, INSERT), sg2d(&[(48.05, -122.95)])],
            &[
                frid(3, 1, 159, 1, INSERT),
                foid(3),
                attributes("ATTF", &[(87, "2")]),
                (
                    "FSPT",
                    ended([name(ISOLATED, 20), vec![255, 255, 255]].concat()),
                ),
            ],
            &[frid(2, 1, 129, 2, DELETE)],
            &[vrid(ISOLATED, 9, 2, DELETE)],
        ],
    );
    let read = apply(&base(), std::slice::from_ref(&update));
    let mut expected = base();
    expected.vectors.pop();
    expected.features.pop();
    expected.node(ISOLATED, 20, 48.05, -122.95);
    expected.features.push(Feature {
        id: 3,
        number: 3,
        primitive: 1,
        class: 159,
        attributes: vec![(87, "2")],
        spatial: vec![(ISOLATED, 20, 255, 255, 255)],
        instruction: 1,
        ..Feature::default()
    });
    assert_holds(&read, &expected);
    let header = read.cell.header();
    assert_eq!((header.update, header.issued), (1, (2026, 12, 2)));
    assert_eq!(behind(&read), None);
    assert_eq!(read.warnings, []);
}

#[test]
fn attributes_are_added_replaced_and_removed() {
    let update = change(
        1,
        &[&[
            frid(1, 3, 42, 2, MODIFY),
            foid(1),
            attributes(
                "ATTF",
                &[
                    (87, "2.5"),
                    (88, "\x7f"),
                    (116, "new"),
                    (133, "9000"),
                    (117, "\x7f"),
                ],
            ),
        ]],
    );
    let read = apply(&base(), &[update]);
    let area = &read.cell.features()[0];
    assert_eq!(area.values.depth_from, Value::Given(2.5));
    assert!(matches!(area.values.depth_to, Value::Absent));
    assert!(matches!(area.values.scale_minimum, Value::Given(9000)));
    assert_eq!(named(&read), "new");
    assert_eq!(area.attributes.len(), 1);
}

/// The area of `base` with these pointers, read after `control` and `pointers` are applied.
fn repointed(
    spatial: &[(u32, u8, u8, u8)],
    control_field: Raw,
    pointers: &[(u32, u8, u8, u8)],
) -> (Read, CellFile) {
    let mut cell = base();
    cell.edge(3, 1, 2, &[(48.0, -122.8)]);
    cell.features[0].spatial = spatial
        .iter()
        .map(|&(id, o, u, m)| (EDGE, id, o, u, m))
        .collect();
    let mut fields = vec![frid(1, 3, 42, 2, MODIFY), foid(1), control_field];
    if !pointers.is_empty() {
        fields.push(fspt(pointers));
    }
    let read = apply(&cell, &[change(1, &[&fields])]);
    (read, cell)
}

#[test]
fn spatial_pointers_change_as_their_control_field_says() {
    // Out along edge 3 and back along edge 2, in place of edge 1: at the start.
    let ring = [(1, 1, 1, 2), (2, 1, 1, 2)];
    let other = [(3, 1, 1, 2), (2, 1, 1, 2)];
    let (read, mut cell) = repointed(&ring, control("FSPC", MODIFY, 1, 1), &[other[0]]);
    cell.features[0].spatial = vec![(EDGE, 3, 1, 1, 2), (EDGE, 2, 1, 1, 2)];
    assert_holds(&read, &cell);
    // Deleted and inserted: at the end.
    let (read, mut cell) = repointed(&[ring[0], ring[1]], control("FSPC", DELETE, 2, 1), &[]);
    assert_eq!(behind(&read), Some((1, Staleness::Damaged)), "open ring");
    cell.features[0].spatial = vec![(EDGE, 1, 1, 1, 2), (EDGE, 2, 1, 1, 2)];
    assert_holds(&read, &cell);
    // Three edges as a line; one is taken from the middle and one put at the end.
    let mut lines = base();
    lines.features[0].primitive = 2;
    lines.features[0].class = 43;
    lines.edge(3, 1, 2, &[(48.0, -122.8)]);
    let update = change(
        1,
        &[&[
            frid(1, 2, 43, 2, MODIFY),
            foid(1),
            control("FSPC", INSERT, 3, 1),
            fspt(&[(3, 1, 255, 2)]),
        ]],
    );
    let shorter = change(
        2,
        &[&[
            frid(1, 2, 43, 3, MODIFY),
            foid(1),
            control("FSPC", DELETE, 2, 2),
        ]],
    );
    let mut cell = lines.clone();
    cell.features[0].spatial = vec![(EDGE, 1, 1, 1, 2)];
    assert_holds(&apply(&lines, &[update.clone(), shorter]), &cell);
}

#[test]
fn coordinates_and_soundings_change_as_sgcc_says() {
    let update = change(
        1,
        &[
            // Insert before the only point, then replace it, then take the first away.
            &[
                vrid(EDGE, 1, 2, MODIFY),
                control("SGCC", INSERT, 1, 1),
                sg2d(&[(48.01, -122.99)]),
            ],
            &[
                vrid(EDGE, 1, 3, MODIFY),
                control("SGCC", MODIFY, 2, 1),
                sg2d(&[(48.0, -122.91)]),
            ],
            &[vrid(EDGE, 1, 4, MODIFY), control("SGCC", DELETE, 1, 1)],
            &[
                vrid(ISOLATED, 9, 2, MODIFY),
                control("SGCC", INSERT, 3, 1),
                sg3d(&[(48.04, -122.96, 5.0)]),
            ],
            &[vrid(ISOLATED, 9, 3, MODIFY), control("SGCC", DELETE, 1, 1)],
            &[
                vrid(CONNECTED, 2, 2, MODIFY),
                control("SGCC", MODIFY, 1, 1),
                sg2d(&[(48.11, -122.9)]),
            ],
        ],
    );
    let read = apply(&base(), &[update]);
    let mut expected = base();
    expected.vectors[1].points = vec![(48.11, -122.9)];
    expected.vectors[2].points = vec![(48.0, -122.91)];
    expected.vectors[4].soundings = vec![(48.03, -122.97, 4.0), (48.04, -122.96, 5.0)];
    assert_holds(&read, &expected);
}

#[test]
fn a_straight_edge_takes_points_without_sgcc_and_ends_change_with_vrpc() {
    let mut straight = base();
    straight.vectors[2].points = Vec::new();
    let update = change(1, &[&[vrid(EDGE, 1, 2, MODIFY), sg2d(&[(48.0, -122.9)])]]);
    assert_holds(&apply(&straight, std::slice::from_ref(&update)), &base());
    // An edge with points does not.
    assert_eq!(
        behind(&apply(&base(), &[update])),
        Some((1, Staleness::Damaged))
    );
    let mut three = base();
    three.node(CONNECTED, 5, 48.0, -123.0);
    let update = change(
        1,
        &[
            &[
                vrid(EDGE, 1, 2, MODIFY),
                control("VRPC", MODIFY, 1, 1),
                vrpt(&[(5, 1)]),
            ],
            &[
                vrid(EDGE, 2, 2, MODIFY),
                control("VRPC", MODIFY, 2, 1),
                vrpt(&[(5, 2)]),
            ],
        ],
    );
    let read = apply(&three, &[update]);
    let mut expected = three.clone();
    expected.vectors[2].ends[0] = (CONNECTED, 5, 1);
    expected.vectors[3].ends[1] = (CONNECTED, 5, 2);
    assert_holds(&read, &expected);
}

#[test]
fn feature_pointers_change_as_ffpc_says() {
    let insert = change(
        1,
        &[&[
            frid(1, 3, 42, 2, MODIFY),
            foid(1),
            control("FFPC", INSERT, 1, 2),
            ffpt(&[(2, 2), (2, 3)]),
        ]],
    );
    let edit = change(
        2,
        &[
            &[
                frid(1, 3, 42, 3, MODIFY),
                foid(1),
                control("FFPC", MODIFY, 2, 1),
                ffpt(&[(2, 1)]),
            ],
            &[
                frid(1, 3, 42, 4, MODIFY),
                foid(1),
                control("FFPC", DELETE, 1, 1),
            ],
        ],
    );
    let read = apply(&base(), &[insert, edit]);
    let mut expected = base();
    expected.features[0].links = vec![(2, 1)];
    assert_holds(&read, &expected);
}

#[test]
fn updates_apply_in_order() {
    let read = apply(&base(), &[rename(1, 2, "one"), rename(2, 3, "two")]);
    assert_eq!(named(&read), "two");
    assert_eq!(read.cell.header().update, 2);
}

fn stopped(second: Option<Change>, why: Staleness) {
    let first = rename(1, 2, "one");
    let third = rename(3, 4, "three");
    let files = (
        first.bytes(),
        second.as_ref().map(Change::bytes),
        third.bytes(),
    );
    let updates = [
        Update {
            number: 1,
            bytes: Some(&files.0),
            checksum: None,
        },
        Update {
            number: second.as_ref().map_or(2, |change| change.number),
            bytes: files.1.as_deref(),
            checksum: None,
        },
        Update {
            number: 3,
            bytes: Some(&files.2),
            checksum: None,
        },
    ];
    let read = read_cell(&base().bytes(), None, &updates).unwrap();
    assert_eq!(behind(&read), Some((2, why)));
    assert_eq!(read.cell.header().update, 1);
    assert_eq!(named(&read), "one");
}

#[test]
fn an_update_that_cannot_be_applied_leaves_the_cell_behind_it() {
    stopped(None, Staleness::Missing);
    stopped(Some(rename(3, 3, "x")), Staleness::Sequence);
    stopped(Some(rename(1, 3, "x")), Staleness::Sequence);
    let mut other = rename(2, 3, "x");
    other.file = "XX5OTHER";
    stopped(Some(other), Staleness::OtherCell);
    let mut agency = rename(2, 3, "x");
    agency.agency = 1;
    stopped(Some(agency), Staleness::OtherCell);
    let mut edition = rename(2, 3, "x");
    edition.edition = "2";
    stopped(Some(edition), Staleness::OtherCell);
    let mut newer = change(2, &[]);
    newer.edition = "4";
    stopped(Some(newer), Staleness::NewEdition);
    let mut base_file = rename(2, 3, "x");
    base_file.exchange_purpose = 1;
    stopped(Some(base_file), Staleness::Damaged);
    // A newer edition that carries records is not a notice.
    let mut wrong = rename(2, 3, "x");
    wrong.edition = "4";
    stopped(Some(wrong), Staleness::OtherCell);
}

#[test]
fn a_checksum_or_bytes_that_do_not_fit_stop_the_updates() {
    let bytes = rename(1, 2, "one").bytes();
    let wrong = Update {
        number: 1,
        bytes: Some(&bytes),
        checksum: Some(0),
    };
    let read = read_cell(&base().bytes(), None, &[wrong]).unwrap();
    assert_eq!(behind(&read), Some((1, Staleness::Checksum)));
    let junk = Update {
        number: 1,
        bytes: Some(b"junk"),
        checksum: None,
    };
    let read = read_cell(&base().bytes(), None, &[junk]).unwrap();
    assert_eq!(behind(&read), Some((1, Staleness::Damaged)));
    assert!(matches!(
        read.warnings[..],
        [Warning::UpdateRejected { update: 1, .. }]
    ));
}

#[test]
fn each_damage_refuses_the_whole_update() {
    // A sound record first, so that a half-applied update would show.
    let sound: &[Raw] = &[
        frid(1, 3, 42, 2, MODIFY),
        foid(1),
        attributes("ATTF", &[(116, "new")]),
    ];
    let area = |version, rest: &[Raw]| {
        let mut fields = vec![frid(1, 3, 42, version, MODIFY), foid(1)];
        fields.extend_from_slice(rest);
        fields
    };
    let cases: Vec<(Vec<Raw>, Damage)> = vec![
        (
            vec![frid(1, 3, 42, 1, INSERT), foid(1)],
            Damage::DuplicateName,
        ),
        (
            vec![vrid(ISOLATED, 40, 2, INSERT), sg2d(&[(1.0, 1.0)])],
            Damage::Version,
        ),
        (vec![frid(7, 3, 42, 2, MODIFY), foid(7)], Damage::Target),
        (vec![vrid(EDGE, 70, 2, DELETE)], Damage::Target),
        (area(2, &[]), Damage::Version),
        (area(9, &[]), Damage::Version),
        (vec![frid(1, 3, 43, 3, MODIFY), foid(1)], Damage::Field),
        (vec![frid(1, 2, 42, 3, MODIFY), foid(1)], Damage::Field),
        (vec![frid(1, 3, 42, 3, MODIFY), foid(8)], Damage::Field),
        (vec![frid(1, 3, 42, 3, DELETE), foid(1)], Damage::Field),
        (vec![frid(1, 3, 42, 3, 4), foid(1)], Damage::Field),
        (area(3, &[fspt(&[(1, 1, 1, 2)])]), Damage::Control),
        (
            area(3, &[control("FSPC", MODIFY, 3, 1), fspt(&[(1, 1, 1, 2)])]),
            Damage::Control,
        ),
        (
            area(3, &[control("FSPC", MODIFY, 1, 2), fspt(&[(1, 1, 1, 2)])]),
            Damage::Control,
        ),
        (
            area(3, &[control("FSPC", INSERT, 4, 1), fspt(&[(1, 1, 1, 2)])]),
            Damage::Control,
        ),
        (area(3, &[control("FSPC", DELETE, 2, 2)]), Damage::Control),
        (area(3, &[control("FSPC", DELETE, 0, 1)]), Damage::Control),
        (
            area(3, &[control("FSPC", DELETE, 1, 1), fspt(&[(1, 1, 1, 2)])]),
            Damage::Control,
        ),
        (area(3, &[control("FSPC", 4, 1, 1)]), Damage::Control),
        (vec![vrid(EDGE, 1, 2, DELETE)], Damage::Pointer),
        (vec![vrid(CONNECTED, 1, 2, DELETE)], Damage::Pointer),
        (
            vec![vrid(EDGE, 1, 2, MODIFY), sg2d(&[(1.0, 1.0)])],
            Damage::Control,
        ),
        (
            vec![
                vrid(EDGE, 1, 2, MODIFY),
                control("SGCC", MODIFY, 1, 1),
                sg2d(&[(91.0, 1.0)]),
            ],
            Damage::Coordinate,
        ),
        (
            vec![vrid(EDGE, 1, 2, MODIFY), ("DSPM", vec![FT])],
            Damage::Field,
        ),
    ];
    for (fields, expected) in cases {
        let update = change(1, &[sound, &fields]);
        let read = apply(&base(), &[update]);
        assert_eq!(behind(&read), Some((1, Staleness::Damaged)), "{fields:?}");
        assert_holds(&read, &base());
        let [
            Warning::UpdateRejected {
                why: Refusal::Damaged { damage, .. },
                ..
            },
        ] = read.warnings[..]
        else {
            panic!("{fields:?}: {:?}", read.warnings);
        };
        assert_eq!(damage, expected, "{fields:?}");
    }
    let mut miscounted = change(1, &[sound]);
    miscounted.miscount = 1;
    let read = apply(&base(), &[miscounted]);
    assert_eq!(behind(&read), Some((1, Staleness::Damaged)));
    assert_holds(&read, &base());
}

#[test]
fn a_cancellation_refuses_the_cell() {
    let mut cancelled = change(2, &[]);
    cancelled.edition = "0";
    assert_eq!(
        try_apply(&base(), &[rename(1, 2, "one"), cancelled.clone()]),
        Err(Refusal::Cancelled)
    );
    // Also when an update before it cannot be applied.
    assert_eq!(
        try_apply(&base(), &[rename(1, 9, "bad"), cancelled.clone()]),
        Err(Refusal::Cancelled)
    );
    // Another cell's cancellation does not withdraw this one.
    cancelled.file = "XX5OTHER";
    cancelled.number = 1;
    let read = apply(&base(), &[cancelled]);
    assert_eq!(behind(&read), Some((1, Staleness::OtherCell)));
}

#[test]
fn a_reissued_base_passes_over_the_updates_it_holds() {
    let mut cell = base();
    cell.dsid.update = "2";
    // The first two do not apply to this base, and one of them is not there.
    let third = rename(3, 2, "three").bytes();
    let updates = [
        Update {
            number: 1,
            bytes: Some(b"old"),
            checksum: None,
        },
        Update {
            number: 2,
            bytes: None,
            checksum: None,
        },
        Update {
            number: 3,
            bytes: Some(&third),
            checksum: None,
        },
    ];
    let read = read_cell(&cell.bytes(), None, &updates).unwrap();
    assert_eq!(behind(&read), None);
    assert_eq!(read.cell.header().update, 3);
    assert_eq!(named(&read), "three");
}

#[test]
fn an_edge_grown_without_end_is_refused_rather_than_worked_through() {
    // A record holds under 100 KB, so a long list is one that updates have grown: here by 8,000
    // points at a time, each time in front of all the others.
    let points = vec![(48.0, -122.9); 8_000];
    let records: Vec<Vec<Raw>> = (0..160_u16)
        .map(|i| {
            vec![
                vrid(EDGE, 1, i + 2, MODIFY),
                control("SGCC", INSERT, 1, 8_000),
                sg2d(&points),
            ]
        })
        .collect();
    let records: Vec<&[Raw]> = records.iter().map(Vec::as_slice).collect();
    let read = apply(&base(), &[change(1, &records)]);
    assert_eq!(behind(&read), Some((1, Staleness::Damaged)));
    assert_holds(&read, &base());
}

#[test]
fn any_damaged_byte_leaves_an_answer_and_the_same_one() {
    let cell = base().bytes();
    let update = rename(1, 2, "one").bytes();
    for index in 0..update.len() {
        let mut changed = update.clone();
        changed[index] ^= 0x55;
        let updates = [Update {
            number: 1,
            bytes: Some(&changed),
            checksum: None,
        }];
        let first = read_cell(&cell, None, &updates);
        assert_eq!(first, read_cell(&cell, None, &updates), "byte {index}");
    }
}

#[test]
fn an_update_that_leaves_soundings_beside_a_position_is_damaged() {
    let mut cell = base();
    cell.node(ISOLATED, 30, 48.05, -122.95);
    let update = change(
        1,
        &[&[
            vrid(ISOLATED, 30, 2, MODIFY),
            control("SGCC", INSERT, 1, 1),
            sg3d(&[(48.05, -122.95, 9.0)]),
        ]],
    );
    let read = apply(&cell, &[update]);
    assert_eq!(behind(&read), Some((1, Staleness::Damaged)));
    assert_holds(&read, &cell);
}

#[test]
fn a_change_of_every_kind_works_at_the_start_the_middle_and_the_end() {
    let points = |at: &[f64]| -> Vec<(f64, f64)> { at.iter().map(|&x| (48.0, x)).collect() };
    let mut cell = base();
    cell.vectors[2].points = points(&[-122.9, -122.8, -122.7]);
    let edit = |version, instruction, index, value: &[f64]| {
        let mut fields = vec![
            vrid(EDGE, 1, version, MODIFY),
            control("SGCC", instruction, index, 1),
        ];
        if !value.is_empty() {
            fields.push(sg2d(&points(value)));
        }
        fields
    };
    let records = [
        edit(2, MODIFY, 2, &[-122.81]),
        edit(3, INSERT, 2, &[-122.85]),
        edit(4, INSERT, 5, &[-122.6]),
        edit(5, DELETE, 3, &[]),
        edit(6, DELETE, 4, &[]),
        edit(7, MODIFY, 3, &[-122.71]),
    ];
    let records: Vec<&[Raw]> = records.iter().map(Vec::as_slice).collect();
    let read = apply(&cell, &[change(1, &records)]);
    cell.vectors[2].points = points(&[-122.9, -122.85, -122.71]);
    assert_holds(&read, &cell);
}

/// The base with 10,000 points on its first edge, and 3,000 changes that add a point at `index`
/// and take it away again.
fn worked_edge(index: u16) -> (CellFile, Change) {
    let mut cell = base();
    cell.vectors[2].points = vec![(48.0, -122.9); 10_000];
    let records: Vec<Vec<Raw>> = (0..3_000_u16)
        .map(|i| {
            let add = i % 2 == 0;
            let instruction = if add { INSERT } else { DELETE };
            let mut fields = vec![
                vrid(EDGE, 1, i + 2, MODIFY),
                control("SGCC", instruction, index, 1),
            ];
            if add {
                fields.push(sg2d(&[(48.0, -122.9)]));
            }
            fields
        })
        .collect();
    let records: Vec<&[Raw]> = records.iter().map(Vec::as_slice).collect();
    let update = change(1, &records);
    (cell, update)
}

#[test]
fn a_long_edge_can_be_changed_thousands_of_times() {
    for index in [1, 10_001] {
        let (cell, update) = worked_edge(index);
        let read = apply(&cell, &[update]);
        assert_eq!(behind(&read), None, "{index}");
        assert_holds(&read, &cell);
    }
}

#[test]
fn a_long_list_of_attributes_rewritten_without_end_is_refused() {
    let text = "1";
    let many: Vec<(u16, &str)> = (1_000..9_000).map(|code| (code, text)).collect();
    let mut records = vec![vec![
        frid(1, 3, 42, 2, MODIFY),
        foid(1),
        attributes("ATTF", &many),
    ]];
    records.extend((0..10_000_u16).map(|i| {
        vec![
            frid(1, 3, 42, i + 3, MODIFY),
            foid(1),
            attributes("ATTF", &[(1_000, "2")]),
        ]
    }));
    let records: Vec<&[Raw]> = records.iter().map(Vec::as_slice).collect();
    let read = apply(&base(), &[change(1, &records)]);
    assert_eq!(behind(&read), Some((1, Staleness::Damaged)));
}

/// An update that moves the end of the first edge to another node, or back.
fn open_ring(number: u32, version: u16, node: u32) -> Change {
    change(
        number,
        &[&[
            vrid(EDGE, 1, version, MODIFY),
            control("VRPC", MODIFY, 2, 1),
            vrpt(&[(node, 2)]),
        ]],
    )
}

#[test]
fn the_cell_stops_before_the_update_that_leaves_it_unreadable() {
    let mut cell = base();
    cell.node(CONNECTED, 5, 48.2, -122.8);
    let updates = [
        rename(1, 2, "one"),
        open_ring(2, 2, 5),
        rename(3, 3, "three"),
    ];
    let read = apply(&cell, &updates);
    assert_eq!(behind(&read), Some((2, Staleness::Damaged)));
    assert_eq!(read.cell.header().update, 1);
    assert_eq!(named(&read), "one");
    // What a later update puts right was never wrong in the cell that is read.
    let read = apply(&cell, &[open_ring(1, 2, 5), open_ring(2, 3, 2)]);
    assert_eq!(behind(&read), None);
    assert_holds(&read, &cell);
}

#[test]
fn a_control_field_with_no_entries_or_an_unknown_instruction_is_damaged() {
    for field in [control("FSPC", 4, 1, 1), control("FSPC", MODIFY, 1, 0)] {
        let mut fields = vec![frid(1, 3, 42, 2, MODIFY), foid(1), field];
        if fields[2].1[3] != 0 {
            fields.push(fspt(&[(1, 1, 1, 2)]));
        }
        let read = apply(&base(), &[change(1, &[&fields])]);
        assert!(matches!(
            read.warnings[..],
            [Warning::UpdateRejected {
                why: Refusal::Damaged {
                    damage: Damage::Control,
                    ..
                },
                ..
            }]
        ));
    }
}
