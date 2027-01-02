//! SPEC-0191, criteria 1 to 3 and 10 to 12: queries of a compiled store through `engine-api`.
//! SPEC-0193, criterion 13. SPEC-0175, criteria 13 and 15.

#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use chart::model::{
    Attribute, Behind, Cell, Class, Code, Edge, EdgeUse, Feature, FeatureId, Geometry, Header,
    Node, Quality, Sounding, SoundingGroup, Staleness, Value, Values,
};
use database::chart::{Charts, Sources};
use database::tides::{Kept, Term};
use engine_api::{
    Area, BoatDimensions, ChartPictureError, ChartQueryError, ChartRead, ChartShape, ChartedDepth,
    CheckPoint, CheckedSimplifyError, Distance, FindingKind, Fit, Id, Leg, LegMethod, LegSet,
    MAX_CHART_FEATURES, Position, Route, RouteAnswer, RoutePoint, RouteTiming, RoutingProblem,
    Saved, Simplify, Stop, TideKind, TideStation, When,
};

#[path = "charts/picture.rs"]
mod picture;

#[path = "charts/profiles.rs"]
mod profiles;

#[path = "charts/router.rs"]
mod router;

struct Dir(PathBuf);

impl Dir {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("charts-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn profile(&self, id: &str, text: &str) {
        let folder = self.0.join("routing-profiles");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join(format!("{id}.toml")), text).unwrap();
    }

    fn add(&self, cell: &Cell) {
        Charts::open(&self.0)
            .unwrap()
            .add(cell, &Sources::new())
            .unwrap();
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn at(longitude: f64, latitude: f64) -> Position {
    Position::from_degrees(latitude, longitude).unwrap()
}

fn header(name: &str, behind: Option<Behind>) -> Header {
    Header {
        name: name.into(),
        agency: 550,
        edition: 1,
        update: 0,
        issued: (2026, 12, 1),
        behind,
        usage: Value::Given(5),
        scale: Value::Given(12_000),
        vertical_datum: Value::Absent,
        sounding_datum: Value::Given(12),
        signing: Default::default(),
    }
}

fn feature(number: u32, class: Class, geometry: Geometry, values: Values) -> Feature {
    Feature {
        id: FeatureId {
            agency: 550,
            number,
            subdivision: 1,
        },
        class,
        source: Code::Number(42),
        name: "".into(),
        geometry,
        values,
        attributes: vec![Attribute {
            code: Code::Name("featureName.name".into()),
            text: format!("thing {number}"),
            national: false,
        }],
        written: Vec::new(),
        links: Vec::new(),
    }
}

/// A cell covering the degree square at (`west`, `south`): coverage, a depth area of `metres`,
/// good quality, and `points` rocks of 1 m along its middle.
fn cell(
    name: &str,
    west: f64,
    south: f64,
    metres: f64,
    points: usize,
    behind: Option<Behind>,
) -> Cell {
    let east = if west + 1.0 > 180.0 {
        west - 359.0
    } else {
        west + 1.0
    };
    let node = |position| Node {
        position,
        quality: Quality::default(),
    };
    let ring = Edge {
        start: 0,
        end: 0,
        between: vec![
            at(east, south),
            at(east, south + 1.0),
            at(west, south + 1.0),
        ],
        quality: Quality::default(),
    };
    let area = || Geometry::Area {
        outer: vec![EdgeUse {
            edge: 0,
            reversed: false,
            data_limit: false,
            masked: false,
        }],
        holes: Vec::new(),
    };
    let mut nodes = vec![node(at(west, south))];
    let mut features = vec![
        feature(
            1,
            Class::Coverage,
            area(),
            Values {
                coverage_category: Value::Given(1),
                ..Values::default()
            },
        ),
        feature(
            2,
            Class::DepthArea,
            area(),
            Values {
                depth_from: Value::Given(metres),
                ..Values::default()
            },
        ),
        feature(
            3,
            Class::DataQuality,
            area(),
            Values {
                zone_of_confidence: Value::Given(2),
                ..Values::default()
            },
        ),
    ];
    for i in 0..points {
        nodes.push(node(at(
            west + (i % 1000) as f64 * 1e-4,
            south + 0.5 + (i / 1000) as f64 * 1e-4,
        )));
        features.push(feature(
            10 + u32::try_from(i).unwrap(),
            Class::UnderwaterRock,
            Geometry::Point(i + 1),
            Values {
                sounding_depth: Value::Given(1.0),
                ..Values::default()
            },
        ));
    }
    Cell::new(
        header(name, behind),
        nodes,
        vec![ring],
        Vec::new(),
        features,
    )
    .unwrap()
}

/// The cell of [`cell`] with no rocks and a special buoy with no light at each place.
fn with_unlit_buoys(places: &[(f64, f64)]) -> Cell {
    let base = cell("C1", 10.0, 50.0, 20.0, 0, None);
    let mut nodes = base.nodes().to_vec();
    let mut features = base.features().to_vec();
    for (number, &(longitude, latitude)) in (10..).zip(places) {
        nodes.push(Node {
            position: at(longitude, latitude),
            quality: Quality::default(),
        });
        features.push(feature(
            number,
            Class::SpecialBuoy,
            Geometry::Point(nodes.len() - 1),
            Values::default(),
        ));
    }
    Cell::new(
        base.header().clone(),
        nodes,
        base.edges().to_vec(),
        base.sounding_groups().to_vec(),
        features,
    )
    .unwrap()
}

fn area(south: f64, north: f64, west: f64, east: f64) -> Area {
    Area {
        south,
        north,
        west,
        east,
    }
}

fn open(dir: &Dir) -> impl ChartRead {
    engine::charts(&dir.0).unwrap()
}

fn metres(m: f64) -> Distance {
    Distance::from_metres(m)
}

#[test]
fn without_a_store_there_is_no_chart() {
    // Criterion 1.
    let dir = Dir::new();
    let charts = open(&dir);
    let depth = charts.depth(at(10.5, 50.5), metres(100.0)).unwrap();
    assert_eq!(depth.depth, ChartedDepth::NoCoverage);
    assert!(depth.cells.is_empty() && depth.sources.is_empty());
    let found = charts
        .features(&area(50.0, 51.0, 10.0, 11.0), None)
        .unwrap();
    assert!(found.features.is_empty() && found.cells.is_empty() && !found.charted);
}

#[test]
fn features_of_an_area_come_as_compiled() {
    // Criterion 2.
    let dir = Dir::new();
    dir.add(&cell("B", 10.0, 50.0, 8.0, 1, None));
    dir.add(&cell("A", 10.0, 50.0, 9.0, 0, None));
    let charts = open(&dir);
    let found = charts.features(&area(50.4, 50.6, 9.9, 10.1), None).unwrap();
    let order: Vec<_> = found
        .features
        .iter()
        .map(|f| (f.cell.as_str(), f.place))
        .collect();
    assert_eq!(
        order,
        [
            ("A", 0),
            ("A", 1),
            ("A", 2),
            ("B", 0),
            ("B", 1),
            ("B", 2),
            ("B", 3)
        ]
    );
    assert!(found.charted && !found.unsurveyed && !found.low_quality);
    let names: Vec<_> = found.cells.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["A", "B"]);
    let rock = &found.features[6];
    assert_eq!(rock.class, Class::UnderwaterRock);
    assert_eq!(rock.source, "42");
    assert_eq!(rock.values.sounding_depth, Value::Given(1.0));
    assert_eq!(rock.marks.name, Value::Given("thing 10".to_owned()));
    assert_eq!(rock.attributes[0].code, "featureName.name");
    assert!(
        matches!(rock.pieces[0].shape, ChartShape::Point(p) if (p.latitude_degrees() - 50.5).abs() < 1e-7)
    );

    let rocks = charts
        .features(&area(50.4, 50.6, 9.9, 10.1), Some(&[Class::UnderwaterRock]))
        .unwrap();
    assert_eq!(rocks.features.len(), 1);
    // The coverage meets the area even when only rocks are asked for.
    assert!(rocks.charted);
    assert_eq!(rocks.cells.len(), 2);
    let away = charts.features(&area(0.0, 1.0, 0.0, 1.0), None).unwrap();
    assert!(away.features.is_empty() && !away.charted);
}

