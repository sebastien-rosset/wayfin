//! SPEC-0185, criteria 1 to 9, 11 and 12: base cells.

use chart::model::{Class, Code, EdgeUse, Feature as Charted, Geometry, Value};
use geodesy::Position;

use super::build::{self, CONNECTED, CellFile, EDGE, FT, Feature, ISOLATED, UT, Vector};
use super::*;

fn at(latitude: f64, longitude: f64) -> Position {
    Position::from_degrees(latitude, longitude).unwrap()
}

fn read(cell: &CellFile) -> Read {
    read_cell(&cell.bytes(), None, &[]).unwrap()
}

fn refused(cell: &CellFile) -> Refusal {
    read_cell(&cell.bytes(), None, &[]).unwrap_err()
}

fn damage_of(cell: &CellFile) -> Damage {
    match refused(cell) {
        Refusal::Damaged { damage, .. } => damage,
        other => panic!("{other:?}"),
    }
}

/// An edge of an area: identifier, orientation, usage, mask.
fn along(id: u32, orientation: u8, usage: u8) -> (u8, u32, u8, u8, u8) {
    (EDGE, id, orientation, usage, 2)
}

fn point(kind: u8, id: u32) -> (u8, u32, u8, u8, u8) {
    (kind, id, 255, 255, 255)
}

fn used(edge: usize, reversed: bool) -> EdgeUse {
    EdgeUse {
        edge,
        reversed,
        data_limit: false,
        masked: false,
    }
}

/// A square of two edges between nodes 1 and 2, and a triangle hole on node 3.
fn water() -> CellFile {
    let mut cell = CellFile::default();
    cell.node(CONNECTED, 1, 48.0, -123.0);
    cell.node(CONNECTED, 2, 48.1, -122.9);
    cell.node(CONNECTED, 3, 48.04, -122.96);
    cell.edge(1, 1, 2, &[(48.0, -122.9)]);
    cell.edge(2, 2, 1, &[(48.1, -123.0)]);
    cell.edge(3, 3, 3, &[(48.06, -122.96), (48.04, -122.94)]);
    cell
}

fn depth_area(spatial: Vec<(u8, u32, u8, u8, u8)>) -> Feature {
    Feature {
        primitive: 3,
        class: 42,
        attributes: vec![(87, "1.8"), (88, "5.4")],
        spatial,
        ..Feature::default()
    }
}

fn features(read: &Read) -> &[Charted] {
    read.cell.features()
}

#[test]
fn the_cell_says_what_it_is() {
    let read = read(&water());
    let header = read.cell.header();
    assert_eq!(header.name, "XX5TEST1");
    assert_eq!((header.agency, header.edition, header.update), (550, 3, 0));
    assert_eq!(header.issued, (2026, 12, 2));
    assert_eq!(header.usage, Value::Given(5));
    assert_eq!(header.scale, Value::Given(12_000));
    assert_eq!(header.vertical_datum, Value::Given(16));
    assert_eq!(header.sounding_datum, Value::Given(12));
    assert!(read.warnings.is_empty());
}

#[test]
fn an_area_with_a_hole_is_read_with_its_values() {
    let mut cell = water();
    cell.feature(depth_area(vec![
        along(1, 1, 1),
        along(2, 1, 1),
        along(3, 1, 2),
    ]));
    let read = read(&cell);
    let [area] = features(&read) else { panic!() };
    assert_eq!(area.class, Class::DepthArea);
    assert_eq!(area.source, Code::Number(42));
    assert_eq!(
        (area.id.agency, area.id.number, area.id.subdivision),
        (550, 1, 1)
    );
    assert_eq!(area.values.depth_from, Value::Given(1.8));
    assert_eq!(area.values.depth_to, Value::Given(5.4));
    assert!(area.attributes.is_empty());
    let Geometry::Area { outer, holes } = &area.geometry else {
        panic!()
    };
    assert_eq!(
        read.cell.positions(outer),
        [
            at(48.0, -123.0),
            at(48.0, -122.9),
            at(48.1, -122.9),
            at(48.1, -123.0),
            at(48.0, -123.0)
        ]
    );
    assert_eq!(holes.len(), 1);
    assert_eq!(read.cell.positions(&holes[0]).len(), 4);
}

