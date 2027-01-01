//! SPEC-0207, criteria 1 to 8, on base and update files built here.

use chart::model::{Behind, Staleness, Value};

use super::*;
use crate::s57::Update;

const INSERT: u8 = 1;
const DELETE: u8 = 2;
const MODIFY: u8 = 3;

/// An attribute change: name, index, parent's place (from 1), instruction and value.
type C = (&'static str, u16, u16, u8, &'static str);

/// A base cell: a depth area over the square, a sounding group, a lateral buoy at point 5 and a
/// pile with a complex attribute, which has information about its position.
fn base() -> Built {
    let mut built = Built::new();
    square(&mut built);
    built.composite(1, &(1..=4).map(|c| (CURVE, c, 1)).collect::<Vec<_>>());
    built.surface(1, &[(COMPOSITE, 1, 1, 1)]);
    built.soundings(1, &[(50, 50, 1000), (60, 60, 2000)]);
    built.point(5, 10, 10);
    built.feature(
        1,
        "DepthArea",
        &[
            ("depthRangeMinimumValue", 1, 0, "5"),
            ("depthRangeMaximumValue", 1, 0, "10"),
        ],
        &[(SURFACE, 1, 1)],
    );
    built.feature(2, "Sounding", &[], &[(MULTI, 1, 255)]);
    built.feature(
        3,
        "Pile",
        &[
            ("featureName", 1, 0, ""),
            ("name", 1, 1, "first"),
            ("colour", 1, 0, "1"),
            ("colour", 2, 0, "2"),
        ],
        &[(POINT, 5, 255)],
    );
    built
}

/// An update of the base, numbered `number`.
struct Change {
    file: Built,
}

impl Change {
    fn new(number: u32) -> Self {
        let mut file = Built::new();
        file.edition = Box::leak(format!("3.{number}").into_boxed_str());
        Self { file }
    }

    fn head(kind: u8, id: u32, version: u16, instruction: u8) -> Vec<u8> {
        F::default().u8(kind).u32(id).u16(version).u8(instruction).0
    }

    /// A spatial record; `counted` is its place in the header's counts.
    fn spatial(
        &mut self,
        counted: usize,
        tag: &'static str,
        kind: u8,
        id: u32,
        version: u16,
        instruction: u8,
    ) {
        self.file.counts[counted] += 1;
        let head = Self::head(kind, id, version, instruction);
        self.file.records.push(vec![(tag, head)]);
    }

    fn feature(&mut self, id: u32, class: &'static str, version: u16, instruction: u8) {
        self.file.counts[6] += 1;
        let code = index_of(&mut self.file.features, class);
        let head = F::default()
            .u8(FEATURE)
            .u32(id)
            .u16(code)
            .u16(version)
            .u8(instruction)
            .0;
        self.file.records.push(vec![("FRID", head)]);
    }

    fn add(&mut self, tag: &'static str, bytes: F) {
        self.file.add(tag, bytes.0);
    }

    fn attributes(&mut self, list: &[C]) {
        let bytes = list
            .iter()
            .fold(F::default(), |f, &(name, index, parent, how, value)| {
                f.u16(index_of(&mut self.file.attributes, name))
                    .u16(index)
                    .u16(parent)
                    .u8(how)
                    .text(value)
            });
        self.add("ATTR", bytes);
    }

    fn control(&mut self, tag: &'static str, instruction: u8, index: u16, count: u16) {
        self.add(tag, F::default().u8(instruction).u16(index).u16(count));
    }
}

fn read_with(base: &Built, changes: &[&Change]) -> Result<Read, Refusal> {
    let files: Vec<(u32, Vec<u8>)> = changes
        .iter()
        .map(|c| {
            let number = c.file.edition.split_once('.').unwrap().1.parse().unwrap();
            (number, c.file.bytes())
        })
        .collect();
    let updates: Vec<Update<'_>> = files
        .iter()
        .map(|(number, bytes)| Update {
            number: *number,
            bytes: Some(bytes),
            checksum: None,
        })
        .collect();
    read_cell(&base.bytes(), None, &updates)
}