#[test]
fn too_many_features_are_refused() {
    // Criterion 3.
    let dir = Dir::new();
    dir.add(&cell("A", 10.0, 50.0, 8.0, MAX_CHART_FEATURES, None));
    let charts = open(&dir);
    let whole = area(49.0, 52.0, 9.0, 12.0);
    assert_eq!(charts.features(&whole, None), Err(ChartQueryError::TooMany));
    let rocks = charts
        .features(&whole, Some(&[Class::UnderwaterRock]))
        .unwrap();
    assert_eq!(rocks.features.len(), MAX_CHART_FEATURES);
}

/// A covered square of 10 m with one more feature over its middle.
fn with(name: &str, class: Class, depth: Option<f64>, point: bool) -> Cell {
    let (west, south) = (10.0, 50.0);
    let base = cell(name, west, south, 10.0, 0, None);
    let value = depth.map_or(Value::Absent, Value::Given);
    let values = Values {
        depth_from: value.clone(),
        contour_depth: value.clone(),
        sounding_depth: value,
        ..Values::default()
    };
    let mut nodes = base.nodes().to_vec();
    nodes.push(Node {
        position: at(west + 0.5, south + 0.5),
        quality: Quality::default(),
    });
    let mut edges = base.edges().to_vec();
    edges.push(Edge {
        start: 1,
        end: 1,
        between: vec![
            at(west + 0.6, south + 0.5),
            at(west + 0.6, south + 0.6),
            at(west + 0.5, south + 0.6),
        ],
        quality: Quality::default(),
    });
    let used = vec![EdgeUse {
        edge: 1,
        reversed: false,
        data_limit: false,
        masked: false,
    }];
    let (geometry, groups) = if class == Class::Soundings {
        let group = SoundingGroup {
            soundings: vec![Sounding {
                position: at(west + 0.5, south + 0.5),
                depth: depth.unwrap_or_default(),
            }],
            quality: Quality::default(),
        };
        (Geometry::Soundings(vec![0]), vec![group])
    } else if point {
        (Geometry::Point(1), Vec::new())
    } else if class == Class::DepthContour {
        (Geometry::Lines(vec![used]), Vec::new())
    } else {
        let area = Geometry::Area {
            outer: used,
            holes: Vec::new(),
        };
        (area, Vec::new())
    };
    let mut features = base.features().to_vec();
    features.push(feature(9, class, geometry, values));
    Cell::new(header(name, None), nodes, edges, groups, features).unwrap()
}