#[test]
fn an_edge_runs_either_way_and_keeps_its_marks() {
    let mut cell = water();
    // Both edges backwards, one cut by the data limit and one masked.
    cell.feature(depth_area(vec![(EDGE, 2, 2, 3, 2), (EDGE, 1, 2, 1, 1)]));
    let read = read(&cell);
    let Geometry::Area { outer, holes } = &features(&read)[0].geometry else {
        panic!()
    };
    assert!(holes.is_empty());
    assert_eq!(
        outer,
        &[
            EdgeUse {
                data_limit: true,
                ..used(1, true)
            },
            EdgeUse {
                masked: true,
                ..used(0, true)
            }
        ]
    );
    assert_eq!(
        read.cell.positions(outer),
        [
            at(48.0, -123.0),
            at(48.1, -123.0),
            at(48.1, -122.9),
            at(48.0, -122.9),
            at(48.0, -123.0)
        ]
    );
}

#[test]
fn a_line_is_joined_where_its_edges_meet_and_split_where_they_do_not() {
    let mut cell = water();
    cell.feature(Feature {
        primitive: 2,
        class: 30,
        spatial: vec![along(1, 1, 255), along(2, 1, 255), along(3, 1, 255)],
        ..Feature::default()
    });
    let read = read(&cell);
    assert_eq!(features(&read)[0].class, Class::Coastline);
    assert_eq!(
        features(&read)[0].geometry,
        Geometry::Lines(vec![
            vec![used(0, false), used(1, false)],
            vec![used(2, false)]
        ])
    );
}

#[test]
fn a_boundary_shared_by_many_features_is_held_once() {
    let mut cell = water();
    let long: Vec<(f64, f64)> = (0..1000)
        .map(|i| (48.2, -123.0 + f64::from(i) * 1e-5))
        .collect();
    cell.edge(4, 1, 2, &long);
    for _ in 0..200 {
        cell.feature(Feature {
            primitive: 2,
            class: 43,
            spatial: vec![along(4, 1, 255)],
            ..Feature::default()
        });
    }
    let read = read(&cell);
    assert_eq!(features(&read).len(), 200);
    let held: usize = read.cell.edges().iter().map(|e| e.between.len()).sum();
    assert_eq!(held, 1004);
}

#[test]
fn points_and_soundings_are_read() {
    let mut cell = CellFile::default();
    cell.node(ISOLATED, 1, 48.5, -122.5);
    cell.vectors[0].attributes = vec![(402, "4"), (401, "10")];
    cell.vectors.push(Vector {
        kind: ISOLATED,
        id: 2,
        soundings: vec![(48.1, -122.1, 3.4), (48.2, -122.2, -0.7)],
        instruction: 1,
        ..Vector::default()
    });
    cell.feature(Feature {
        primitive: 1,
        class: 153,
        attributes: vec![(179, "")],
        spatial: vec![point(ISOLATED, 1)],
        ..Feature::default()
    });
    cell.feature(Feature {
        primitive: 1,
        class: 129,
        spatial: vec![point(ISOLATED, 2)],
        ..Feature::default()
    });
    let read = read(&cell);
    let [rock, soundings] = features(&read) else {
        panic!()
    };
    assert_eq!(rock.class, Class::UnderwaterRock);
    // Written without a value: the depth is unknown, not absent and not zero.
    assert_eq!(rock.values.sounding_depth, Value::Unknown);
    let Geometry::Point(node) = rock.geometry else {
        panic!()
    };
    let node = &read.cell.nodes()[node];
    assert_eq!(node.position, at(48.5, -122.5));
    assert_eq!(node.quality.position, Value::Given(4));
    assert_eq!(node.quality.accuracy, Value::Given(10.0));
    assert_eq!(soundings.class, Class::Soundings);
    assert_eq!(soundings.geometry, Geometry::Soundings(vec![0]));
    let depths: Vec<_> = read.cell.sounding_groups()[0]
        .soundings
        .iter()
        .map(|s| (s.position, s.depth))
        .collect();
    assert_eq!(depths, [(at(48.1, -122.1), 3.4), (at(48.2, -122.2), -0.7)]);
}