/// The first attribute of the feature with the path.
fn attribute<'a>(read: &'a Read, feature: usize, path: &str) -> Option<&'a str> {
    read.cell.features()[feature]
        .attributes
        .iter()
        .find(|a| matches!(&a.code, Code::Name(name) if &**name == path))
        .map(|a| a.text.as_str())
}

#[test]
fn records_are_inserted_deleted_and_modified() {
    // Criteria 1 and 4: the update names its classes and attributes with other numbers.
    let mut change = Change::new(3);
    change.spatial(1, "PRID", POINT, 6, 1, INSERT);
    change.add("C2IT", F::default().i32(20).i32(30));
    change.feature(4, "Obstruction", 1, INSERT);
    change.add("FOID", F::default().u16(550).u32(4).u16(1));
    change.attributes(&[("valueOfSounding", 1, 0, INSERT, "3.5")]);
    change.add(
        "SPAS",
        F::default()
            .u8(POINT)
            .u32(6)
            .u8(255)
            .u32(u32::MAX)
            .u32(u32::MAX)
            .u8(1),
    );
    change.feature(3, "Pile", 2, DELETE);
    change.spatial(1, "PRID", POINT, 5, 2, DELETE);
    change.feature(1, "DepthArea", 2, MODIFY);
    change.attributes(&[("depthRangeMinimumValue", 1, 0, MODIFY, "2")]);
    let read = read_with(&base(), &[&change]).unwrap();

    let header = read.cell.header();
    assert_eq!((header.edition, header.update), (3, 3));
    assert_eq!(header.behind, None);
    let features = read.cell.features();
    let classes: Vec<Class> = features.iter().map(|f| f.class).collect();
    assert_eq!(
        classes,
        [Class::DepthArea, Class::Soundings, Class::Obstruction]
    );
    assert_eq!(features[0].values.depth_from, Value::Given(2.0));
    assert_eq!(features[0].values.depth_to, Value::Given(10.0));
    assert!(matches!(features[2].geometry, Geometry::Point(_)));
    assert!(read.warnings.is_empty(), "{:?}", read.warnings);
}

#[test]
fn attributes_change_inside_complex_and_repeated_ones() {
    // Criterion 2.
    let mut change = Change::new(3);
    change.feature(3, "Pile", 2, MODIFY);
    change.attributes(&[
        ("featureName", 1, 0, MODIFY, ""),
        ("name", 1, 1, DELETE, ""),
        ("colour", 1, 0, INSERT, "3"),
        ("colour", 2, 0, DELETE, ""),
        ("status", 1, 0, INSERT, "7"),
    ]);
    let read = read_with(&base(), &[&change]).unwrap();
    assert_eq!(read.cell.header().behind, None);
    // The complex attribute lost its only part.
    assert_eq!(attribute(&read, 2, "featureName"), None);
    assert_eq!(attribute(&read, 2, "featureName.name"), None);
    // Inserted first, then the old first one (now second) is deleted.
    assert_eq!(attribute(&read, 2, "colour"), Some("3"));
    assert_eq!(attribute(&read, 2, "colour[2]"), Some("2"));
    assert_eq!(attribute(&read, 2, "status"), Some("7"));
}

