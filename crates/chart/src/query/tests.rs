//! SPEC-0191, criteria 4 to 9 and 11.
//!
//! "A" is a cell of usage 3, the others of usage 5.

use engine_api::{Angle, Area, ChartedDepth, DepthAnswer, Distance};
use geodesy::Position;

use super::*;
use crate::model::{Attribute, Class, Code, FeatureId, Header, Value, Values};
use crate::pieces::{Piece, Point, Shape};
use crate::record::Record;

/// A feature of a test.
struct Thing {
    cell: &'static str,
    class: Class,
    record: Record,
    pieces: Vec<Piece>,
}

fn thing(cell: &'static str, class: Class, shape: Shape) -> Thing {
    Thing {
        cell,
        class,
        record: Record {
            id: FeatureId {
                agency: 1,
                number: 1,
                subdivision: 0,
            },
            source: Code::Number(1),
            name: "".into(),
            values: Values::default(),
            attributes: Vec::new(),
            written: Vec::new(),
            links: Vec::new(),
            qualities: Vec::new(),
        },
        pieces: vec![Piece {
            shape,
            quality: Default::default(),
        }],
    }
}

impl Thing {
    fn depth(mut self, metres: f64) -> Self {
        self.record.values.depth_from = Value::Given(metres);
        self.record.values.sounding_depth = Value::Given(metres);
        self.record.values.contour_depth = Value::Given(metres);
        self
    }

    fn category(mut self, coverage: u8) -> Self {
        self.record.values.coverage_category = Value::Given(coverage);
        self
    }

    fn zone(mut self, zone: u8) -> Self {
        self.record.values.zone_of_confidence = Value::Given(zone);
        self
    }
}

fn p(longitude: f64, latitude: f64) -> Point {
    Point {
        longitude: (longitude * 1e7).round() as i32,
        latitude: (latitude * 1e7).round() as i32,
    }
}

fn square(west: f64, south: f64, east: f64, north: f64) -> Shape {
    Shape::Area(vec![vec![
        p(west, south),
        p(east, south),
        p(east, north),
        p(west, north),
    ]])
}

fn covered(cell: &'static str) -> Thing {
    thing(cell, Class::Coverage, square(9.0, 49.0, 11.0, 51.0)).category(1)
}

fn water(cell: &'static str, metres: f64) -> Thing {
    thing(cell, Class::DepthArea, square(9.0, 49.0, 11.0, 51.0)).depth(metres)
}

fn good(cell: &'static str) -> Thing {
    thing(cell, Class::DataQuality, square(9.0, 49.0, 11.0, 51.0)).zone(2)
}

fn header(name: &str) -> Header {
    Header {
        name: name.to_owned(),
        agency: 1,
        edition: 1,
        update: 0,
        issued: (2026, 1, 1),
        behind: None,
        usage: Value::Given(if name == "A" { 3 } else { 5 }),
        scale: Value::Given(20_000),
        vertical_datum: Value::Absent,
        sounding_datum: Value::Given(12),
        signing: Default::default(),
    }
}

fn ask(things: &[Thing], position: (f64, f64), within: f64) -> DepthAnswer {
    let stored: Vec<Stored<'_>> = things
        .iter()
        .enumerate()
        .map(|(place, t)| Stored {
            cell: t.cell,
            place,
            class: t.class,
            record: &t.record,
            pieces: &t.pieces,
        })
        .collect();
    let mut names: Vec<&str> = things.iter().map(|t| t.cell).collect();
    names.sort_unstable();
    names.dedup();
    let cells: Vec<Header> = names.iter().map(|n| header(n)).collect();
    depth(
        Position::from_degrees(position.1, position.0).unwrap(),
        Distance::from_metres(within),
        &stored,
        &cells,
    )
}

const HERE: (f64, f64) = (10.0, 50.0);

/// About `metres` east of `HERE`.
fn east(metres: f64) -> Point {
    p(10.0 + metres / 71_700.0, 50.0)
}