#[test]
fn everything_that_gives_a_depth_is_read_from_the_store() {
    // Criteria 6 and 7.
    for (class, depth, point, expected) in [
        (Class::Wreck, Some(2.0), true, ChartedDepth::Charted(2.0)),
        (
            Class::Obstruction,
            Some(2.0),
            false,
            ChartedDepth::Charted(2.0),
        ),
        (
            Class::UnderwaterRock,
            Some(2.0),
            true,
            ChartedDepth::Charted(2.0),
        ),
        (
            Class::Soundings,
            Some(3.0),
            true,
            ChartedDepth::Charted(3.0),
        ),
        (
            Class::DepthContour,
            Some(5.0),
            false,
            ChartedDepth::Charted(5.0),
        ),
        (
            Class::DredgedArea,
            Some(4.0),
            false,
            ChartedDepth::Charted(4.0),
        ),
        (Class::Land, None, false, ChartedDepth::Land),
        (Class::UnsurveyedArea, None, false, ChartedDepth::Unsurveyed),
        (
            Class::Wreck,
            None,
            true,
            ChartedDepth::Unknown {
                shallowest: Some(10.0),
            },
        ),
    ] {
        let dir = Dir::new();
        dir.add(&with("A", class, depth, point));
        let answer = open(&dir).depth(at(10.5, 50.5), metres(10.0)).unwrap();
        assert_eq!(answer.depth, expected, "{class:?}");
    }
}

#[test]
fn a_cell_that_is_behind_says_so() {
    // Criterion 10.
    let dir = Dir::new();
    let behind = Behind {
        next: 3,
        why: Staleness::Missing,
    };
    dir.add(&cell("A", 10.0, 50.0, 8.0, 0, Some(behind)));
    let charts = open(&dir);
    let depth = charts.depth(at(10.5, 50.5), metres(0.0)).unwrap();
    assert_eq!(depth.depth, ChartedDepth::Charted(8.0));
    assert_eq!(depth.cells[0].behind, Some(behind));
    let found = charts
        .features(&area(50.0, 51.0, 10.0, 11.0), None)
        .unwrap();
    assert_eq!(found.cells[0].behind, Some(behind));
}