#[test]
fn soundings_edges_components_and_rings_change_at_their_places() {
    // Criterion 3.
    let mut change = Change::new(3);
    change.spatial(2, "MRID", MULTI, 1, 2, MODIFY);
    change.control("COCC", INSERT, 2, 1);
    change.add("C3IL", F::default().u8(1).i32(55).i32(55).i32(1500));
    // A point added to the first side, whose ends stay.
    change.spatial(3, "CRID", CURVE, 1, 2, MODIFY);
    change.control("SECC", MODIFY, 1, 1);
    change.add("SEGH", F::default().u8(4));
    change.control("COCC", INSERT, 2, 1);
    change.add("C2IL", F::default().i32(-5).i32(50));
    // A hole, made of an inserted point and curve, and the composite that now holds them in order.
    change.spatial(1, "PRID", POINT, 9, 1, INSERT);
    change.add("C2IT", F::default().i32(10).i32(10));
    change.spatial(3, "CRID", CURVE, 9, 1, INSERT);
    change.add(
        "PTAS",
        F::default().u8(POINT).u32(9).u8(1).u8(POINT).u32(9).u8(2),
    );
    change.add("SEGH", F::default().u8(4));
    change.add(
        "C2IL",
        F::default()
            .i32(10)
            .i32(10)
            .i32(10)
            .i32(20)
            .i32(20)
            .i32(20)
            .i32(10)
            .i32(10),
    );
    change.spatial(5, "SRID", SURFACE, 1, 2, MODIFY);
    change.add("RIAS", F::default().u8(CURVE).u32(9).u8(2).u8(2).u8(1));
    let read = read_with(&base(), &[&change]).unwrap();
    assert_eq!(read.cell.header().behind, None, "{:?}", read.warnings);
    let depths: Vec<f64> = read.cell.sounding_groups()[0]
        .soundings
        .iter()
        .map(|s| s.depth)
        .collect();
    assert_eq!(depths, [10.0, 15.0, 20.0]);
    assert_eq!(read.cell.edges()[0].between.len(), 1);
    let Geometry::Area { holes, .. } = &read.cell.features()[0].geometry else {
        panic!();
    };
    assert_eq!(holes.len(), 1);

    // The component list of a composite curve: the last two sides give way to a new one.
    let mut across = Change::new(4);
    across.spatial(3, "CRID", CURVE, 10, 1, INSERT);
    across.add(
        "PTAS",
        F::default().u8(POINT).u32(3).u8(1).u8(POINT).u32(1).u8(2),
    );
    across.add("SEGH", F::default().u8(4));
    across.add("C2IL", F::default().i32(100).i32(100).i32(0).i32(0));
    across.spatial(4, "CCID", COMPOSITE, 1, 2, MODIFY);
    across.control("CCOC", MODIFY, 3, 1);
    across.add("CUCO", F::default().u8(CURVE).u32(10).u8(1));
    across.spatial(4, "CCID", COMPOSITE, 1, 3, MODIFY);
    across.control("CCOC", DELETE, 4, 1);
    let read = read_with(&base(), &[&change, &across]).unwrap();
    assert_eq!(read.cell.header().behind, None, "{:?}", read.warnings);
    assert_eq!(read.cell.header().update, 4);
    let Geometry::Area { outer, .. } = &read.cell.features()[0].geometry else {
        panic!();
    };
    assert_eq!(outer.len(), 3);
}

#[test]
fn each_reason_to_be_behind_stops_at_the_update_before_it() {
    // Criterion 5.
    let good = || {
        let mut change = Change::new(3);
        change.feature(1, "DepthArea", 2, MODIFY);
        change.attributes(&[("depthRangeMinimumValue", 1, 0, MODIFY, "2")]);
        change
    };
    let behind = |why, next| Some(Behind { next, why });
    let state = |changes: &[&Change]| {
        let read = read_with(&base(), changes).unwrap();
        (read.cell.header().update, read.cell.header().behind)
    };
    // One left out.
    assert_eq!(
        state(&[&Change::new(4)]),
        (2, behind(Staleness::Sequence, 3))
    );
    let mut other = Change::new(4);
    other.file.edition = "4.4";
    assert_eq!(
        state(&[&good(), &other]),
        (3, behind(Staleness::NewEdition, 4))
    );
    let mut version = Change::new(4);
    version.feature(1, "DepthArea", 5, MODIFY);
    assert_eq!(
        state(&[&good(), &version]),
        (3, behind(Staleness::Damaged, 4))
    );
    // Absent, and a wrong checksum.
    let base = base();
    for (bytes, checksum, why) in [
        (None, None, Staleness::Missing),
        (Some(good().file.bytes()), Some(1), Staleness::Checksum),
    ] {
        let update = Update {
            number: 3,
            bytes: bytes.as_deref(),
            checksum,
        };
        let read = read_cell(&base.bytes(), None, &[update]).unwrap();
        assert_eq!(read.cell.header().behind, behind(why, 3));
    }
}