#[test]
fn the_shallowest_covering_source_of_a_level_wins() {
    // Criterion 5: "B" and "C" are of the same usage.
    let answer = ask(
        &[
            covered("B"),
            water("B", 10.0),
            good("B"),
            covered("C"),
            water("C", 7.5),
            good("C"),
        ],
        HERE,
        0.0,
    );
    assert_eq!(answer.depth, ChartedDepth::Charted(7.5));
    assert_eq!(answer.cells.len(), 2);
    assert_eq!(answer.sources.len(), 2);
    assert!(!answer.low_quality);
    assert_eq!(answer.sources[0].datum, Value::Given(12));
}

#[test]
fn the_most_detailed_source_gives_the_depth_and_the_land() {
    // Criterion 5: "A" is of usage 3, "B" of usage 5.
    for coarse in [
        water("A", 0.0),
        thing("A", Class::Land, square(9.0, 49.0, 11.0, 51.0)),
        thing("A", Class::UnsurveyedArea, square(9.0, 49.0, 11.0, 51.0)),
        thing("A", Class::DredgedArea, square(9.0, 49.0, 11.0, 51.0)).depth(1.0),
        thing(
            "A",
            Class::DepthContour,
            Shape::Line(vec![east(5.0), east(20.0)]),
        )
        .depth(1.0),
        thing(
            "A",
            Class::Soundings,
            Shape::Soundings(vec![(east(5.0), 1.0)]),
        ),
    ] {
        let things = [
            covered("A"),
            coarse,
            covered("B"),
            water("B", 10.0),
            good("B"),
        ];
        let answer = ask(&things, HERE, 50.0);
        assert_eq!(answer.depth, ChartedDepth::Charted(10.0));
        assert!(answer.sources.iter().all(|s| s.cell == "B"));
        // The coarse cell covers the place and is told, but its zone does not lower the answer.
        assert_eq!(answer.zones.len(), 2);
        assert!(!answer.low_quality);
    }
}

#[test]
fn a_danger_of_a_less_detailed_source_counts() {
    // Criterion 5.
    for class in [Class::Wreck, Class::UnderwaterRock, Class::Obstruction] {
        let danger = thing("A", class, Shape::Point(east(10.0))).depth(2.0);
        let things = [
            covered("A"),
            danger,
            covered("B"),
            water("B", 10.0),
            good("B"),
        ];
        assert_eq!(ask(&things, HERE, 50.0).depth, ChartedDepth::Charted(2.0));
    }
}

#[test]
fn a_detailed_chart_that_says_nothing_of_the_place_leaves_it_unknown() {
    // Criterion 5: the coarse depth does not fill the gap.
    let things = [covered("A"), water("A", 10.0), covered("B"), good("B")];
    assert_eq!(
        ask(&things, HERE, 0.0).depth,
        ChartedDepth::Unknown { shallowest: None }
    );
}

#[test]
fn a_coarse_source_counts_where_the_detailed_coverage_does_not_hold_all_of_the_circle() {
    // Criterion 5: "B" ends 30 m east of the place.
    let edge = 10.0 + 30.0 / 71_700.0;
    let things = [
        covered("A"),
        water("A", 2.0),
        thing("B", Class::Coverage, square(9.0, 49.0, edge, 51.0)).category(1),
        thing("B", Class::DepthArea, square(9.0, 49.0, edge, 51.0)).depth(10.0),
        good("B"),
    ];
    assert_eq!(ask(&things, HERE, 20.0).depth, ChartedDepth::Charted(10.0));
    assert_eq!(ask(&things, HERE, 40.0).depth, ChartedDepth::Charted(2.0));
}