#[test]
fn across_the_180th_meridian() {
    // Criteria 2 and 11.
    let dir = Dir::new();
    dir.add(&cell("A", 179.5, 0.0, 6.0, 0, None));
    let charts = open(&dir);
    for longitude in [179.8, 180.0, -180.0, -179.8] {
        let depth = charts.depth(at(longitude, 0.5), metres(100.0)).unwrap();
        assert_eq!(depth.depth, ChartedDepth::Charted(6.0), "{longitude}");
    }
    let found = charts
        .features(&area(0.0, 1.0, 179.9, -179.9), None)
        .unwrap();
    let order: Vec<_> = found
        .features
        .iter()
        .map(|f| (f.cell.as_str(), f.place))
        .collect();
    assert_eq!(order, [("A", 0), ("A", 1), ("A", 2)]);
    assert_eq!(found.cells.len(), 1);
    // The parts on both sides of the meridian are given.
    let longitudes: Vec<f64> = found.features[1]
        .pieces
        .iter()
        .filter_map(|piece| match &piece.shape {
            ChartShape::Area(rings) => Some(rings.concat()),
            _ => None,
        })
        .flatten()
        .map(|position| position.longitude_degrees())
        .collect();
    assert!(
        longitudes.iter().any(|&l| l > 0.0 && l < 180.0)
            && longitudes.iter().any(|&l| l < 0.0 && l > -180.0),
        "{longitudes:?}"
    );
    assert!(found.charted);
}

#[test]
fn a_bad_request_and_a_bad_store_are_told_apart() {
    // Criterion 12.
    let dir = Dir::new();
    dir.add(&cell("A", 10.0, 50.0, 8.0, 0, None));
    let charts = open(&dir);
    for within in [-1.0, 10_001.0, f64::NAN, f64::INFINITY] {
        assert_eq!(
            charts.depth(at(10.5, 50.5), metres(within)),
            Err(ChartQueryError::BadRequest)
        );
    }
    for bad in [
        area(51.0, 50.0, 10.0, 11.0),
        area(50.0, 91.0, 10.0, 11.0),
        area(f64::NAN, 1.0, 0.0, 1.0),
    ] {
        assert_eq!(
            charts.features(&bad, None),
            Err(ChartQueryError::BadRequest)
        );
    }
    drop(charts);
    let other = Dir::new();
    std::fs::write(other.0.join(database::chart::FILE), b"not a store at all").unwrap();
    assert!(matches!(
        engine::charts(&other.0),
        Err(ChartQueryError::Unreadable(_))
    ));
}

#[test]
fn a_route_is_checked_against_a_compiled_store() {
    // SPEC-0193, criterion 13. One cell of 20 m water from 10° to 11° E with a rock at its middle
    // parallel.
    let leg = |latitude: f64| {
        [
            CheckPoint {
                position: at(10.001, latitude),
                method: LegMethod::Rhumb,
                set: None,
            },
            CheckPoint {
                position: at(10.02, latitude),
                method: LegMethod::Rhumb,
                set: None,
            },
        ]
    };
    let boat = BoatDimensions {
        draft: 2.0,
        air_draft: 15.0,
        beam: 4.0,
    };
    let dir = Dir::new();
    dir.profile(
        "test",
        "schema = 1\nname = \"Test\"\ndangers = 40\nlit_marks = 30\nunlit_marks = 60\n",
    );
    let check = |dir: &Dir, latitude| {
        open(dir)
            .check_route(&leg(latitude), Some(&boat), Some("test"), &RouteTiming::Any)
            .unwrap()
            .check
    };
    let none = check(&dir, 50.5);
    assert!(!none.clear);
    assert_eq!(none.findings[0].kind, FindingKind::NoCoverage);

    // Rocks every 7 m from 10° E.
    dir.add(&cell("C1", 10.0, 50.0, 20.0, 100, None));
    let over = check(&dir, 50.5);
    assert!(!over.clear);
    assert_eq!(over.findings[0].kind, FindingKind::Shallow { depth: 1.0 });
    assert_eq!(over.findings[0].cell.as_deref(), Some("C1"));
    assert_eq!(over.cells[0].name, "C1");
    let away = check(&dir, 50.6);
    assert!(away.clear, "{:?}", away.findings);
}