#[test]
fn every_typed_attribute_reaches_its_value() {
    let mut cell = CellFile::default();
    cell.feature(Feature {
        primitive: 255,
        class: 500,
        attributes: vec![
            (87, "1"),
            (88, "2"),
            (174, "3"),
            (179, "4"),
            (181, "5"),
            (182, "6"),
            (183, "7"),
            (184, "8"),
            (98, "9"),
            (144, "10"),
            (401, "11"),
            (187, "3"),
            (125, "1,2"),
            (93, "2"),
            (185, "16"),
            (18, "1"),
            (72, "6"),
            (133, "45000"),
        ],
        ..Feature::default()
    });
    let read = read(&cell);
    let v = &features(&read)[0].values;
    let numbers = [
        &v.depth_from,
        &v.depth_to,
        &v.contour_depth,
        &v.sounding_depth,
        &v.vertical_clearance,
        &v.closed_clearance,
        &v.open_clearance,
        &v.safe_clearance,
        &v.horizontal_clearance,
        &v.sounding_accuracy,
        &v.position_accuracy,
    ];
    for (index, number) in numbers.iter().enumerate() {
        assert_eq!(**number, Value::Given(index as f64 + 1.0));
    }
    assert_eq!(v.water_level, Value::Given(3));
    assert_eq!(v.sounding_quality, Value::Given(vec![1, 2]));
    assert_eq!(v.exposition, Value::Given(2));
    assert_eq!(v.vertical_datum, Value::Given(16));
    assert_eq!(v.coverage_category, Value::Given(1));
    assert_eq!(v.zone_of_confidence, Value::Given(6));
    assert_eq!(v.scale_minimum, Value::Given(45_000));
    assert!(features(&read)[0].attributes.is_empty());
}

#[test]
fn a_value_that_cannot_be_read_is_unknown_with_a_warning() {
    let mut cell = CellFile::default();
    cell.feature(Feature {
        primitive: 255,
        class: 11,
        attributes: vec![(181, "high"), (185, "99")],
        ..Feature::default()
    });
    let read = read(&cell);
    let bridge = &features(&read)[0];
    assert_eq!(bridge.values.vertical_clearance, Value::Unknown);
    assert_eq!(bridge.values.vertical_datum, Value::Unknown);
    // The text is not lost.
    assert_eq!(bridge.written.len(), 2);
    assert_eq!(
        read.warnings,
        [
            Warning::Unreadable {
                update: 0,
                record: 3,
                attribute: 181
            },
            Warning::Unreadable {
                update: 0,
                record: 3,
                attribute: 185
            },
            Warning::Disallowed {
                update: 0,
                record: 3,
                attribute: 185
            }
        ]
    );
}

#[test]
fn an_unknown_class_and_attribute_are_kept() {
    let mut cell = CellFile::default();
    cell.node(ISOLATED, 1, 1.0, 2.0);
    cell.feature(Feature {
        primitive: 1,
        class: 17_000,
        attributes: vec![(9999, "Ole"), (116, "Ca\u{f1}on")],
        spatial: vec![point(ISOLATED, 1)],
        ..Feature::default()
    });
    let read = read(&cell);
    let other = &features(&read)[0];
    assert_eq!(other.class, Class::Other);
    assert_eq!(other.source, Code::Number(17_000));
    assert_eq!(other.geometry, Geometry::Point(0));
    assert_eq!(&*other.name, "17000");
    let written: Vec<_> = other
        .written
        .iter()
        .map(|a| (a.code.clone(), a.text.as_str(), a.national))
        .collect();
    assert_eq!(
        written,
        [
            (Code::Number(9999), "Ole", false),
            (Code::Number(116), "Ca\u{f1}on", false)
        ]
    );
}