#[test]
fn point_dangers_count_within_the_radius_only() {
    // Criterion 6.
    for class in [Class::Wreck, Class::UnderwaterRock, Class::Obstruction] {
        let near = thing("A", class, Shape::Point(east(90.0))).depth(2.0);
        let things = [covered("A"), water("A", 10.0), good("A"), near];
        assert_eq!(ask(&things, HERE, 100.0).depth, ChartedDepth::Charted(2.0));
        assert_eq!(ask(&things, HERE, 80.0).depth, ChartedDepth::Charted(10.0));
    }
    let sounding = thing(
        "A",
        Class::Soundings,
        Shape::Soundings(vec![
            (east(50.0), 4.0),
            (east(60.0), 3.0),
            (east(500.0), 1.0),
        ]),
    );
    let things = [covered("A"), water("A", 10.0), good("A"), sounding];
    let answer = ask(&things, HERE, 100.0);
    assert_eq!(answer.depth, ChartedDepth::Charted(3.0));
    let source = answer
        .sources
        .iter()
        .find(|s| s.class == Class::Soundings)
        .unwrap();
    assert!((source.distance.metres() - 60.0).abs() < 1.0);

    let contour = thing(
        "A",
        Class::DepthContour,
        Shape::Line(vec![east(30.0), east(200.0)]),
    )
    .depth(5.0);
    let things = [covered("A"), water("A", 10.0), good("A"), contour];
    assert_eq!(ask(&things, HERE, 40.0).depth, ChartedDepth::Charted(5.0));
}

#[test]
fn a_thing_of_unknown_depth_makes_the_answer_unknown() {
    // Criteria 6 and 8.
    let rock = thing("A", Class::UnderwaterRock, Shape::Point(east(10.0)));
    let things = [covered("A"), water("A", 10.0), good("A"), rock];
    let answer = ask(&things, HERE, 20.0);
    assert_eq!(
        answer.depth,
        ChartedDepth::Unknown {
            shallowest: Some(10.0)
        }
    );
    let shallow_end_missing = thing("A", Class::DepthArea, square(9.0, 49.0, 11.0, 51.0));
    let things = [covered("A"), good("A"), shallow_end_missing];
    assert_eq!(
        ask(&things, HERE, 0.0).depth,
        ChartedDepth::Unknown { shallowest: None }
    );
}

#[test]
fn a_depth_area_that_dries_is_negative() {
    // Criterion 8.
    let things = [covered("A"), water("A", -1.5), good("A")];
    assert_eq!(ask(&things, HERE, 0.0).depth, ChartedDepth::Charted(-1.5));
}

#[test]
fn land_unsurveyed_and_uncovered_places() {
    // Criterion 7.
    let land = thing("A", Class::Land, square(9.9, 49.9, 10.1, 50.1));
    let things = [covered("A"), water("A", 10.0), good("A"), land];
    assert_eq!(ask(&things, HERE, 0.0).depth, ChartedDepth::Land);

    let unsurveyed = thing("A", Class::UnsurveyedArea, square(9.9, 49.9, 10.1, 50.1));
    // Of the same usage as the cell that surveyed it.
    let things = [
        covered("A"),
        good("A"),
        unsurveyed,
        covered("A"),
        water("A", 3.0),
    ];
    assert_eq!(ask(&things, HERE, 0.0).depth, ChartedDepth::Unsurveyed);

    assert_eq!(ask(&[], HERE, 0.0).depth, ChartedDepth::NoCoverage);
    let elsewhere = thing("A", Class::Coverage, square(0.0, 0.0, 1.0, 1.0)).category(1);
    assert_eq!(ask(&[elsewhere], HERE, 0.0).depth, ChartedDepth::NoCoverage);
    // A coverage of category 2 is where there is no data.
    let not_covered = thing("A", Class::Coverage, square(9.0, 49.0, 11.0, 51.0)).category(2);
    assert_eq!(
        ask(&[not_covered], HERE, 0.0).depth,
        ChartedDepth::NoCoverage
    );

    let things = [covered("A"), good("A")];
    assert_eq!(
        ask(&things, HERE, 0.0).depth,
        ChartedDepth::Unknown { shallowest: None }
    );
}

#[test]
fn a_hole_is_not_part_of_an_area() {
    // Criterion 7.
    let ring = Shape::Area(vec![
        vec![p(9.0, 49.0), p(11.0, 49.0), p(11.0, 51.0), p(9.0, 51.0)],
        vec![p(9.9, 49.9), p(10.1, 49.9), p(10.1, 50.1), p(9.9, 50.1)],
    ]);
    let holed = thing("A", Class::DepthArea, ring).depth(1.0);
    let things = [covered("A"), good("A"), holed];
    assert_eq!(
        ask(&things, HERE, 0.0).depth,
        ChartedDepth::Unknown { shallowest: None }
    );
    // The edge of the hole is about 7 km away.
    assert_eq!(
        ask(&things, HERE, 8_000.0).depth,
        ChartedDepth::Unknown {
            shallowest: Some(1.0)
        }
    );
}

