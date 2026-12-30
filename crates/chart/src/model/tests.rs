//! The model's part of SPEC-0185, criteria 2, 3, 4 and 9.

use super::*;

mod beside;

fn at(latitude: f64, longitude: f64) -> Position {
    Position::from_degrees(latitude, longitude).unwrap()
}

fn node(latitude: f64, longitude: f64) -> Node {
    Node {
        position: at(latitude, longitude),
        quality: Quality::default(),
    }
}

fn edge(start: usize, end: usize, between: &[(f64, f64)]) -> Edge {
    Edge {
        start,
        end,
        between: between.iter().map(|&(a, b)| at(a, b)).collect(),
        quality: Quality::default(),
    }
}

fn along(edge: usize, reversed: bool) -> EdgeUse {
    EdgeUse {
        edge,
        reversed,
        data_limit: false,
        masked: false,
    }
}

fn feature(number: u32, geometry: Geometry) -> Feature {
    Feature {
        id: FeatureId {
            agency: 550,
            number,
            subdivision: 1,
        },
        class: Class::DepthArea,
        source: Code::Number(42),
        name: "".into(),
        geometry,
        values: Values::default(),
        attributes: Vec::new(),
        written: Vec::new(),
        links: Vec::new(),
    }
}

fn header() -> Header {
    Header {
        name: "XX5TEST1".into(),
        agency: 550,
        edition: 1,
        update: 0,
        issued: (2026, 12, 1),
        behind: None,
        usage: Value::Given(5),
        scale: Value::Given(12_000),
        vertical_datum: Value::Given(16),
        sounding_datum: Value::Given(12),
        signing: Default::default(),
    }
}

/// Three nodes, and edges 0→1 (with one position between), 1→2 and 2→0.
fn triangle(features: Vec<Feature>) -> Result<Cell, BadGeometry> {
    Cell::new(
        header(),
        vec![node(0.0, 0.0), node(0.0, 1.0), node(1.0, 0.0)],
        vec![edge(0, 1, &[(-0.1, 0.5)]), edge(1, 2, &[]), edge(2, 0, &[])],
        Vec::new(),
        features,
    )
}

fn area(outer: Vec<EdgeUse>, holes: Vec<Vec<EdgeUse>>) -> Feature {
    feature(1, Geometry::Area { outer, holes })
}

#[test]
fn a_ring_is_walked_in_order_either_way() {
    let forward = vec![along(0, false), along(1, false), along(2, false)];
    let cell = triangle(vec![area(forward.clone(), Vec::new())]).unwrap();
    assert_eq!(
        cell.positions(&forward),
        [
            at(0.0, 0.0),
            at(-0.1, 0.5),
            at(0.0, 1.0),
            at(1.0, 0.0),
            at(0.0, 0.0)
        ]
    );
    let back = vec![along(2, true), along(1, true), along(0, true)];
    let cell = triangle(vec![area(back.clone(), Vec::new())]).unwrap();
    assert_eq!(
        cell.positions(&back),
        [
            at(0.0, 0.0),
            at(1.0, 0.0),
            at(0.0, 1.0),
            at(-0.1, 0.5),
            at(0.0, 0.0)
        ]
    );
}

#[test]
fn a_ring_that_does_not_close_is_refused() {
    let open = vec![along(0, false), along(1, false)];
    for geometry in [
        area(open.clone(), Vec::new()),
        area(
            vec![along(0, false), along(1, false), along(2, false)],
            vec![open.clone()],
        ),
        area(Vec::new(), Vec::new()),
    ] {
        assert_eq!(
            triangle(vec![geometry]),
            Err(BadGeometry {
                feature: Some(0),
                fault: Fault::Open
            })
        );
    }
}

#[test]
fn a_line_whose_edges_do_not_meet_is_refused() {
    let gap = vec![along(0, false), along(2, false)];
    let lines = feature(1, Geometry::Lines(vec![gap]));
    assert_eq!(triangle(vec![lines]).unwrap_err().fault, Fault::Open);
    let apart = feature(
        1,
        Geometry::Lines(vec![vec![along(0, false)], vec![along(2, false)]]),
    );
    assert!(triangle(vec![apart]).is_ok());
}

#[test]
fn equal_positions_at_two_nodes_do_not_connect() {
    let parts = Cell::new(
        header(),
        vec![node(0.0, 0.0), node(0.0, 1.0), node(0.0, 0.0)],
        vec![edge(0, 1, &[]), edge(1, 2, &[])],
        Vec::new(),
        vec![area(vec![along(0, false), along(1, false)], Vec::new())],
    );
    assert_eq!(parts.unwrap_err().fault, Fault::Open);
}