#[test]
fn a_simplified_route_is_checked_against_the_chart() {
    // SPEC-0175, criteria 13 and 15: a route that goes round the east end of the rocks.
    let dir = Dir::new();
    dir.profile(
        "test",
        "schema = 1\nname = \"Test\"\ndangers = 40\nlit_marks = 30\nunlit_marks = 60\n",
    );
    dir.add(&cell("C1", 10.0, 50.0, 20.0, 100, None));
    let saved = Saved {
        id: Id::parse(&"0".repeat(32)).unwrap(),
        revision: 1,
        data: Route {
            profile: None,
            extras: Default::default(),
            name: "Round".to_owned(),
            note: String::new(),
            points: [(10.005, 50.495), (10.02, 50.5), (10.005, 50.505)]
                .into_iter()
                .map(|(longitude, latitude)| RoutePoint {
                    extras: Default::default(),
                    position: at(longitude, latitude),
                    name: String::new(),
                    waypoint: None,
                    leg: Leg::default(),
                    margins: None,
                })
                .collect(),
        },
    };
    let boat = BoatDimensions {
        draft: 2.0,
        air_draft: 15.0,
        beam: 4.0,
    };
    let request = |fit| Simplify {
        fit,
        keep_named: true,
        keep: Vec::new(),
        marks: Vec::new(),
    };
    let charts = open(&dir);
    let simplified = |fit, stop: &Stop| {
        charts.simplify_checked(&saved, &request(fit), Some(&boat), Some("test"), stop)
    };
    let found = simplified(Fit::Within(5000.0), &Stop::default()).unwrap();
    assert_eq!(found.kept, [0, 1, 2]);
    assert!(matches!(
        simplified(Fit::AtMost(2), &Stop::default()),
        Err(CheckedSimplifyError::Library(
            engine_api::LibraryError::CannotFit { fewest: 3 }
        ))
    ));
    // SPEC-0175, criterion 16: the route's own profile, which is not there, unless the request
    // names one.
    let mut named = saved.clone();
    named.data.profile = Some("missing".to_owned());
    let with = |profile| {
        charts.simplify_checked(
            &named,
            &request(Fit::Within(5000.0)),
            Some(&boat),
            profile,
            &Stop::default(),
        )
    };
    assert!(matches!(
        with(None),
        Err(CheckedSimplifyError::Chart(ChartQueryError::Profile(_)))
    ));
    assert_eq!(with(Some("test")).unwrap().kept, [0, 1, 2]);
    let stop = Stop::default();
    stop.stop();
    assert_eq!(
        simplified(Fit::Within(5000.0), &stop),
        Err(CheckedSimplifyError::Chart(ChartQueryError::Stopped))
    );
}

/// Keeps a tide station at the place, whose height is the metres of M2 about the mean.
fn tide_station(dir: &Dir, position: Position, mean: f64, amplitude: f64) {
    let station = TideStation {
        reference: None,
        id: "T1".into(),
        name: "Test".into(),
        position,
        kind: TideKind::Height,
        datum: Some("MLLW".into()),
        attribution: None,
    };
    let term = Term {
        name: "M2".into(),
        amplitude,
        phase: 0.0,
        line: None,
    };
    database::tides::Tides::open(&dir.0)
        .unwrap()
        .put(&[Kept {
            station,
            mean,
            constituents: vec![term],
            high_water: None,
            offsets: None,
        }])
        .unwrap();
}