#[test]
fn zones_of_confidence_tell_of_low_quality() {
    // Criterion 9.
    for (zone, low) in [
        (1, false),
        (2, false),
        (3, false),
        (4, true),
        (5, true),
        (6, true),
    ] {
        let quality = thing("A", Class::DataQuality, square(9.0, 49.0, 11.0, 51.0)).zone(zone);
        let answer = ask(&[covered("A"), water("A", 5.0), quality], HERE, 0.0);
        assert_eq!(answer.low_quality, low, "zone {zone}");
        assert_eq!(answer.zones, vec![("A".to_owned(), Value::Given(zone))]);
    }
    let answer = ask(&[covered("A"), water("A", 5.0)], HERE, 0.0);
    assert!(answer.low_quality);
    assert_eq!(answer.zones, vec![("A".to_owned(), Value::Absent)]);
}

#[test]
fn across_the_180th_meridian() {
    // Criterion 11.
    let cover = thing("A", Class::Coverage, square(179.0, -1.0, 180.0, 1.0)).category(1);
    let other = thing("A", Class::Coverage, square(-180.0, -1.0, -179.0, 1.0)).category(1);
    let west = thing("A", Class::DepthArea, square(179.0, -1.0, 180.0, 1.0)).depth(20.0);
    let rock = thing("A", Class::UnderwaterRock, Shape::Point(p(-179.9999, 0.0))).depth(2.0);
    let things = [cover, other, west, rock];
    for longitude in [180.0, -180.0, 179.9999] {
        assert_eq!(
            ask(&things, (longitude, 0.0), 100.0).depth,
            ChartedDepth::Charted(2.0),
            "{longitude}"
        );
    }
    let box_ = search_box(Position::from_degrees(0.0, 179.9999).unwrap(), 100.0);
    assert!(box_.west > box_.east, "{box_:?}");
}

#[test]
fn the_search_box_holds_the_radius() {
    let around = search_box(Position::from_degrees(60.0, 10.0).unwrap(), 1_000.0);
    // 1 km is about 0.009 degrees of latitude, and 0.018 of longitude at 60 north.
    assert!(around.north - 60.0 >= 0.0089 && around.north - 60.0 < 0.011);
    assert!(around.east - 10.0 >= 0.0179 && around.east - 10.0 < 0.022);
    let pole = search_box(Position::from_degrees(89.999, 0.0).unwrap(), 10_000.0);
    assert_eq!((pole.west, pole.east), (-180.0, 180.0));
    let exact = search_box(Position::from_degrees(1.0, 1.0).unwrap(), 0.0);
    assert!(exact.south < 1.0 && exact.north > 1.0);
}

fn attribute(code: u16, text: &str) -> Attribute {
    Attribute {
        code: s101(code),
        text: text.to_owned(),
        national: false,
    }
}