#[test]
fn a_damaged_update_changes_nothing() {
    // Criterion 6: a sound change first, then each way to be wrong.
    let damage: [fn(&mut Change); 9] = [
        // A record that is not there.
        |c| c.feature(9, "DepthArea", 2, DELETE),
        // A changed class.
        |c| c.feature(3, "Pontoon", 2, MODIFY),
        // A list changed without saying where.
        |c| {
            c.spatial(2, "MRID", MULTI, 1, 2, MODIFY);
            c.add("C3IL", F::default().u8(1).i32(1).i32(1).i32(1));
        },
        // A place past the end.
        |c| {
            c.spatial(2, "MRID", MULTI, 1, 2, MODIFY);
            c.control("COCC", DELETE, 3, 1);
        },
        // A point that a curve still uses.
        |c| c.spatial(1, "PRID", POINT, 1, 2, DELETE),
        // Fewer records than declared.
        |c| c.file.counts[6] += 1,
        // Another datum for the soundings.
        |c| c.file.datum = "12",
        // A deletion that says more than the name.
        |c| {
            c.feature(3, "Pile", 2, DELETE);
            c.add("FOID", F::default().u16(550).u32(3).u16(1));
        },
        // A new record that is not of the first version.
        |c| {
            c.spatial(1, "PRID", POINT, 9, 2, INSERT);
            c.add("C2IT", F::default().i32(1).i32(1));
        },
    ];
    for (which, wrong) in damage.iter().enumerate() {
        let mut change = Change::new(3);
        change.feature(1, "DepthArea", 2, MODIFY);
        change.attributes(&[("depthRangeMinimumValue", 1, 0, MODIFY, "2")]);
        wrong(&mut change);
        let read = read_with(&base(), &[&change]).unwrap();
        let header = read.cell.header();
        assert_eq!(header.update, 2, "{which}");
        assert_eq!(
            header.behind.map(|b| b.why),
            Some(Staleness::Damaged),
            "{which}"
        );
        assert_eq!(
            read.cell.features()[0].values.depth_from,
            Value::Given(5.0),
            "{which}"
        );
        assert!(
            read.warnings
                .iter()
                .any(|w| matches!(w, Warning::UpdateRejected { update: 3, .. })),
            "{which}"
        );
    }
}

#[test]
fn a_cancelled_cell_is_refused_and_a_reissue_is_passed_over() {
    // Criteria 7 and 8.
    let mut cancel = Change::new(3);
    cancel.file.edition = "0.3";
    assert_eq!(read_with(&base(), &[&cancel]), Err(Refusal::Cancelled));

    // Updates 1 and 2 are in the base already.
    let read = read_with(&base(), &[&Change::new(2), &Change::new(3)]).unwrap();
    assert_eq!(read.cell.header().update, 3);
    assert_eq!(read.cell.header().behind, None);
}