#[test]
fn every_class_of_the_table_is_told_apart() {
    use Class as C;
    let table = [
        (42, C::DepthArea),
        (46, C::DredgedArea),
        (43, C::DepthContour),
        (129, C::Soundings),
        (71, C::Land),
        (30, C::Coastline),
        (153, C::UnderwaterRock),
        (159, C::Wreck),
        (86, C::Obstruction),
        (122, C::ShorelineConstruction),
        (95, C::Pontoon),
        (57, C::FloatingDock),
        (80, C::LogPond),
        (82, C::MarineFarm),
        (89, C::OilBarrier),
        (90, C::Pile),
        (65, C::Hulk),
        (98, C::Pylon),
        (38, C::Dam),
        (49, C::Dyke),
        (26, C::Causeway),
        (61, C::Gate),
        (79, C::LockBasin),
        (84, C::MooringFacility),
        (87, C::OffshorePlatform),
        (55, C::FishingFacility),
        (11, C::Bridge),
        (21, C::OverheadCable),
        (93, C::OverheadPipe),
        (34, C::Conveyor),
        (17, C::LateralBuoy),
        (14, C::CardinalBuoy),
        (16, C::IsolatedDangerBuoy),
        (18, C::SafeWaterBuoy),
        (19, C::SpecialBuoy),
        (7, C::LateralBeacon),
        (5, C::CardinalBeacon),
        (6, C::IsolatedDangerBeacon),
        (8, C::SafeWaterBeacon),
        (9, C::SpecialBeacon),
        (76, C::LightFloat),
        (77, C::LightVessel),
        (75, C::Light),
        (39, C::Daymark),
        (144, C::Topmark),
        (112, C::RestrictedArea),
        (4, C::AnchorageArea),
        (22, C::SubmarineCable),
        (20, C::CableArea),
        (94, C::SubmarinePipeline),
        (92, C::PipelineArea),
        (83, C::MilitaryPracticeArea),
        (27, C::CautionArea),
        (96, C::PrecautionaryArea),
        (51, C::Fairway),
        (40, C::DeepWaterRouteCentreline),
        (41, C::DeepWaterRoutePart),
        (152, C::TwoWayRoutePart),
        // SPEC-0230, criterion 1.
        (156, C::WaterTurbulence),
        (109, C::RecommendedTrack),
        (108, C::RecommendedCentreline),
        (85, C::NavigationLine),
        (148, C::TrafficLane),
        (149, C::TrafficRoundabout),
        (147, C::TrafficCrossing),
        (146, C::TrafficBoundary),
        (145, C::TrafficSeparationLine),
        (150, C::TrafficSeparationZone),
        (68, C::InshoreTrafficZone),
        (302, C::Coverage),
        (301, C::CompilationScale),
        (308, C::DataQuality),
        (154, C::UnsurveyedArea),
        (309, C::SoundingDatumArea),
        (312, C::VerticalDatumArea),
        (306, C::BuoyageSystem),
    ];
    let mut cell = CellFile::default();
    for (code, _) in table {
        cell.feature(Feature {
            primitive: 255,
            class: code,
            ..Feature::default()
        });
    }
    let read = read(&cell);
    for (charted, (code, class)) in features(&read).iter().zip(table) {
        assert_eq!(charted.class, class, "{code}");
    }
}

#[test]
fn features_that_share_an_identifier_are_kept_and_links_are_not_guessed() {
    let mut cell = CellFile::default();
    for number in [7, 7, 8] {
        cell.feature(Feature {
            number,
            primitive: 255,
            class: 75,
            ..Feature::default()
        });
    }
    cell.feature(Feature {
        primitive: 255,
        class: 400,
        links: vec![(8, 2), (7, 3), (99, 1)],
        ..Feature::default()
    });
    let read = read(&cell);
    assert_eq!(features(&read).len(), 4);
    let relations: Vec<_> = features(&read)[3]
        .links
        .iter()
        .map(|l| (l.target.number, l.association.as_deref(), l.role.as_deref()))
        .collect();
    assert_eq!(
        relations,
        [
            (8, Some("StructureEquipment"), Some("theEquipment")),
            (7, None, None),
            (99, Some("StructureEquipment"), Some("theStructure"))
        ]
    );
    assert_eq!(
        read.warnings,
        [
            Warning::LinkAmbiguous {
                update: 0,
                record: 6
            },
            Warning::LinkToNothing {
                update: 0,
                record: 6
            }
        ]
    );
}