#[test]
fn marks_and_lights_are_typed() {
    // Criterion 4.
    let written = [
        attribute(116, "Green 3"),
        attribute(75, "3,1"),
        attribute(76, "1"),
        attribute(4, "2"),
        attribute(2, "1"),
        attribute(36, "1"),
        attribute(13, "4"),
        attribute(37, "5"),
        attribute(107, "4"),
        attribute(141, "(2)"),
        attribute(142, "6.5"),
        attribute(108, "3"),
        attribute(95, "12"),
        attribute(178, "2"),
        attribute(136, "10"),
        attribute(137, "95.5"),
        attribute(117, "270"),
    ];
    let marks = marks(&written);
    assert_eq!(marks.name, Value::Given("Green 3".to_owned()));
    assert_eq!(marks.colours, Value::Given(vec![3, 1]));
    assert_eq!(marks.colour_pattern, Value::Given(vec![1]));
    assert_eq!(marks.buoy_shape, Value::Given(2));
    assert_eq!(marks.beacon_shape, Value::Given(1));
    assert_eq!(marks.lateral, Value::Given(1));
    assert_eq!(marks.cardinal, Value::Given(4));
    assert_eq!(marks.light_category, Value::Given(vec![5]));
    assert_eq!(marks.characteristic, Value::Given(4));
    assert_eq!(marks.group, Value::Given("(2)".to_owned()));
    assert_eq!(marks.period, Value::Given(6.5));
    assert_eq!(marks.visibility, Value::Given(vec![3]));
    assert_eq!(marks.height, Value::Given(12.0));
    assert_eq!(marks.range, Value::Given(Distance::from_metres(3_704.0)));
    assert_eq!(marks.sectors.len(), 1);
    assert_eq!(
        marks.sectors[0].from,
        Value::Given(Angle::from_degrees(10.0))
    );
    assert_eq!(marks.sectors[0].to, Value::Given(Angle::from_degrees(95.5)));
    assert_eq!(marks.orientation, Value::Given(Angle::from_degrees(270.0)));
}

#[test]
fn an_empty_unreadable_or_missing_mark_value() {
    // Criterion 4.
    let marks = marks(&[
        attribute(116, ""),
        attribute(75, "1,x"),
        attribute(4, "0"),
        attribute(142, "-1"),
        attribute(178, "nan"),
        attribute(136, "361"),
    ]);
    assert_eq!(marks.name, Value::Unknown);
    assert_eq!(marks.colours, Value::Unknown);
    assert_eq!(marks.buoy_shape, Value::Unknown);
    assert_eq!(marks.period, Value::Unknown);
    assert_eq!(marks.range, Value::Unknown);
    assert_eq!(marks.sectors[0].from, Value::Unknown);
    assert_eq!(marks.sectors[0].to, Value::Absent);
    assert_eq!(marks.lateral, Value::Absent);
    assert_eq!(marks.height, Value::Absent);
}

#[test]
fn an_area_answer_tells_what_meets_it() {
    // Criteria 2 and 7: an L-shaped coverage whose box meets the area but which does not.
    let l = Shape::Area(vec![vec![
        p(0.0, 0.0),
        p(3.0, 0.0),
        p(3.0, 1.0),
        p(1.0, 1.0),
        p(1.0, 3.0),
        p(0.0, 3.0),
    ]]);
    let cover = thing("A", Class::Coverage, l).category(1);
    let stored = [Stored {
        cell: cover.cell,
        place: 0,
        class: cover.class,
        record: &cover.record,
        pieces: &cover.pieces,
    }];
    let inside = |south, north, west, east| {
        area_answer(
            &Area {
                south,
                north,
                west,
                east,
            },
            &stored,
            &[header("A")],
            // Coverage is read, not asked for.
            Some(&[Class::Wreck]),
        )
    };
    let gap = inside(2.0, 2.5, 2.0, 2.5);
    assert!(!gap.charted);
    assert!(gap.cells.is_empty());
    for (south, north, west, east) in [
        // Inside it, around it, across an edge and holding a corner.
        (0.2, 0.4, 0.2, 0.4),
        (-1.0, 4.0, -1.0, 4.0),
        (0.5, 1.5, 2.0, 2.5),
        (2.9, 3.5, -0.5, 0.5),
    ] {
        let answer = inside(south, north, west, east);
        assert!(answer.charted, "{south} {north} {west} {east}");
        assert_eq!(answer.cells.len(), 1);
    }
}

#[test]
fn a_dredged_area_gives_its_depth() {
    // Criterion 5.
    let dredged = thing("A", Class::DredgedArea, square(9.0, 49.0, 11.0, 51.0)).depth(6.0);
    let things = [covered("A"), good("A"), dredged];
    assert_eq!(ask(&things, HERE, 0.0).depth, ChartedDepth::Charted(6.0));
}