#[test]
fn information_associations_masks_segments_and_later_composites_change() {
    // Criteria 1 to 3.
    let mut base = base();
    base.information(
        1,
        "SpatialQuality",
        &[("qualityOfHorizontalMeasurement", 1, 0, "4")],
    );
    base.point(8, 70, 70);
    base.inas(1);
    base.composite(2, &[(CURVE, 4, 1)]);
    base.feature(5, "Obstruction", &[], &[(POINT, 8, 255)]);
    base.feature(6, "Pile", &[], &[(COMPOSITE, 2, 1)]);

    let mut change = Change::new(3);
    change.spatial(0, "IRID", INFORMATION, 1, 2, MODIFY);
    let class = index_of(&mut change.file.informations, "SpatialQuality");
    change.file.records.last_mut().unwrap()[0].1 = F::default()
        .u8(INFORMATION)
        .u32(1)
        .u16(class)
        .u16(2)
        .u8(MODIFY)
        .0;
    change.attributes(&[("qualityOfHorizontalMeasurement", 1, 0, MODIFY, "5")]);
    // The obstruction and the pile are linked, and the pile's line is masked.
    change.feature(5, "Obstruction", 2, MODIFY);
    let association = index_of(&mut change.file.associations, "StructureEquipment");
    let role = index_of(&mut change.file.roles, "supports");
    change.add(
        "FASC",
        F::default()
            .u8(FEATURE)
            .u32(6)
            .u16(association)
            .u16(role)
            .u8(INSERT),
    );
    change.feature(6, "Pile", 2, MODIFY);
    change.add("MASK", F::default().u8(CURVE).u32(4).u8(2).u8(INSERT));
    // A composite written later, which the older one comes to use.
    change.spatial(4, "CCID", COMPOSITE, 3, 1, INSERT);
    change.add("CUCO", F::default().u8(CURVE).u32(3).u8(1));
    change.spatial(4, "CCID", COMPOSITE, 2, 2, MODIFY);
    change.control("CCOC", INSERT, 1, 1);
    change.add("CUCO", F::default().u8(COMPOSITE).u32(3).u8(1));
    // A segment added after the only one of the second side.
    change.spatial(3, "CRID", CURVE, 2, 2, MODIFY);
    change.control("SECC", INSERT, 2, 1);
    change.add("SEGH", F::default().u8(4));
    let out_and_back = [100, 100, 150, 50, 100, 100];
    change.add(
        "C2IL",
        out_and_back.iter().fold(F::default(), |f, &v| f.i32(v)),
    );
    // Two words on the segments of one record are not allowed.
    change.control("SECC", DELETE, 1, 1);
    let read = read_with(&base, &[&change]).unwrap();
    assert_eq!(read.cell.header().update, 2);
    change.file.records.last_mut().unwrap().pop();
    let read = read_with(&base, &[&change]).unwrap();
    assert_eq!(read.cell.header().behind, None, "{:?}", read.warnings);
    let features = read.cell.features();
    assert_eq!(features[3].links.len(), 1);
    assert_eq!(features[3].links[0].role.as_deref(), Some("theEquipment"));
    let Geometry::Lines(lines) = &features[4].geometry else {
        panic!();
    };
    assert_eq!(lines.iter().map(Vec::len).sum::<usize>(), 2);
    assert!(lines.iter().flatten().any(|u| u.masked));
    let point = read.cell.nodes().last().unwrap();
    assert_eq!(point.quality.position, Value::Given(5));
    assert_eq!(read.cell.edges()[1].between.len(), 2);

    let mut shorter = Change::new(4);
    shorter.spatial(3, "CRID", CURVE, 2, 3, MODIFY);
    shorter.control("SECC", DELETE, 2, 1);
    let read = read_with(&base, &[&change, &shorter]).unwrap();
    assert_eq!(read.cell.header().behind, None, "{:?}", read.warnings);
    assert!(read.cell.edges()[1].between.is_empty());
}

#[test]
fn cut_and_changed_updates_do_not_panic() {
    // Criterion 9.
    let mut change = Change::new(3);
    change.spatial(2, "MRID", MULTI, 1, 2, MODIFY);
    change.control("COCC", INSERT, 2, 1);
    change.add("C3IL", F::default().u8(1).i32(55).i32(55).i32(1500));
    change.feature(3, "Pile", 2, MODIFY);
    change.attributes(&[
        ("featureName", 1, 0, MODIFY, ""),
        ("name", 1, 1, MODIFY, "second"),
    ]);
    let (base, bytes) = (base().bytes(), change.file.bytes());
    let read = |bytes: &[u8]| {
        let update = Update {
            number: 3,
            bytes: Some(bytes),
            checksum: None,
        };
        assert!(read_cell(&base, None, &[update]).is_ok());
    };
    for end in 0..bytes.len() {
        read(&bytes[..end]);
    }
    for at in 0..bytes.len() {
        for value in [0, 1, 2, 3, 0x1f, 0x7f, 0xff] {
            let mut changed = bytes.clone();
            changed[at] = value;
            let update = Update {
                number: 3,
                bytes: Some(&changed),
                checksum: None,
            };
            assert!(read_cell(&base, None, &[update]).is_ok(), "{at} {value}");
        }
    }
}