#[test]
fn national_text_is_read_at_each_level() {
    for (level, bytes, text) in [
        (0, b"Sund".to_vec(), "Sund"),
        (1, vec![b'S', 0xF8], "S\u{f8}"),
        (2, vec![0x2D, 0x4E, b'S', 0], "\u{4e2d}S"),
    ] {
        let mut cell = CellFile::default();
        cell.dsid.national_level = level;
        cell.feature(Feature {
            primitive: 255,
            class: 75,
            national: vec![(301, bytes.clone()), (300, bytes)],
            ..Feature::default()
        });
        let read = read(&cell);
        let attributes = &features(&read)[0].attributes;
        assert_eq!(attributes.len(), 2, "level {level}");
        assert!(
            attributes.iter().all(|a| a.national && a.text == text),
            "level {level}"
        );
    }
}

#[test]
fn text_beyond_its_level_is_damage() {
    let mut cell = CellFile::default();
    cell.dsid.attribute_level = 0;
    cell.feature(Feature {
        primitive: 255,
        class: 75,
        attributes: vec![(116, "\u{f8}")],
        ..Feature::default()
    });
    assert_eq!(damage_of(&cell), Damage::Field);
}

#[test]
fn what_another_reader_reads_is_refused_as_such() {
    type Change = fn(&mut CellFile);
    let cases: [(Change, Unsupported); 7] = [
        (|c| c.dsid.edition = "03.0", Unsupported::Edition),
        (|c| c.dsid.product = 2, Unsupported::Product),
        (|c| c.dsid.exchange_purpose = 2, Unsupported::Revision),
        (|c| c.dspm.horizontal_datum = 1, Unsupported::Datum),
        (|c| c.dspm.depth_units = 2, Unsupported::Units),
        (|c| c.dspm.height_units = 2, Unsupported::Units),
        (|c| c.dspm.coordinate_units = 2, Unsupported::Units),
    ];
    for (change, why) in cases {
        let mut cell = water();
        change(&mut cell);
        assert_eq!(refused(&cell), Refusal::Unsupported(why));
    }
}

#[test]
fn each_kind_of_damage_refuses_the_cell() {
    type Change = fn(&mut CellFile);
    let cases: [(Change, Damage); 16] = [
        (|c| c.miscount = 1, Damage::Counts),
        (|c| c.dspm.comf = 0, Damage::Factor),
        (|c| c.dspm.somf = 0, Damage::Factor),
        (|c| c.node(CONNECTED, 1, 0.0, 0.0), Damage::DuplicateName),
        (|c| c.node(CONNECTED, 9, 90.5, 0.0), Damage::Coordinate),
        (|c| c.node(CONNECTED, 9, 0.0, 180.5), Damage::Coordinate),
        // An end that is not there, one end only, and an end that is not a connected node.
        (|c| c.edge(9, 1, 77, &[]), Damage::Pointer),
        (|c| c.vectors[3].ends.truncate(1), Damage::EndNode),
        (|c| c.vectors[3].ends[1].0 = ISOLATED, Damage::Pointer),
        (|c| c.features[0].spatial[0].1 = 77, Damage::Pointer),
        (|c| c.features[0].spatial[0].0 = CONNECTED, Damage::Pointer),
        // A ring that does not close, and two outer rings.
        (|c| c.features[0].spatial.truncate(1), Damage::Ring),
        (|c| c.features[0].spatial[2].3 = 1, Damage::Ring),
        (|c| c.features[0].spatial.clear(), Damage::Pointer),
        (|c| c.features[0].primitive = 9, Damage::Field),
        (|c| c.features[0].attributes.push((87, "2")), Damage::Field),
    ];
    for (index, (change, damage)) in cases.into_iter().enumerate() {
        let mut cell = water();
        cell.feature(depth_area(vec![
            along(1, 1, 1),
            along(2, 1, 1),
            along(3, 1, 2),
        ]));
        change(&mut cell);
        assert_eq!(damage_of(&cell), damage, "case {index}");
    }
}