#[test]
fn the_worst_zone_of_a_cell_is_its_zone() {
    // Criterion 9.
    let unknown = || {
        let mut t = good("A");
        t.record.values.zone_of_confidence = Value::Unknown;
        t
    };
    for (zones, worst) in [
        (vec![good("A").zone(1), good("A").zone(5)], Value::Given(5)),
        (vec![good("A").zone(5), good("A").zone(1)], Value::Given(5)),
        (vec![good("A").zone(1), unknown()], Value::Unknown),
    ] {
        let mut things = vec![covered("A"), water("A", 5.0)];
        things.extend(zones);
        let answer = ask(&things, HERE, 0.0);
        assert_eq!(answer.zones, vec![("A".to_owned(), worst)]);
        assert!(answer.low_quality);
    }
}

#[test]
fn a_source_states_its_accuracy_and_datum() {
    // Criteria 5 and 6.
    let mut datum = thing("A", Class::SoundingDatumArea, square(9.0, 49.0, 11.0, 51.0));
    datum.record.values.vertical_datum = Value::Given(23);
    let mut rock = thing("A", Class::UnderwaterRock, Shape::Point(east(5.0))).depth(2.0);
    rock.record.values.position_accuracy = Value::Given(10.0);
    rock.record.qualities = vec![crate::model::Quality {
        position: Value::Absent,
        accuracy: Value::Given(25.0),
    }];
    let things = [covered("A"), water("A", 10.0), good("A"), datum, rock];
    let answer = ask(&things, HERE, 10.0);
    let source = answer
        .sources
        .iter()
        .find(|s| s.class == Class::UnderwaterRock)
        .unwrap();
    assert_eq!(source.accuracy, Some(25.0));
    assert_eq!(source.datum, Value::Given(23));
}

#[test]
fn every_mark_value_can_be_absent_empty_or_unreadable() {
    // Criterion 4.
    assert_eq!(marks(&[]), engine_api::Marks::default());
    let numbers = [
        116, 75, 76, 4, 2, 36, 13, 37, 107, 141, 142, 108, 95, 178, 136, 137, 117,
    ];
    let empty: Vec<_> = numbers.iter().map(|&n| attribute(n, "")).collect();
    let read = marks(&empty);
    let unknown = |read: &engine_api::Marks| {
        [
            read.name == Value::Unknown,
            read.colours == Value::Unknown,
            read.colour_pattern == Value::Unknown,
            read.buoy_shape == Value::Unknown,
            read.beacon_shape == Value::Unknown,
            read.lateral == Value::Unknown,
            read.cardinal == Value::Unknown,
            read.light_category == Value::Unknown,
            read.characteristic == Value::Unknown,
            read.group == Value::Unknown,
            read.period == Value::Unknown,
            read.visibility == Value::Unknown,
            read.height == Value::Unknown,
            read.range == Value::Unknown,
            read.sectors
                .first()
                .is_some_and(|sector| sector.from == Value::Unknown),
            read.sectors
                .first()
                .is_some_and(|sector| sector.to == Value::Unknown),
            read.orientation == Value::Unknown,
        ]
    };
    assert_eq!(unknown(&read), [true; 17]);
    let bad: Vec<_> = numbers.iter().map(|&n| attribute(n, "x")).collect();
    let mut expected = [true; 17];
    // Text is as it is written.
    expected[0] = false;
    expected[9] = false;
    assert_eq!(unknown(&marks(&bad)), expected);
}

#[test]
fn the_international_attribute_is_read_before_the_national() {
    // Criterion 4.
    let mut national = attribute(116, "Vert");
    national.national = true;
    let both = [national.clone(), attribute(116, "Green")];
    assert_eq!(marks(&both).name, Value::Given("Green".to_owned()));
    assert_eq!(marks(&[national]).name, Value::Given("Vert".to_owned()));
}

#[test]
fn a_covering_cell_without_a_zone_makes_an_area_low_quality() {
    // Criterion 9.
    let answer = |things: &[Thing]| {
        let stored: Vec<Stored<'_>> = things
            .iter()
            .enumerate()
            .map(|(place, t)| Stored {
                cell: t.cell,
                place,
                class: t.class,
                record: &t.record,
                pieces: &t.pieces,
            })
            .collect();
        let area = Area {
            south: 49.5,
            north: 50.5,
            west: 9.5,
            east: 10.5,
        };
        area_answer(&area, &stored, &[header("A"), header("B")], None)
    };
    assert!(!answer(&[covered("A"), good("A")]).low_quality);
    assert!(answer(&[covered("A"), good("A"), covered("B")]).low_quality);
    assert!(!answer(&[]).low_quality);
}