#[test]
fn an_index_of_nothing_is_refused() {
    let missing = |geometry| triangle(vec![feature(1, geometry)]).unwrap_err().fault;
    assert_eq!(missing(Geometry::Point(3)), Fault::Missing);
    assert_eq!(missing(Geometry::Soundings(vec![0])), Fault::Missing);
    assert_eq!(
        missing(Geometry::Lines(vec![vec![along(3, false)]])),
        Fault::Missing
    );
    let edge_to_nothing = Cell::new(
        header(),
        vec![node(0.0, 0.0)],
        vec![edge(0, 1, &[])],
        Vec::new(),
        Vec::new(),
    );
    assert_eq!(
        edge_to_nothing,
        Err(BadGeometry {
            feature: None,
            fault: Fault::Missing
        })
    );
    assert!(triangle(vec![feature(1, Geometry::Point(2))]).is_ok());
}

#[test]
fn positions_of_an_edge_that_is_not_there_are_left_out() {
    let cell = triangle(Vec::new()).unwrap();
    assert_eq!(cell.positions(&[along(9, false)]), []);
}

#[test]
fn features_with_one_identifier_are_all_kept() {
    let cell = triangle(vec![
        feature(7, Geometry::Point(0)),
        feature(7, Geometry::Point(1)),
        feature(8, Geometry::Point(2)),
    ])
    .unwrap();
    let id = cell.features()[0].id;
    let found: Vec<_> = cell.features_with_id(id).map(|f| &f.geometry).collect();
    assert_eq!(found, [&Geometry::Point(0), &Geometry::Point(1)]);
}

fn set(which: Typed, text: &str) -> (Values, Result<(), Unreadable>) {
    let mut values = Values::default();
    let result = values.set(which, text);
    (values, result)
}

#[test]
fn a_value_is_absent_unknown_or_given() {
    assert_eq!(Values::default().sounding_depth, Value::Absent);
    let (values, result) = set(Typed::SoundingDepth, "");
    assert_eq!((values.sounding_depth, result), (Value::Unknown, Ok(())));
    let (values, result) = set(Typed::SoundingDepth, "3.4");
    assert_eq!((values.sounding_depth, result), (Value::Given(3.4), Ok(())));
    // A depth that dries.
    let (values, result) = set(Typed::DepthFrom, "-1.2");
    assert_eq!((values.depth_from, result), (Value::Given(-1.2), Ok(())));
}

#[test]
fn every_number_is_stored_in_its_own_field() {
    type Field = fn(&Values) -> &Value<f64>;
    let cases: [(Typed, Field); 11] = [
        (Typed::DepthFrom, |v| &v.depth_from),
        (Typed::DepthTo, |v| &v.depth_to),
        (Typed::ContourDepth, |v| &v.contour_depth),
        (Typed::SoundingDepth, |v| &v.sounding_depth),
        (Typed::VerticalClearance, |v| &v.vertical_clearance),
        (Typed::ClosedClearance, |v| &v.closed_clearance),
        (Typed::OpenClearance, |v| &v.open_clearance),
        (Typed::SafeClearance, |v| &v.safe_clearance),
        (Typed::HorizontalClearance, |v| &v.horizontal_clearance),
        (Typed::SoundingAccuracy, |v| &v.sounding_accuracy),
        (Typed::PositionAccuracy, |v| &v.position_accuracy),
    ];
    for (which, field) in cases {
        let (values, _) = set(which, "2");
        assert_eq!(field(&values), &Value::Given(2.0), "{which:?}");
        let others = cases.iter().filter(|(other, _)| *other != which);
        for (other, field) in others {
            assert_eq!(field(&values), &Value::Absent, "{which:?} set {other:?}");
        }
    }
}

#[test]
fn what_is_not_a_finite_number_is_unknown() {
    for text in ["abc", "nan", "inf", "-inf", "1e999", " "] {
        let (values, result) = set(Typed::SoundingDepth, text);
        assert_eq!(
            (values.sounding_depth, result),
            (Value::Unknown, Err(Unreadable)),
            "{text:?}"
        );
    }
}