#[test]
fn entries_find_their_parent_among_all_of_its_name_until_the_field_is_done() {
    // Criterion 2: the first of two loses its last part and gains another in one field.
    let mut base = base();
    base.feature(
        4,
        "Pile",
        &[
            ("featureName", 1, 0, ""),
            ("name", 1, 1, "one"),
            ("featureName", 2, 0, ""),
            ("name", 1, 3, "two"),
        ],
        &[],
    );
    let mut change = Change::new(3);
    change.feature(4, "Pile", 2, MODIFY);
    change.attributes(&[
        ("featureName", 1, 0, MODIFY, ""),
        ("name", 1, 1, DELETE, ""),
        ("language", 1, 1, INSERT, "fra"),
    ]);
    let read = read_with(&base, &[&change]).unwrap();
    assert_eq!(read.cell.header().behind, None, "{:?}", read.warnings);
    assert_eq!(attribute(&read, 3, "featureName.language"), Some("fra"));
    assert_eq!(attribute(&read, 3, "featureName.name"), None);
    assert_eq!(attribute(&read, 3, "featureName[2].name"), Some("two"));
}

#[test]
fn an_association_changed_over_and_over_is_given_up() {
    // Criterion 9: each change looks through all the links of the feature.
    let mut base = base();
    base.feature(4, "Pile", &[], &[]);
    let link = |change: &mut Change, instruction: u8| {
        let association = index_of(&mut change.file.associations, "StructureEquipment");
        let role = index_of(&mut change.file.roles, "supports");
        change.add(
            "FASC",
            F::default()
                .u8(FEATURE)
                .u32(4)
                .u16(association)
                .u16(role)
                .u8(instruction),
        );
    };
    let mut change = Change::new(3);
    // Ten records add 8000 links, and ten more change them, as one record holds only so much.
    for version in 0..20 {
        change.feature(3, "Pile", version + 2, MODIFY);
        let instruction = if version < 10 { INSERT } else { MODIFY };
        for _ in 0..800 {
            link(&mut change, instruction);
        }
    }
    let read = read_with(&base, &[&change]).unwrap();
    assert_eq!(read.cell.header().update, 2);
    assert_eq!(
        read.cell.header().behind.map(|b| b.why),
        Some(Staleness::Damaged)
    );
}

/// The base with a hole in its area, a link and a mask to remove, and two points that say how
/// well they are placed.
fn rich() -> Built {
    let mut base = base();
    base.information(
        1,
        "SpatialQuality",
        &[("qualityOfHorizontalMeasurement", 1, 0, "4")],
    );
    base.point(9, 10, 20);
    base.curve(9, (9, 9), &[(10, 20), (10, 30), (20, 30), (10, 20)]);
    // The area again, now with the hole.
    base.surface(2, &[(COMPOSITE, 1, 1, 1), (CURVE, 9, 1, 2)]);
    base.point(8, 70, 70);
    base.inas(1);
    base.point(7, 80, 80);
    base.feature(5, "Obstruction", &[], &[(POINT, 8, 255)]);
    base.fasc(3, "StructureEquipment", "supports");
    base.feature(6, "LandArea", &[], &[(SURFACE, 2, 1)]);
    base.mask(1, 2);
    base
}

fn link(change: &mut Change, to: u32, instruction: u8) {
    let association = index_of(&mut change.file.associations, "StructureEquipment");
    let role = index_of(&mut change.file.roles, "supports");
    change.add(
        "FASC",
        F::default()
            .u8(FEATURE)
            .u32(to)
            .u16(association)
            .u16(role)
            .u8(instruction),
    );
}