/// SPEC-0201, criterion 8: what an S-101 mark shows is read from its attribute names.
#[test]
fn an_s101_mark_is_read_by_its_names() {
    let named = |name: &str, text: &str| Attribute {
        code: Code::Name(name.into()),
        text: text.to_owned(),
        national: false,
    };
    let marks = marks(&[
        named("categoryOfLateralMark", "2"),
        named("colour", "3"),
        named("colour", "1"),
        named("buoyShape", "1"),
        named("featureName.name", "Two"),
        named("rhythmOfLight.lightCharacteristic", "2"),
        named("rhythmOfLight.signalPeriod", "4"),
        named("valueOfNominalRange", "1"),
        named("height", "7"),
    ]);
    assert_eq!(marks.lateral, Value::Given(2));
    assert_eq!(marks.colours, Value::Given(vec![3, 1]));
    assert_eq!(marks.buoy_shape, Value::Given(1));
    assert_eq!(marks.name, Value::Given("Two".to_owned()));
    assert_eq!(marks.characteristic, Value::Given(2));
    assert_eq!(marks.period, Value::Given(4.0));
    assert_eq!(marks.range, Value::Given(Distance::from_metres(1_852.0)));
    assert_eq!(marks.height, Value::Given(7.0));
    assert_eq!(marks.cardinal, Value::Absent);
}

/// The S-101 name of what the S-57 number of the attribute means.
fn s101(number: u16) -> Code {
    let limit = "sectorCharacteristics.lightSector.sectorLimit";
    Code::Name(
        match number {
            116 => "featureName.name",
            75 => "colour",
            76 => "colourPattern",
            4 => "buoyShape",
            2 => "beaconShape",
            36 => "categoryOfLateralMark",
            13 => "categoryOfCardinalMark",
            37 => "categoryOfLight",
            107 => "rhythmOfLight.lightCharacteristic",
            141 => "rhythmOfLight.signalGroup",
            142 => "rhythmOfLight.signalPeriod",
            108 => "lightVisibility",
            95 => "height",
            178 => "valueOfNominalRange",
            136 => return Code::Name(format!("{limit}.sectorLimitOne.sectorBearing").into()),
            137 => return Code::Name(format!("{limit}.sectorLimitTwo.sectorBearing").into()),
            117 => "orientationValue",
            _ => panic!("{number}"),
        }
        .into(),
    )
}

/// SPEC-0202: marks are read from what an S-57 cell wrote, under its numbers.
#[test]
fn marks_of_an_s57_feature_are_read_by_number() {
    let by_number = |number, text: &str| Attribute {
        code: Code::Number(number),
        text: text.to_owned(),
        national: false,
    };
    let written = [
        by_number(108, "3"),
        by_number(136, "100"),
        by_number(75, "3,1"),
    ];
    let marks = marks(&written);
    assert_eq!(marks.visibility, Value::Given(vec![3]));
    assert_eq!(
        marks.sectors[0].from,
        Value::Given(Angle::from_degrees(100.0))
    );
    assert_eq!(marks.colours, Value::Given(vec![3, 1]));
}

fn named(path: &str, text: &str) -> Attribute {
    Attribute {
        code: Code::Name(path.into()),
        text: text.to_owned(),
        national: false,
    }
}