#[test]
fn a_route_is_checked_and_planned_with_the_tides() {
    // SPEC-0283, criteria 7 and 9. Water of 3 m, which the boat's 2 m and the margins do not
    // leave enough of, and a tide of a metre about it.
    let boat = BoatDimensions {
        draft: 2.0,
        air_draft: 15.0,
        beam: 4.0,
    };
    let leg = [at(10.5, 50.5), at(10.51, 50.5)].map(|position| CheckPoint {
        position,
        method: LegMethod::Rhumb,
        set: None,
    });
    let dir = Dir::new();
    dir.add(&cell("C1", 10.0, 50.0, 3.0, 0, None));
    let check =
        |timing: &RouteTiming<When>| open(&dir).check_route(&leg, Some(&boat), None, timing);
    let charted = check(&RouteTiming::Any).unwrap();
    assert!(!charted.check.clear);
    assert_eq!(charted.water, vec![None]);

    tide_station(&dir, at(10.5, 50.5), 0.0, 1.0);
    let departing = |at| RouteTiming::Departing {
        at: When::Utc(at),
        speed: 5.0,
    };
    // A day looked through by the hour has a high water and a low one.
    let hours: Vec<i64> = (0..24).map(|hour| hour * 3_600_000).collect();
    let checked: Vec<_> = hours
        .iter()
        .map(|&hour| check(&departing(hour)).unwrap())
        .collect();
    assert!(checked.iter().any(|route| route.check.clear));
    assert!(checked.iter().any(|route| !route.check.clear));
    let water = checked[0].water[0].as_ref().unwrap();
    assert_eq!(water.stations, ["T1"]);

    // A mean high enough is clear at any time, and a planned route is said the same of.
    tide_station(&dir, at(10.5, 50.5), 3.0, 1.0);
    let high = check(&RouteTiming::Any).unwrap();
    assert!(high.check.clear, "{:?}", high.check.findings);
    tide_station(&dir, at(10.5, 50.5), 1.5, 0.2);
    let asked = RoutingProblem {
        start: at(10.5, 50.5),
        goal: at(10.51, 50.5),
        boat: Some(boat),
        profile: None,
        timing: departing(0),
        course: None,
    };
    let planned = open(&dir).plan_route(&asked, &Stop::default()).unwrap();
    if let RouteAnswer::Route(route) = planned {
        let again = open(&dir)
            .check_route(&route.points, Some(&boat), None, &asked.timing)
            .unwrap();
        assert_eq!(route.checked, again);
        assert!(route.checked.water[0].is_some());
    } else {
        panic!("{planned:?}");
    }

    std::fs::write(dir.0.join("tides.sqlite"), "not a database").unwrap();
    assert!(matches!(
        check(&RouteTiming::Any),
        Err(ChartQueryError::Unreadable(_))
    ));
}

// SPEC-0346, criterion 1: water that is deep enough as charted and too shallow at a low tide is
// gone round.
#[test]
fn a_planned_route_keeps_out_of_water_that_a_low_tide_leaves_too_shallow() {
    let boat = BoatDimensions {
        draft: 2.0,
        air_draft: 15.0,
        beam: 4.0,
    };
    let dir = Dir::new();
    // 10 m everywhere, and a shoal of 5 m across the straight way.
    dir.add(&with("C1", Class::DepthArea, Some(5.0), false));
    // A tide that falls 3 m below the chart's datum.
    tide_station(&dir, at(10.55, 50.55), 0.0, 3.0);
    let asked = RoutingProblem {
        start: at(10.47, 50.55),
        goal: at(10.63, 50.55),
        boat: Some(boat),
        profile: None,
        timing: RouteTiming::Any,
        course: None,
    };
    let planned = open(&dir).plan_route(&asked, &Stop::default()).unwrap();
    let RouteAnswer::Route(route) = planned else {
        panic!("{planned:?}");
    };
    assert!(
        route.checked.check.clear,
        "{:?}",
        route.checked.check.findings
    );
    assert!(route.points.len() > 2, "{:?}", route.points);
}

fn planned_between(dir: &Dir) -> engine_api::PlannedRoute {
    let asked = RoutingProblem {
        start: at(10.47, 50.55),
        goal: at(10.63, 50.55),
        boat: Some(BoatDimensions {
            draft: 2.0,
            air_draft: 15.0,
            beam: 4.0,
        }),
        profile: None,
        timing: RouteTiming::Any,
        course: None,
    };
    let planned = open(dir).plan_route(&asked, &Stop::default()).unwrap();
    match planned {
        RouteAnswer::Route(route) => *route,
        other => unreachable!("{other:?}"),
    }
}