fn inas(change: &mut Change, id: u32, instruction: u8) {
    let association = index_of(&mut change.file.associations, "SpatialAssociation");
    let role = index_of(&mut change.file.roles, "theQualityInformation");
    let bytes = F::default()
        .u8(INFORMATION)
        .u32(id)
        .u16(association)
        .u16(role)
        .u8(instruction);
    change.add("INAS", bytes);
}

fn spas(change: &mut Change, kind: u8, id: u32, instruction: u8) {
    change.add(
        "SPAS",
        F::default()
            .u8(kind)
            .u32(id)
            .u8(1)
            .u32(u32::MAX)
            .u32(u32::MAX)
            .u8(instruction),
    );
}

fn quality_at(read: &Read, latitude: i32) -> Value<u8> {
    let at = f64::from(latitude) * 1e-7;
    read.cell
        .nodes()
        .iter()
        .find(|n| (n.position.latitude_degrees() - at).abs() < 1e-9)
        .unwrap()
        .quality
        .position
        .clone()
}

#[test]
fn what_an_update_takes_away_is_gone() {
    // Criteria 1 and 3.
    let before = read_with(&rich(), &[]).unwrap();
    assert_eq!(before.cell.features()[3].links.len(), 1);
    assert_eq!(quality_at(&before, 70), Value::Given(4));
    assert_eq!(quality_at(&before, 80), Value::Absent);

    let mut change = Change::new(3);
    // The information moves from one point to the other, which also moves.
    change.spatial(1, "PRID", POINT, 8, 2, MODIFY);
    inas(&mut change, 1, DELETE);
    change.spatial(1, "PRID", POINT, 7, 2, MODIFY);
    change.add("C2IT", F::default().i32(90).i32(90));
    inas(&mut change, 1, INSERT);
    inas(&mut change, 1, MODIFY);
    change.feature(5, "Obstruction", 2, MODIFY);
    change.add("FOID", F::default().u16(550).u32(5).u16(1));
    spas(&mut change, POINT, 8, DELETE);
    spas(&mut change, POINT, 7, INSERT);
    link(&mut change, 3, MODIFY);
    link(&mut change, 3, DELETE);
    change.feature(6, "LandArea", 2, MODIFY);
    change.add("MASK", F::default().u8(CURVE).u32(1).u8(2).u8(DELETE));
    change.spatial(5, "SRID", SURFACE, 2, 2, MODIFY);
    change.add("RIAS", F::default().u8(CURVE).u32(9).u8(1).u8(2).u8(DELETE));
    // Records that change only what they are about.
    change.spatial(2, "MRID", MULTI, 1, 2, MODIFY);
    change.spatial(4, "CCID", COMPOSITE, 1, 2, MODIFY);
    let read = read_with(&rich(), &[&change]).unwrap();
    assert_eq!(read.cell.header().behind, None, "{:?}", read.warnings);

    assert_eq!(quality_at(&read, 70), Value::Absent);
    assert_eq!(quality_at(&read, 90), Value::Given(4));
    let features = read.cell.features();
    assert!(features[3].links.is_empty());
    let Geometry::Point(at) = features[3].geometry else {
        panic!();
    };
    let moved = read.cell.nodes()[at].position.latitude_degrees();
    assert!((moved - 9e-6).abs() < 1e-9);
    let Geometry::Area { outer, holes } = &features[4].geometry else {
        panic!();
    };
    assert!(holes.is_empty());
    assert!(outer.iter().all(|u| !u.masked));
}