#[test]
fn two_feature_records_with_one_name_refuse_the_cell() {
    let mut cell = water();
    cell.feature(depth_area(vec![along(1, 1, 1), along(2, 1, 1)]));
    cell.feature(depth_area(vec![along(1, 1, 1), along(2, 1, 1)]));
    cell.features[1].id = cell.features[0].id;
    assert_eq!(damage_of(&cell), Damage::DuplicateName);
}

/// A square of water with one depth area on it.
fn charted() -> CellFile {
    let mut cell = water();
    cell.feature(depth_area(vec![along(1, 1, 1), along(2, 1, 1)]));
    cell
}

#[test]
fn a_field_the_reader_does_not_know_refuses_the_cell() {
    // Passing over it could lose a depth, or the points of a boundary.
    for tag in ["ATTX", "AR2D", "ARCC", "SG2X"] {
        let mut feature = charted();
        feature.features[0].extra = vec![(tag, vec![FT])];
        assert_eq!(damage_of(&feature), Damage::Field, "{tag}");
        let mut vector = charted();
        vector.vectors[3].extra = vec![(tag, vec![FT])];
        assert_eq!(damage_of(&vector), Damage::Field, "{tag}");
    }
    let mut record = charted();
    record.extra = vec![build::record(
        b'D',
        &[("0001", &[9, 0, FT]), ("CATD", &[FT])],
    )];
    assert_eq!(damage_of(&record), Damage::Field);
}

#[test]
fn a_field_or_header_record_written_twice_refuses_the_cell() {
    let mut twice = charted();
    twice.features[0].extra = vec![("ATTF", vec![FT])];
    assert_eq!(damage_of(&twice), Damage::Field);
    let mut points = charted();
    points.vectors[3].extra = vec![("SG2D", vec![FT])];
    assert_eq!(damage_of(&points), Damage::Field);
    let mut header = charted();
    header.extra = vec![build::record(
        b'D',
        &[("0001", &[9, 0, FT]), ("DSPM", &[0; 23])],
    )];
    assert!(matches!(refused(&header), Refusal::Damaged { .. }));
    let mut again = charted();
    let bytes = again.bytes();
    // The parameter record, a second time.
    let records = iso8211::records(&bytes).unwrap();
    let dspm = records[2].iter().find(|f| f.tag == b"DSPM").unwrap();
    let mut data = dspm.data.to_vec();
    data.push(FT);
    again.extra = vec![build::record(
        b'D',
        &[("0001", &[9, 0, FT]), ("DSPM", &data)],
    )];
    assert_eq!(damage_of(&again), Damage::Field);
}

#[test]
fn each_mandatory_record_is_missed() {
    for tag in ["DSID", "DSSI", "DSPM"] {
        let mut cell = charted();
        cell.omit = vec![tag];
        assert_eq!(damage_of(&cell), Damage::MissingRecord, "{tag}");
    }
}

#[test]
fn a_vector_record_holds_points_or_soundings_and_an_edge_only_points() {
    let mut node = charted();
    node.vectors[0].soundings = vec![(48.0, -123.0, 2.0)];
    assert_eq!(damage_of(&node), Damage::Field);
    let mut edge = charted();
    edge.vectors[3].soundings = vec![(48.0, -123.0, 2.0)];
    assert_eq!(damage_of(&edge), Damage::Field);
}