#[test]
fn every_sector_of_an_s101_light_is_told() {
    // SPEC-0210, criteria 1, 3 and 4.
    let first = "sectorCharacteristics";
    let second = "sectorCharacteristics[2]";
    let limit = "sectorLimit.sectorLimit";
    let mut written = vec![
        named(&format!("{first}.lightCharacteristic"), "1"),
        named(&format!("{first}.signalPeriod"), "4"),
        named(&format!("{second}.lightCharacteristic"), "2"),
        named(&format!("{second}.signalGroup"), "(2)"),
    ];
    let mut sector = |path: String, colour: &str, from: &str, to: &str| {
        written.push(named(&format!("{path}.colour"), colour));
        written.push(named(&format!("{path}.{limit}One.sectorBearing"), from));
        written.push(named(&format!("{path}.{limit}Two.sectorBearing"), to));
    };
    sector(format!("{first}.lightSector"), "3", "10", "20");
    sector(format!("{first}.lightSector[2]"), "1", "20", "x");
    sector(format!("{second}.lightSector"), "4", "30", "40");
    written.push(named(&format!("{first}.lightSector[2].colour[2]"), "6"));
    written.push(named(
        &format!("{first}.lightSector.valueOfNominalRange"),
        "2",
    ));
    written.push(named(&format!("{first}.lightSector.lightVisibility"), "7"));
    // A directional sector with no limits.
    written.push(named(
        &format!("{second}.lightSector[2].directionalCharacter.orientation.orientationValue"),
        "90",
    ));
    let sectors = marks(&written).sectors;
    let degrees = |d| Value::Given(Angle::from_degrees(d));
    assert_eq!(sectors.len(), 4);
    assert_eq!(
        sectors
            .iter()
            .map(|s| s.colours.clone())
            .collect::<Vec<_>>(),
        [
            Value::Given(vec![3]),
            Value::Given(vec![1, 6]),
            Value::Given(vec![4]),
            Value::Absent,
        ]
    );
    assert_eq!(
        sectors.iter().map(|s| s.from.clone()).collect::<Vec<_>>(),
        [degrees(10.0), degrees(20.0), degrees(30.0), Value::Absent]
    );
    assert_eq!(
        sectors.iter().map(|s| s.to.clone()).collect::<Vec<_>>(),
        [degrees(20.0), Value::Unknown, degrees(40.0), Value::Absent]
    );
    assert_eq!(
        sectors
            .iter()
            .map(|s| s.characteristic.clone())
            .collect::<Vec<_>>(),
        [1, 1, 2, 2].map(Value::Given)
    );
    assert_eq!(sectors[1].period, Value::Given(4.0));
    assert_eq!(sectors[1].group, Value::Absent);
    assert_eq!(sectors[2].group, Value::Given("(2)".to_owned()));
    assert_eq!(sectors[2].period, Value::Absent);
    assert_eq!(
        sectors[0].range,
        Value::Given(Distance::from_metres(3_704.0))
    );
    assert_eq!(sectors[0].visibility, Value::Given(vec![7]));
    assert_eq!(sectors[3].orientation, degrees(90.0));
}

#[test]
fn an_s57_light_has_the_one_sector_it_writes() {
    // SPEC-0210, criterion 2.
    let written = |numbers: &[(u16, &str)]| -> Vec<Attribute> {
        numbers
            .iter()
            .map(|&(number, text)| Attribute {
                code: Code::Number(number),
                text: text.to_owned(),
                national: false,
            })
            .collect()
    };
    let lit = marks(&written(&[(75, "3"), (137, "40"), (107, "2")]));
    assert_eq!(lit.sectors.len(), 1);
    assert_eq!(lit.sectors[0].from, Value::Absent);
    assert_eq!(lit.sectors[0].to, Value::Given(Angle::from_degrees(40.0)));
    assert_eq!(lit.sectors[0].colours, Value::Given(vec![3]));
    assert_eq!(lit.sectors[0].characteristic, Value::Given(2));
    assert!(marks(&written(&[(75, "3"), (107, "2")])).sectors.is_empty());
}

#[test]
fn the_category_of_water_turbulence_is_read_by_its_number_or_its_name() {
    // SPEC-0230, criterion 1.
    let of = |code, text: &str| {
        turbulence_category(&[Attribute {
            code,
            text: text.to_owned(),
            national: false,
        }])
    };
    assert_eq!(of(Code::Number(69), "4"), Some(4));
    assert_eq!(
        of(Code::Name("categoryOfWaterTurbulence".into()), "2"),
        Some(2)
    );
    assert_eq!(of(Code::Number(69), ""), None);
    assert_eq!(turbulence_category(&[]), None);
}