#[test]
fn a_negative_clearance_or_accuracy_is_unknown() {
    for which in [
        Typed::VerticalClearance,
        Typed::ClosedClearance,
        Typed::OpenClearance,
        Typed::SafeClearance,
        Typed::HorizontalClearance,
        Typed::SoundingAccuracy,
        Typed::PositionAccuracy,
    ] {
        assert_eq!(set(which, "-0.1").1, Err(Unreadable), "{which:?}");
        assert_eq!(set(which, "0").1, Ok(()), "{which:?}");
    }
}

#[test]
fn a_code_the_standard_does_not_define_is_unknown() {
    type Field = fn(&Values) -> &Value<u8>;
    let cases: [(Typed, u8, Field); 5] = [
        (Typed::WaterLevel, 7, |v| &v.water_level),
        (Typed::Exposition, 3, |v| &v.exposition),
        (Typed::VerticalDatum, 30, |v| &v.vertical_datum),
        (Typed::CoverageCategory, 2, |v| &v.coverage_category),
        (Typed::ZoneOfConfidence, 6, |v| &v.zone_of_confidence),
    ];
    for (which, last, field) in cases {
        for code in [1, last] {
            let (values, result) = set(which, &code.to_string());
            assert_eq!(
                (field(&values), result),
                (&Value::Given(code), Ok(())),
                "{which:?}"
            );
        }
        for text in ["0".to_owned(), (last + 1).to_string(), "1.5".to_owned()] {
            let (values, result) = set(which, &text);
            assert_eq!(
                (field(&values), result),
                (&Value::Unknown, Err(Unreadable)),
                "{which:?} {text}"
            );
        }
    }
}

#[test]
fn sounding_quality_is_a_list() {
    let (values, result) = set(Typed::SoundingQuality, "1,6,11");
    assert_eq!(result, Ok(()));
    assert_eq!(values.sounding_quality, Value::Given(vec![1, 6, 11]));
    for text in ["1,12", "0", "1,,2", "x"] {
        let (values, result) = set(Typed::SoundingQuality, text);
        assert_eq!(
            (values.sounding_quality, result),
            (Value::Unknown, Err(Unreadable)),
            "{text:?}"
        );
    }
}

#[test]
fn scale_minimum_is_a_positive_whole_number() {
    let (values, result) = set(Typed::ScaleMinimum, "45000");
    assert_eq!(
        (values.scale_minimum, result),
        (Value::Given(45_000), Ok(()))
    );
    for text in ["0", "-1", "1.5"] {
        assert_eq!(
            set(Typed::ScaleMinimum, text).1,
            Err(Unreadable),
            "{text:?}"
        );
    }
}

#[test]
fn each_class_has_its_group() {
    use Class as C;
    for (class, group) in [
        (C::Soundings, Group::Depth),
        (C::Coastline, Group::Land),
        (C::Wreck, Group::Danger),
        (C::ShorelineConstruction, Group::Structure),
        (C::Pontoon, Group::Structure),
        (C::Bridge, Group::Overhead),
        (C::Light, Group::Mark),
        (C::RestrictedArea, Group::Restriction),
        (C::TrafficLane, Group::Channel),
        (C::UnsurveyedArea, Group::Coverage),
        (C::BuoyageSystem, Group::Datum),
        (C::Other, Group::Other),
    ] {
        assert_eq!(class.group(), group, "{class:?}");
    }
}

#[test]
fn an_edge_used_twice_by_one_feature_is_refused() {
    // So that walking a feature never costs more than its own size.
    let twice = vec![along(0, false), along(0, true)];
    for geometry in [
        area(twice.clone(), Vec::new()),
        feature(
            1,
            Geometry::Lines(vec![vec![along(1, false)], vec![along(1, false)]]),
        ),
        feature(1, Geometry::Soundings(vec![0, 0])),
    ] {
        let cell = Cell::new(
            header(),
            vec![node(0.0, 0.0), node(0.0, 1.0), node(1.0, 0.0)],
            vec![edge(0, 1, &[]), edge(1, 2, &[]), edge(2, 0, &[])],
            vec![SoundingGroup {
                soundings: Vec::new(),
                quality: Quality::default(),
            }],
            vec![geometry],
        );
        assert_eq!(cell.unwrap_err().fault, Fault::Repeated);
    }
}

#[test]
fn a_cell_keeps_who_signed_its_data() {
    // SPEC-0213, criterion 11.
    let mut cell = triangle(Vec::new()).unwrap();
    cell.set_signing(Signing::Verified);
    assert_eq!(cell.header().signing, Signing::Verified);
}