#[test]
fn position_quality_written_twice_refuses_and_unreadable_warns() {
    for attributes in [vec![(401, "500"), (401, "1")], vec![(402, "4"), (402, "1")]] {
        let mut cell = charted();
        cell.vectors[0].attributes = attributes;
        assert_eq!(damage_of(&cell), Damage::Field);
    }
    for code in [401, 402] {
        let mut cell = charted();
        cell.vectors[0].attributes = vec![(code, "x")];
        let read = read(&cell);
        let quality = &read.cell.nodes()[0].quality;
        assert!(quality.accuracy == Value::Unknown || quality.position == Value::Unknown);
        assert_eq!(
            read.warnings,
            [Warning::Unreadable {
                update: 0,
                record: 3,
                attribute: code
            }]
        );
    }
}

#[test]
fn an_undefined_orientation_usage_or_mask_refuses_the_cell() {
    type Change = fn(&mut (u8, u32, u8, u8, u8));
    let cases: [Change; 5] = [
        |p| p.2 = 255,
        |p| p.2 = 0,
        |p| p.3 = 0,
        |p| p.3 = 255,
        |p| p.4 = 3,
    ];
    for (index, change) in cases.into_iter().enumerate() {
        let mut cell = charted();
        change(&mut cell.features[0].spatial[0]);
        assert_eq!(damage_of(&cell), Damage::Field, "case {index}");
    }
    // A mask that is not said is no mask.
    let mut cell = charted();
    cell.features[0].spatial[0].4 = 255;
    assert!(read_cell(&cell.bytes(), None, &[]).is_ok());
}

#[test]
fn a_header_code_the_standard_does_not_define_is_unknown_with_a_warning() {
    let mut cell = charted();
    cell.dsid.usage = 9;
    cell.dspm.scale = 0;
    cell.dspm.vertical_datum = 0;
    cell.dspm.sounding_datum = 99;
    let read = read(&cell);
    let header = read.cell.header();
    assert_eq!(header.usage, Value::Unknown);
    assert_eq!(header.scale, Value::Unknown);
    assert_eq!(header.vertical_datum, Value::Unknown);
    assert_eq!(header.sounding_datum, Value::Unknown);
    assert_eq!(
        read.warnings,
        [
            Warning::UnreadableHeader { record: 1 },
            Warning::UnreadableHeader { record: 2 },
        ]
    );
}

#[test]
fn the_update_number_and_the_factors_are_the_cells_own() {
    let mut cell = CellFile::default();
    cell.dsid.update = "7";
    cell.dspm.comf = 10_000;
    cell.dspm.somf = 100;
    cell.vectors.push(Vector {
        kind: ISOLATED,
        id: 1,
        soundings: vec![(48.1234, -122.5678, 3.45)],
        instruction: 1,
        ..Vector::default()
    });
    cell.feature(Feature {
        primitive: 1,
        class: 129,
        spatial: vec![point(ISOLATED, 1)],
        ..Feature::default()
    });
    let read = read(&cell);
    assert_eq!(read.cell.header().update, 7);
    let sounding = read.cell.sounding_groups()[0].soundings[0];
    assert_eq!(sounding.position, at(48.1234, -122.5678));
    assert_eq!(sounding.depth, 3.45);
}

#[test]
fn update_instructions_in_a_base_cell_refuse_it() {
    let mut cell = water();
    cell.vectors[0].instruction = 3;
    assert_eq!(refused(&cell), Refusal::Unsupported(Unsupported::Revision));
}

#[test]
fn a_mandatory_record_that_is_missing_refuses_the_cell() {
    let empty = build::file(&[]);
    assert_eq!(
        read_cell(&empty, None, &[]),
        Err(Refusal::Damaged {
            record: None,
            damage: Damage::MissingRecord
        })
    );
}

#[test]
fn a_cell_must_match_its_checksum() {
    let bytes = water().bytes();
    let checksum = crc::crc32(&bytes);
    assert!(read_cell(&bytes, Some(checksum), &[]).is_ok());
    assert_eq!(
        read_cell(&bytes, Some(checksum ^ 1), &[]),
        Err(Refusal::Checksum)
    );
}

#[test]
fn a_cell_over_the_limit_is_refused() {
    assert_eq!(
        read_cell(&vec![b'0'; MAX_BYTES + 1], None, &[]),
        Err(Refusal::TooLarge)
    );
}