// SPEC-0346, criterion 1: with no way that keeps the water, no margin is given up to find one.
#[test]
fn with_no_way_round_the_first_route_and_its_findings_stand() {
    let dir = Dir::new();
    // 5.2 m everywhere, which a fall of 3 m leaves too shallow for the margins of a 2 m boat.
    dir.add(&cell("C1", 10.0, 50.0, 5.2, 0, None));
    tide_station(&dir, at(10.55, 50.55), 0.0, 3.0);
    let route = planned_between(&dir);
    assert!(!route.checked.check.clear);
    assert!(
        route
            .points
            .iter()
            .all(|point| point.set != Some(LegSet::BelowMinimum))
    );
}

// SPEC-0346, criterion 1: the fall that counts where the chart sounds from mean sea level.
#[test]
fn a_planned_route_keeps_the_water_below_mean_sea_level() {
    let shoal = with("C1", Class::DepthArea, Some(4.5), false);
    let from_mean = Header {
        sounding_datum: Value::Given(3),
        ..header("C1", None)
    };
    let dir = Dir::new();
    dir.add(
        &Cell::new(
            from_mean,
            shoal.nodes().to_vec(),
            shoal.edges().to_vec(),
            Vec::new(),
            shoal.features().to_vec(),
        )
        .unwrap(),
    );
    // Never below the station's datum, and 2.5 m below mean sea level.
    tide_station(&dir, at(10.55, 50.55), 3.0, 2.5);
    let route = planned_between(&dir);
    assert!(
        route.checked.check.clear,
        "{:?}",
        route.checked.check.findings
    );
    assert!(route.points.len() > 2);
}

/// SPEC-0323, criterion 1: the tiles of an installed cell, filled and lined as the rules say.
/// SPEC-0350, criteria 1 and 5: and its symbols.
#[test]
fn a_compiled_cell_is_given_as_a_mesh() {
    let dir = Dir::new();
    let mut charts = database::chart::Charts::open(&dir.0).unwrap();
    // The depth area under its S-101 name, which is what the rules portray by.
    let plain = cell("C1", 10.0, 50.0, 20.0, 1, None);
    let mut features = plain.features().to_vec();
    features[1].name = "DepthArea".into();
    features[1].attributes = ["depthRangeMinimumValue", "depthRangeMaximumValue"]
        .map(|name| chart::model::Attribute {
            code: chart::model::Code::Name(name.into()),
            text: "20".to_owned(),
            national: false,
        })
        .to_vec();
    let cell = Cell::new(
        plain.header().clone(),
        plain.nodes().to_vec(),
        plain.edges().to_vec(),
        plain.sounding_groups().to_vec(),
        features,
    )
    .unwrap();
    // One triangle for each area: what is looked at here is the colours, not the shapes.
    let tiles = chart::tiles::cut(&cell, |_, _| vec![0, 1, 2]);
    charts
        .add_with(&cell, &Default::default(), None, &tiles)
        .unwrap();
    let catalogue = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../third-party-data/iho/s101-portrayal-catalogue-2.0.0");
    let request = engine_api::ChartPictureRequest::new("C1", catalogue);
    let charts = engine::charts(&dir.0).unwrap();
    let mesh = engine_api::ChartMeshes::chart_mesh(&charts, &request).unwrap();
    assert!(!mesh.levels.is_empty());
    let finest = &mesh.levels[0];
    assert!(!finest.opaque.is_empty());
    assert!(!mesh.colours.is_empty());
    // The rock is a symbol, stamped at its place (SPEC-0350, criterion 1).
    assert!(
        !mesh.stamps.is_empty() && !mesh.symbols.is_empty(),
        "{:?}",
        mesh.left_out
    );
    assert!(!mesh.left_out.contains_key("PointInstruction"));
    // The request's display category holds (SPEC-0321).
    let mut base = request.clone();
    base.category = engine_api::DisplayCategory::Base;
    let less = engine_api::ChartMeshes::chart_mesh(&charts, &base).unwrap();
    assert!(
        less.left_out.contains_key("DisplayCategory"),
        "{:?}",
        less.left_out
    );
    assert!(less.stamps.len() <= mesh.stamps.len());
    // One cell only.
    let mut two = request.clone();
    two.cells.push("C2".to_owned());
    assert_eq!(
        engine_api::ChartMeshes::chart_mesh(&charts, &two),
        Err(ChartPictureError::Size)
    );
}