#[test]
fn each_instruction_that_cannot_be_followed_damages_the_update() {
    // Criterion 6.
    let wrong: [fn(&mut Change); 12] = [
        // An instruction that is none of the three, and one for no entries.
        |c| {
            c.spatial(2, "MRID", MULTI, 1, 2, MODIFY);
            c.control("COCC", 4, 1, 1);
        },
        |c| {
            c.spatial(2, "MRID", MULTI, 1, 2, MODIFY);
            c.control("COCC", DELETE, 1, 0);
        },
        // Entries without a word on where they go.
        |c| {
            c.spatial(4, "CCID", COMPOSITE, 1, 2, MODIFY);
            c.add("CUCO", F::default().u8(CURVE).u32(1).u8(1));
        },
        // A ring that is neither outer nor inner.
        |c| {
            c.spatial(5, "SRID", SURFACE, 2, 2, MODIFY);
            c.add("RIAS", F::default().u8(CURVE).u32(9).u8(1).u8(3).u8(INSERT));
        },
        // Each list, told to remove or change what it does not hold.
        |c| {
            c.feature(6, "LandArea", 2, MODIFY);
            c.add("MASK", F::default().u8(CURVE).u32(1).u8(1).u8(DELETE));
        },
        |c| {
            c.feature(6, "LandArea", 2, MODIFY);
            c.add("MASK", F::default().u8(CURVE).u32(1).u8(3).u8(INSERT));
        },
        |c| {
            c.feature(5, "Obstruction", 2, MODIFY);
            link(c, 2, DELETE);
        },
        |c| {
            c.feature(5, "Obstruction", 2, MODIFY);
            link(c, 2, MODIFY);
        },
        |c| {
            c.feature(5, "Obstruction", 2, MODIFY);
            spas(c, POINT, 7, DELETE);
        },
        |c| {
            c.spatial(1, "PRID", POINT, 7, 2, MODIFY);
            inas(c, 1, DELETE);
        },
        // Another identifier for the feature.
        |c| {
            c.feature(5, "Obstruction", 2, MODIFY);
            c.add("FOID", F::default().u16(550).u32(55).u16(1));
        },
        // Fewer positions than the control says.
        |c| {
            c.spatial(2, "MRID", MULTI, 1, 2, MODIFY);
            c.control("COCC", INSERT, 1, 2);
            c.add("C3IL", F::default().u8(1).i32(1).i32(1).i32(1));
        },
    ];
    for (which, wrong) in wrong.iter().enumerate() {
        let mut change = Change::new(3);
        wrong(&mut change);
        let read = read_with(&rich(), &[&change]).unwrap();
        assert_eq!(read.cell.header().update, 2, "{which}");
        assert!(read.cell.header().behind.is_some(), "{which}");
    }
}

#[test]
fn a_warning_names_the_update_that_wrote_the_record() {
    // Criterion 1: an inserted feature and an inserted point with a value that cannot be read.
    let mut change = Change::new(3);
    change.spatial(1, "PRID", POINT, 6, 1, INSERT);
    change.add("C2IT", F::default().i32(20).i32(30));
    inas(&mut change, 1, INSERT);
    change.spatial(0, "IRID", INFORMATION, 1, 2, MODIFY);
    let class = index_of(&mut change.file.informations, "SpatialQuality");
    change.file.records.last_mut().unwrap()[0].1 = F::default()
        .u8(INFORMATION)
        .u32(1)
        .u16(class)
        .u16(2)
        .u8(MODIFY)
        .0;
    change.attributes(&[("qualityOfHorizontalMeasurement", 1, 0, MODIFY, "none")]);
    change.feature(9, "Obstruction", 1, INSERT);
    change.add("FOID", F::default().u16(550).u32(9).u16(1));
    change.attributes(&[("valueOfSounding", 1, 0, INSERT, "deep")]);
    spas(&mut change, POINT, 6, INSERT);
    let read = read_with(&rich(), &[&change]).unwrap();
    assert_eq!(read.cell.header().behind, None, "{:?}", read.warnings);
    let updates: Vec<u32> = read
        .warnings
        .iter()
        .filter_map(|w| match w {
            Warning::Unreadable { update, .. } => Some(*update),
            _ => None,
        })
        .collect();
    // The new point and the new feature; the point that was there already is the base file's.
    let of = |number| updates.iter().filter(|&&u| u == number).count();
    assert_eq!((of(3), of(0)), (2, 1), "{:?}", read.warnings);
}