#[test]
fn any_cut_or_changed_byte_is_read_or_refused_without_a_panic() {
    let mut cell = water();
    cell.feature(depth_area(vec![along(1, 1, 1), along(2, 1, 1)]));
    let bytes = cell.bytes();
    for end in 0..bytes.len() {
        assert!(read_cell(&bytes[..end], None, &[]).is_err(), "cut at {end}");
    }
    for at in 0..bytes.len() {
        for byte in [0, b'9', UT, FT, 0xFF] {
            let mut changed = bytes.clone();
            changed[at] = byte;
            let first = read_cell(&changed, None, &[]);
            assert_eq!(first, read_cell(&changed, None, &[]), "byte {at}");
        }
    }
}

#[test]
fn a_feature_that_names_an_edge_twice_refuses_the_cell() {
    let mut cell = water();
    cell.feature(Feature {
        primitive: 2,
        class: 43,
        spatial: vec![along(1, 1, 255), along(1, 2, 255)],
        ..Feature::default()
    });
    assert_eq!(damage_of(&cell), Damage::Repeated);
}

#[test]
fn any_one_kind_of_record_that_is_missing_refuses_the_cell() {
    // Each count of DSSI is checked by itself, not only all of them together.
    let extra = |kind| {
        build::record(
            b'D',
            &[
                ("0001", &[9, 0, FT]),
                ("VRID", &[kind, 99, 0, 0, 0, 1, 0, 1, FT]),
                ("SG2D", &[0, 0, 0, 0, 0, 0, 0, 0, FT]),
            ],
        )
    };
    for kind in [ISOLATED, CONNECTED] {
        let mut cell = charted();
        cell.extra = vec![extra(kind)];
        assert_eq!(damage_of(&cell), Damage::Counts, "{kind}");
    }
    let mut edge = charted();
    edge.extra = vec![build::record(
        b'D',
        &[
            ("0001", &[9, 0, FT]),
            ("VRID", &[EDGE, 99, 0, 0, 0, 1, 0, 1, FT]),
        ],
    )];
    assert_eq!(damage_of(&edge), Damage::Counts);
}

#[test]
fn an_attribute_level_the_standard_does_not_allow_refuses_the_cell() {
    for (attribute, national) in [(2, 1), (1, 3)] {
        let mut cell = charted();
        cell.dsid.attribute_level = attribute;
        cell.dsid.national_level = national;
        assert_eq!(damage_of(&cell), Damage::Field, "{attribute} {national}");
    }
}

#[test]
fn each_header_code_is_checked_by_itself() {
    type Change = fn(&mut CellFile);
    let cases: [Change; 3] = [
        |c| c.dspm.scale = 0,
        |c| c.dspm.vertical_datum = 31,
        |c| c.dspm.sounding_datum = 31,
    ];
    for (index, change) in cases.into_iter().enumerate() {
        let mut cell = charted();
        change(&mut cell);
        assert_eq!(
            read(&cell).warnings,
            [Warning::UnreadableHeader { record: 2 }],
            "case {index}"
        );
    }
}

#[test]
fn an_edge_ends_at_connected_nodes_and_a_point_is_one_node() {
    let mut cell = charted();
    cell.node(ISOLATED, 50, 48.0, -123.0);
    cell.vectors[3].ends[0] = (ISOLATED, 50, 1);
    assert_eq!(damage_of(&cell), Damage::Pointer);
    let mut two = water();
    two.node(ISOLATED, 50, 48.0, -123.0);
    two.node(ISOLATED, 51, 48.1, -123.0);
    two.feature(Feature {
        primitive: 1,
        class: 129,
        spatial: vec![point(ISOLATED, 50), point(ISOLATED, 51)],
        ..Feature::default()
    });
    assert_eq!(damage_of(&two), Damage::Pointer);
}

#[test]
fn a_file_of_exactly_the_limit_is_not_too_large() {
    let at_limit = vec![b'0'; crate::s57::MAX_BYTES];
    assert!(matches!(
        read_cell(&at_limit, None, &[]),
        Err(Refusal::Damaged { .. })
    ));
}
