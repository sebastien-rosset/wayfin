//! SPEC-0193, criteria 1 to 12. The leg runs 2 km east from 50° N 10° E. "A" is a cell of usage
//! 3, the others of usage 5. The limits need 2.5 m of water and 16 m overhead.

use chart::model::{Attribute, Class, Code, FeatureId, Header, Link, Value, Values};
use chart::pieces::{Piece, Point, Shape};
use chart::plane::{Plane, Xy};
use chart::record::Record;
use engine_api::{ChartValue, Finding, FindingKind, LegMethod, MAX_FINDINGS};
use geodesy::Position;

mod boundaries;
mod water;

use super::*;

const LIMITS: CheckLimits = CheckLimits {
    draft: 2.0,
    under_keel: 0.5,
    air_draft: 15.0,
    overhead: 1.0,
    beam: 4.0,
    land: 50.0,
    dangers: 40.0,
    lit_marks: 30.0,
    unlit_marks: 60.0,
    structures: 20.0,
    zone_margin: 500.0,
    lane_angle: std::f64::consts::FRAC_PI_6,
    cable_margin: None,
    traffic_rules: true,
    avoid_ship_channels: false,
    scheme_distance: None,
    turbulence_detour: 0.0,
};

fn origin() -> Position {
    Position::from_degrees(50.0, 10.0).unwrap()
}

/// The place `x` metres east and `y` metres north of the start of the leg.
fn m(x: f64, y: f64) -> Point {
    Plane::at(origin()).point(Xy { x, y })
}

fn at(x: f64, y: f64) -> Position {
    let (longitude, latitude) = m(x, y).degrees();
    Position::from_degrees(latitude, longitude).unwrap()
}

#[derive(Clone)]
struct Thing {
    cell: &'static str,
    class: Class,
    record: Record,
    shape: Shape,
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
        shape,
    }
}

impl Thing {
    fn values(mut self, set: impl FnOnce(&mut Values)) -> Self {
        set(&mut self.record.values);
        self
    }

    fn depth(self, metres: f64) -> Self {
        self.values(|v| {
            v.depth_from = Value::Given(metres);
            v.sounding_depth = Value::Given(metres);
            v.contour_depth = Value::Given(metres);
        })
    }

    fn attribute(mut self, code: u16, text: &str) -> Self {
        self.record.attributes.push(Attribute {
            code: s101(code),
            text: text.to_owned(),
            national: false,
        });
        self
    }
}

fn square(west: f64, south: f64, east: f64, north: f64) -> Shape {
    Shape::Area(vec![vec![
        m(west, south),
        m(east, south),
        m(east, north),
        m(west, north),
    ]])
}

fn point(x: f64, y: f64) -> Shape {
    Shape::Point(m(x, y))
}

/// A cell covering everything from -3 to 6 km, with water of the depth and a zone of confidence.
fn sea(cell: &'static str, depth: f64, zone: u8) -> Vec<Thing> {
    let all = || square(-3000.0, -3000.0, 6000.0, 3000.0);
    vec![
        thing(cell, Class::Coverage, all()).values(|v| v.coverage_category = Value::Given(1)),
        thing(cell, Class::DepthArea, all()).depth(depth),
        thing(cell, Class::DataQuality, all())
            .values(|v| v.zone_of_confidence = Value::Given(zone)),
    ]
}

/// Deep water of a harbour chart, zone A1, with the things in it.
fn with(things: impl IntoIterator<Item = Thing>) -> Vec<Thing> {
    let mut all = sea("B", 20.0, 1);
    all.extend(things);
    all
}

struct Chart(Vec<Thing>);

impl Source for Chart {
    fn revision(&self) -> Result<Revision, ChartQueryError> {
        Ok((0, 0))
    }

    fn near(
        &self,
        area: &Area,
        then: &mut dyn FnMut(&[Stored<'_>], &[Header]),
    ) -> Result<(), ChartQueryError> {
        let pieces: Vec<[Piece; 1]> = self
            .0
            .iter()
            .map(|t| {
                [Piece {
                    shape: t.shape.clone(),
                    quality: Default::default(),
                }]
            })
            .collect();
        let unit = |degrees: f64| (degrees * 1e7) as i32;
        let meets = |t: &Thing| {
            t.shape.bounds().is_some_and(|b| {
                b.south <= unit(area.north)
                    && b.north >= unit(area.south)
                    // No test here has an area across 180° that needs both sides told apart.
                    && (area.west > area.east
                        || (b.west <= unit(area.east) && b.east >= unit(area.west)))
            })
        };
        let stored: Vec<Stored<'_>> = self
            .0
            .iter()
            .zip(&pieces)
            .enumerate()
            .filter(|(_, (t, _))| meets(t))
            .map(|(place, (t, pieces))| Stored {
                cell: t.cell,
                place,
                class: t.class,
                record: &t.record,
                pieces,
            })
            .collect();
        let mut names: Vec<&str> = self.0.iter().map(|t| t.cell).collect();
        names.sort_unstable();
        names.dedup();
        let cells: Vec<Header> = names
            .iter()
            .map(|&name| Header {
                name: name.to_owned(),
                agency: 1,
                edition: 1,
                update: 0,
                issued: (2026, 1, 1),
                behind: None,
                usage: Value::Given(if name == "A" { 3 } else { 5 }),
                scale: Value::Given(20_000),
                vertical_datum: Value::Given(17),
                sounding_datum: Value::Given(12),
                signing: Default::default(),
            })
            .collect();
        then(&stored, &cells);
        Ok(())
    }
}

fn line(points: &[Position]) -> Vec<CheckPoint> {
    points
        .iter()
        .map(|&position| CheckPoint {
            position,
            method: LegMethod::Rhumb,
            set: None,
        })
        .collect()
}

fn run(things: Vec<Thing>) -> RouteCheck {
    check(&line(&[origin(), at(2000.0, 0.0)]), &LIMITS, &Chart(things)).unwrap()
}

fn blocking(answer: &RouteCheck) -> Vec<&Finding> {
    answer.findings.iter().filter(|f| f.kind.blocks()).collect()
}

/// The one blocking finding of the thing added to deep water, if any.
fn one(thing: Thing) -> Option<Finding> {
    let answer = run(with([thing]));
    let found = blocking(&answer);
    assert!(found.len() <= 1, "{found:?}");
    assert_eq!(answer.clear, found.is_empty());
    found.first().map(|&f| f.clone())
}

#[test]
fn deep_open_water_is_clear() {
    let answer = run(with([]));
    assert!(answer.clear, "{:?}", answer.findings);
    assert!(answer.findings.is_empty());
    assert_eq!(answer.cells.len(), 1);
}

#[test]
fn bad_lines_and_limits_are_refused() {
    // Criterion 1.
    let chart = Chart(with([]));
    let two = line(&[origin(), at(100.0, 0.0)]);
    for points in [&two[..1], &[][..]] {
        assert_eq!(
            check(points, &LIMITS, &chart),
            Err(ChartQueryError::BadRequest)
        );
    }
    let long = line(&[
        origin(),
        Position::from_degrees(-50.0, -170.0).unwrap(),
        origin(),
    ]);
    assert_eq!(
        check(&long, &LIMITS, &chart),
        Err(ChartQueryError::BadRequest)
    );
    let bad: [fn(&mut CheckLimits); 8] = [
        |l| l.draft = 0.0,
        |l| l.under_keel = 0.05,
        |l| l.air_draft = f64::NAN,
        |l| l.overhead = 51.0,
        |l| l.beam = -1.0,
        |l| l.land = 0.5,
        |l| l.dangers = 5001.0,
        |l| l.structures = f64::INFINITY,
    ];
    for change in bad {
        let mut limits = LIMITS;
        change(&mut limits);
        assert_eq!(
            check(&two, &limits, &chart),
            Err(ChartQueryError::BadRequest),
            "{limits:?}"
        );
    }
}

#[test]
fn land_within_the_clearance_blocks() {
    // Criterion 2: 50 m, half the beam and 5 m of the zone.
    let island = |y: f64| thing("B", Class::Land, square(900.0, y, 1100.0, y + 100.0));
    let found = one(island(-50.0)).unwrap();
    assert_eq!(found.kind, FindingKind::Land);
    assert_eq!(found.distance.metres(), 0.0);
    assert_eq!(found.cell.as_deref(), Some("B"));
    assert!(!found.from_data_quality);
    let near = one(island(30.0)).unwrap();
    assert!((near.distance.metres() - 30.0).abs() < 0.5);
    assert!((near.along.metres() - 900.0).abs() < 110.0);
    assert!(!near.from_data_quality);
    assert!(one(island(55.0)).unwrap().from_data_quality);
    assert_eq!(one(island(59.0)), None);
}

#[test]
fn shoals_and_dangers_block_when_shallower_than_needed() {
    // Criteria 2 and 3: 2.5 m, and 3.025 m in zone A1.
    let cases = |depth: f64, y: f64| {
        [
            thing("B", Class::DepthArea, square(900.0, y, 1100.0, y + 100.0)).depth(depth),
            thing("B", Class::DredgedArea, square(900.0, y, 1100.0, y + 100.0)).depth(depth),
            thing(
                "B",
                Class::DepthContour,
                Shape::Line(vec![m(900.0, y), m(1100.0, y)]),
            )
            .depth(depth),
            thing(
                "B",
                Class::Soundings,
                Shape::Soundings(vec![(m(1000.0, y), depth)]),
            ),
            thing("B", Class::UnderwaterRock, point(1000.0, y)).depth(depth),
            thing("B", Class::Wreck, point(1000.0, y)).depth(depth),
            thing("B", Class::Obstruction, point(1000.0, y)).depth(depth),
        ]
    };
    for shallow in cases(2.0, 30.0) {
        let found = one(shallow).unwrap();
        assert_eq!(found.kind, FindingKind::Shallow { depth: 2.0 });
        assert!(!found.from_data_quality);
    }
    for by_quality in cases(2.8, 30.0) {
        assert!(one(by_quality).unwrap().from_data_quality);
    }
    for deep in cases(3.1, 30.0) {
        assert_eq!(one(deep), None);
    }
    for far in cases(2.0, 48.0) {
        assert_eq!(one(far), None);
    }
}

#[test]
fn unknown_depth_and_unsurveyed_water_block() {
    // Criterion 3.
    for class in [Class::UnderwaterRock, Class::Wreck, Class::Obstruction] {
        let found = one(thing("B", class, point(1000.0, 30.0))).unwrap();
        assert_eq!(found.kind, FindingKind::UnknownDepth);
    }
    let area = thing("B", Class::DepthArea, square(900.0, 30.0, 1100.0, 130.0));
    assert_eq!(one(area).unwrap().kind, FindingKind::UnknownDepth);
    let unsurveyed = thing(
        "B",
        Class::UnsurveyedArea,
        square(900.0, 30.0, 1100.0, 130.0),
    );
    assert_eq!(one(unsurveyed).unwrap().kind, FindingKind::Unsurveyed);
}

#[test]
fn structures_and_marks_block_within_their_clearances() {
    // Criterion 4.
    for class in [
        Class::Pontoon,
        Class::Pylon,
        Class::Dam,
        Class::Gate,
        Class::MooringFacility,
        Class::OffshorePlatform,
        Class::ShorelineConstruction,
    ] {
        let found = one(thing("B", class, point(1000.0, 26.0))).unwrap();
        assert_eq!(found.kind, FindingKind::Structure);
        assert_eq!(one(thing("B", class, point(1000.0, 28.0))), None);
    }
    // A buoy with no light takes the larger of 60 m and 30 m, plus 7 m.
    let buoy = |y: f64| thing("B", Class::LateralBuoy, point(1000.0, y));
    assert_eq!(one(buoy(66.0)).unwrap().kind, FindingKind::Mark);
    assert_eq!(one(buoy(68.0)), None);
    // With a light at its place it takes 30 m.
    let lit = |y: f64| run(with([buoy(y), thing("B", Class::Light, point(1000.0, y))]));
    assert!(lit(38.0).clear);
    assert!(!lit(36.0).clear);
    // A light with no mark is one of the lit.
    assert!(one(thing("B", Class::Light, point(1000.0, 36.0))).is_some());
    assert!(one(thing("B", Class::Light, point(1000.0, 38.0))).is_none());
}

#[test]
fn something_overhead_is_passed_under_only_when_high_enough() {
    // Criterion 5: 15 m of air draft and 1 m above.
    let span = || Shape::Line(vec![m(1000.0, -100.0), m(1000.0, 100.0)]);
    let bridge = |clearance: f64| {
        thing("B", Class::Bridge, span()).values(|v| v.vertical_clearance = Value::Given(clearance))
    };
    let high = run(with([bridge(16.0)]));
    assert!(high.clear);
    assert_eq!(
        high.findings[0].kind,
        FindingKind::PassUnder {
            clearance: 16.0,
            datum: ChartValue::Given(17),
        }
    );
    assert_eq!(
        one(bridge(15.9)).unwrap().kind,
        FindingKind::OverheadTooLow {
            clearance: Some(15.9)
        }
    );
    let unknown = FindingKind::OverheadTooLow { clearance: None };
    assert_eq!(
        one(thing("B", Class::Bridge, span())).unwrap().kind,
        unknown
    );
    // An opening bridge counts as closed.
    let opening = bridge(30.0).values(|v| v.closed_clearance = Value::Given(5.0));
    assert!(one(opening).is_some());
    // A cable states a safe clearance, or none that counts.
    let cable = thing("B", Class::OverheadCable, span())
        .values(|v| v.vertical_clearance = Value::Given(40.0));
    assert_eq!(one(cable.clone()).unwrap().kind, unknown);
    assert!(one(cable.values(|v| v.safe_clearance = Value::Given(20.0))).is_none());
    // Beside the hull is not under it.
    let beside = thing(
        "B",
        Class::Bridge,
        Shape::Line(vec![m(1000.0, 8.0), m(1000.0, 100.0)]),
    );
    assert!(one(beside).is_none());
}

#[test]
fn a_restriction_of_either_kind_of_cell_is_found() {
    // SPEC-0202, criterion 7: converted, written once for each code, and written by S-57 alone,
    // where S-101 does not allow the code on the feature type.
    let over = || square(900.0, -100.0, 1100.0, 100.0);
    let anchorage = || thing("B", Class::AnchorageArea, over());
    let mut s101_cell = anchorage().attribute(131, "3");
    s101_cell.record.attributes.push(Attribute {
        code: Code::Name("restriction[2]".into()),
        text: "7".to_owned(),
        national: false,
    });
    let mut s57_cell = anchorage();
    s57_cell.record.written.push(Attribute {
        code: Code::Number(131),
        text: "7".to_owned(),
        national: false,
    });
    for thing in [s101_cell, s57_cell] {
        let found = one(thing).unwrap();
        assert_eq!(found.kind, FindingKind::EntryProhibited);
    }
}

#[test]
fn restricted_areas_and_traffic_schemes() {
    // Criterion 6.
    let over = || square(900.0, -100.0, 1100.0, 100.0);
    let area = |class, restriction: &str| thing("B", class, over()).attribute(131, restriction);
    assert_eq!(
        one(area(Class::RestrictedArea, "1,7")).unwrap().kind,
        FindingKind::EntryProhibited
    );
    for note in [
        area(Class::RestrictedArea, "8"),
        area(Class::CableArea, "14"),
        area(Class::RestrictedArea, "x"),
        thing("B", Class::CautionArea, over()),
        thing("B", Class::MilitaryPracticeArea, over()),
    ] {
        let answer = run(with([note]));
        assert!(answer.clear);
        assert_eq!(answer.findings[0].kind, FindingKind::Restricted);
    }
    assert!(
        run(with([area(Class::RestrictedArea, "1")]))
            .findings
            .is_empty()
    );
    let zone = run(with([thing("B", Class::TrafficSeparationZone, over())]));
    assert_eq!(zone.findings[0].kind, FindingKind::TrafficZone);

    // The leg runs east, 090.
    let lane = |orient: &str| {
        let answer = run(with([
            thing("B", Class::TrafficLane, over()).attribute(117, orient)
        ]));
        answer.findings.first().map(|f| f.kind.clone())
    };
    assert_eq!(lane("90"), None);
    assert_eq!(lane("119"), None);
    assert_eq!(lane("180"), None);
    assert_eq!(lane("0"), None);
    assert_eq!(lane("270"), Some(FindingKind::AgainstLane));
    assert_eq!(lane("245"), Some(FindingKind::AgainstLane));
    assert_eq!(lane("135"), Some(FindingKind::LaneAngle));
    assert_eq!(lane(""), Some(FindingKind::LaneAngle));
}

#[test]
fn water_no_cell_covers_or_states_blocks() {
    // Criterion 7.
    let cover = |east: f64, north: f64| {
        thing("B", Class::Coverage, square(-3000.0, -3000.0, east, north))
            .values(|v| v.coverage_category = Value::Given(1))
    };
    let water = || {
        thing(
            "B",
            Class::DepthArea,
            square(-3000.0, -3000.0, 6000.0, 3000.0),
        )
        .depth(20.0)
    };
    let kinds = |things: Vec<Thing>| {
        let answer = run(things);
        assert!(!answer.clear);
        blocking(&answer)
            .iter()
            .map(|f| f.kind.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        kinds(vec![cover(1500.0, 3000.0), water()]),
        [FindingKind::NoCoverage]
    );
    // Only the margin is outside: 30 m north of the leg, where 62 m are looked at.
    assert_eq!(
        kinds(vec![cover(6000.0, 30.0), water()]),
        [FindingKind::NoCoverage]
    );
    assert_eq!(
        kinds(vec![cover(6000.0, 3000.0)]),
        [FindingKind::UnknownDepth]
    );
    let hole = thing(
        "B",
        Class::DepthArea,
        square(-3000.0, -3000.0, 1000.0, 3000.0),
    )
    .depth(20.0);
    assert_eq!(
        kinds(vec![cover(6000.0, 3000.0), hole]),
        [FindingKind::UnknownDepth]
    );
    assert_eq!(kinds(Vec::new()), [FindingKind::NoCoverage]);
}

#[test]
fn hazards_on_a_coarse_chart_alone_block() {
    // Criterion 8.
    let mut coarse = sea("A", 20.0, 1);
    assert!(run(coarse.clone()).clear);
    coarse.push(thing("A", Class::Land, square(900.0, 400.0, 1100.0, 600.0)));
    let answer = run(coarse.clone());
    assert_eq!(
        blocking(&answer)
            .iter()
            .map(|f| f.kind.clone())
            .collect::<Vec<_>>(),
        [FindingKind::CoarseChart]
    );
    // The same beside a harbour chart is clear.
    coarse.extend(sea("B", 20.0, 1));
    assert!(run(coarse).clear);
}

#[test]
fn a_coarse_chart_gives_no_shoal_where_a_harbour_chart_is_deep() {
    // Criterion 9.
    let mut things = sea("A", 0.0, 6);
    things.extend(sea("B", 20.0, 1));
    assert!(run(things.clone()).clear);
    things.push(thing("A", Class::Wreck, point(1000.0, 10.0)).depth(1.0));
    let answer = run(things);
    let found = blocking(&answer);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].kind, FindingKind::Shallow { depth: 1.0 });
}

#[test]
fn zones_of_confidence_widen_the_margins() {
    // Criterion 10: in C, 500 m and 2 m + 5 % deeper.
    let mut things = sea("B", 20.0, 4);
    things.push(thing("B", Class::Land, square(900.0, 400.0, 1100.0, 600.0)));
    let answer = run(things);
    assert!(!answer.clear);
    let found = blocking(&answer);
    assert_eq!(found.len(), 1);
    assert!(found[0].from_data_quality);
    assert!(
        answer
            .findings
            .iter()
            .any(|f| f.kind == FindingKind::LowQuality)
    );
    // 2.5 m, and 2 m and 5 % of it: 4.625 m.
    let shallow = run(sea("B", 4.65, 4));
    assert!(shallow.clear, "{:?}", shallow.findings);
    let shallow = run(sea("B", 4.5, 4));
    assert!(blocking(&shallow)[0].from_data_quality);
    // A cell that states no zone is as one unassessed.
    let mut none = sea("B", 4.5, 1);
    none.retain(|t| t.class != Class::DataQuality);
    assert!(!run(none).clear);
    // An accuracy that the feature states is used instead.
    let mut stated = sea("B", 20.0, 4);
    stated.push(
        thing("B", Class::Land, square(900.0, 100.0, 1100.0, 200.0))
            .values(|v| v.position_accuracy = Value::Given(10.0)),
    );
    assert!(run(stated).clear);
}

#[test]
fn what_is_on_the_path_is_found_and_not_what_is_beside_it() {
    // Criterion 11: a leg to the north-east passes (1000, 1000).
    let rock = |x: f64, y: f64| thing("B", Class::UnderwaterRock, point(x, y)).depth(1.0);
    let diagonal = |things: Vec<Thing>| {
        check(
            &line(&[origin(), at(2000.0, 2000.0)]),
            &LIMITS,
            &Chart(things),
        )
        .unwrap()
    };
    assert!(!diagonal(with([rock(1000.0, 1000.0)])).clear);
    assert!(diagonal(with([rock(1500.0, 500.0)])).clear);
    // A second leg is told as leg 1.
    let answer = check(
        &line(&[origin(), at(500.0, 0.0), at(2000.0, 0.0)]),
        &LIMITS,
        &Chart(with([rock(1000.0, 0.0)])),
    )
    .unwrap();
    assert_eq!(answer.findings[0].leg, 1);
    assert!((answer.findings[0].along.metres() - 500.0).abs() < 1.0);
}

#[test]
fn a_great_circle_and_the_180th_meridian() {
    // Criterion 11.
    let start = Position::from_degrees(50.0, 179.9).unwrap();
    let end = Position::from_degrees(50.0, -179.9).unwrap();
    let plane = Plane::at(Position::from_degrees(50.0, 180.0).unwrap());
    // Two areas, one on each side of the meridian, as the store cuts them.
    let sides = |class| {
        [(179.7, 180.0), (-180.0, -179.7)].map(|(west, east): (f64, f64)| {
            let p = |longitude: f64, latitude: f64| Point {
                longitude: (longitude * 1e7).round() as i32,
                latitude: (latitude * 1e7).round() as i32,
            };
            thing(
                "B",
                class,
                Shape::Area(vec![vec![
                    p(west, 49.9),
                    p(east, 49.9),
                    p(east, 50.1),
                    p(west, 50.1),
                ]]),
            )
        })
    };
    let mut things: Vec<Thing> = sides(Class::Coverage)
        .into_iter()
        .map(|t| t.values(|v| v.coverage_category = Value::Given(1)))
        .collect();
    things.extend(sides(Class::DepthArea).map(|t| t.depth(20.0)));
    let points = [
        CheckPoint {
            position: start,
            method: LegMethod::Rhumb,
            set: None,
        },
        CheckPoint {
            position: end,
            method: LegMethod::GreatCircle,
            set: None,
        },
    ];
    let clear = check(&points, &LIMITS, &Chart(things.clone())).unwrap();
    assert!(
        blocking(&clear)
            .iter()
            .all(|f| f.kind != FindingKind::NoCoverage),
        "{:?}",
        clear.findings
    );
    // The great circle runs north of the parallel: about 6 m at its middle.
    let (x, y) = (0.0, 6.0);
    things.push(
        thing(
            "B",
            Class::UnderwaterRock,
            Shape::Point(plane.point(Xy { x, y })),
        )
        .depth(1.0),
    );
    let found = check(&points, &LIMITS, &Chart(things)).unwrap();
    assert!(blocking(&found).iter().any(|f| f.distance.metres() < 3.0));
}

#[test]
fn more_findings_than_are_given_are_told() {
    // Criterion 12.
    let rocks = (0..=MAX_FINDINGS)
        .map(|i| thing("B", Class::UnderwaterRock, point(i as f64, 10.0)).depth(1.0));
    let answer = run(with(rocks));
    assert!(answer.truncated);
    assert!(!answer.clear);
    assert_eq!(answer.findings.len(), MAX_FINDINGS);
}

#[test]
fn piles_farms_booms_and_log_ponds_are_structures() {
    // Criterion 4.
    for class in [
        Class::Pile,
        Class::MarineFarm,
        Class::OilBarrier,
        Class::LogPond,
    ] {
        let found = one(thing("B", class, point(1000.0, 0.0))).unwrap();
        assert_eq!(found.kind, FindingKind::Structure, "{class:?}");
    }
}

#[test]
fn a_restriction_on_a_lane_does_not_hide_its_direction() {
    // Criterion 6.
    let lane = thing(
        "B",
        Class::TrafficLane,
        square(900.0, -100.0, 1100.0, 100.0),
    )
    .attribute(117, "270")
    .attribute(131, "14");
    assert_eq!(one(lane).unwrap().kind, FindingKind::AgainstLane);
}

#[test]
fn a_shoal_sounding_on_a_coarse_chart_alone_blocks_as_too_coarse() {
    // Criterion 8.
    let mut coarse = sea("A", 20.0, 1);
    coarse.push(thing(
        "A",
        Class::Soundings,
        Shape::Soundings(vec![(m(1000.0, 300.0), 0.5)]),
    ));
    let answer = run(coarse);
    assert_eq!(blocking(&answer)[0].kind, FindingKind::CoarseChart);
}

#[test]
fn a_stated_accuracy_counts_up_to_the_widest_margin() {
    // Criterion 10: 42 m of clearance, and at most 500 m for the accuracy.
    let rock = |y: f64| {
        thing("B", Class::UnderwaterRock, point(1000.0, y))
            .depth(1.0)
            .values(|v| v.position_accuracy = Value::Given(5_000.0))
    };
    assert!(one(rock(540.0)).unwrap().from_data_quality);
    assert_eq!(one(rock(545.0)), None);
}

#[test]
fn a_coarse_thing_beyond_the_detailed_coverage_is_not_superseded() {
    // Criteria 9 and 10: the harbour chart covers 200 m each side of the leg, and the coarse one,
    // unassessed, has land 300 m off.
    let strip = || square(-3000.0, -200.0, 6000.0, 200.0);
    let mut things = sea("A", 20.0, 6);
    things.push(thing("A", Class::Land, square(900.0, 300.0, 1100.0, 400.0)));
    things.extend([
        thing("B", Class::Coverage, strip()).values(|v| v.coverage_category = Value::Given(1)),
        thing("B", Class::DepthArea, strip()).depth(20.0),
        thing("B", Class::DataQuality, strip()).values(|v| v.zone_of_confidence = Value::Given(1)),
    ]);
    let answer = run(things);
    assert!(!answer.clear, "{:?}", answer.findings);
}

#[test]
fn a_zone_at_a_hazard_widens_its_margin() {
    // Criterion 10: A1 along the leg, unassessed where the land is.
    let mut things = with([thing("B", Class::Land, square(900.0, 300.0, 1100.0, 400.0))]);
    things.push(
        thing(
            "B",
            Class::DataQuality,
            square(-3000.0, 250.0, 6000.0, 3000.0),
        )
        .values(|v| v.zone_of_confidence = Value::Given(6)),
    );
    let answer = run(things);
    assert!(!answer.clear, "{:?}", answer.findings);
}

// SPEC-0194, criterion 10: the margin of position of zones C, D and U is what the limits say.
#[test]
fn a_smaller_zone_margin_narrows_only_the_zones_worse_than_b() {
    for (zone, narrowed) in [(3, false), (4, true), (5, true), (6, true)] {
        // A rock 200 m north of the leg, in a cell of this zone.
        let found = |zone_margin| {
            let limits = CheckLimits {
                zone_margin,
                ..LIMITS
            };
            let mut things = sea("B", 20.0, zone);
            things.push(thing("B", Class::UnderwaterRock, point(1000.0, 200.0)).depth(1.0));
            let answer =
                check(&line(&[origin(), at(2000.0, 0.0)]), &limits, &Chart(things)).unwrap();
            !answer.clear
        };
        assert_eq!(found(500.0), narrowed, "zone {zone}");
        assert!(!found(50.0), "zone {zone}");
    }
}

// SPEC-0194, criterion 10: the angle says which courses through a lane are silent, and never
// which are against it.
#[test]
fn the_lane_angle_says_what_is_noted_and_not_what_is_against() {
    // The leg runs east, 090.
    let lane = |lane_angle: f64, orient: &str| {
        let limits = CheckLimits {
            lane_angle: lane_angle.to_radians(),
            cable_margin: None,
            traffic_rules: true,
            avoid_ship_channels: false,
            scheme_distance: None,
            turbulence_detour: 0.0,
            ..LIMITS
        };
        let over = square(900.0, -100.0, 1100.0, 100.0);
        let things = with([thing("B", Class::TrafficLane, over).attribute(117, orient)]);
        let answer = check(&line(&[origin(), at(2000.0, 0.0)]), &limits, &Chart(things)).unwrap();
        answer.findings.first().map(|f| f.kind.clone())
    };
    // 20° off the lane's direction, and 20° off square to it.
    for orient in ["110", "20"] {
        assert_eq!(lane(30.0, orient), None, "{orient}");
        assert_eq!(lane(10.0, orient), Some(FindingKind::LaneAngle), "{orient}");
    }
    assert_eq!(lane(45.0, "130"), None);
    // 25° off the reverse stays against the lane however small the angle; 40° off is only noted.
    assert_eq!(lane(5.0, "245"), Some(FindingKind::AgainstLane));
    assert_eq!(lane(45.0, "230"), Some(FindingKind::LaneAngle));
}

// SPEC-0194, criterion 10: what is looked for under the hull is widened by the zone margin too.
#[test]
fn a_smaller_zone_margin_also_narrows_what_is_looked_at_overhead() {
    // A low cable 200 m beside the leg in a cell of zone C.
    let blocked = |zone_margin| {
        let limits = CheckLimits {
            zone_margin,
            ..LIMITS
        };
        let beside = Shape::Line(vec![m(900.0, 200.0), m(1100.0, 200.0)]);
        let cable = thing("B", Class::OverheadCable, beside)
            .values(|v| v.safe_clearance = Value::Given(5.0));
        let mut things = sea("B", 20.0, 4);
        things.push(cable);
        let answer = check(&line(&[origin(), at(2000.0, 0.0)]), &limits, &Chart(things)).unwrap();
        !answer.clear
    };
    assert!(blocked(500.0));
    assert!(!blocked(50.0));
}

// SPEC-0193, criterion 14: a profile may opt in to passing a cable that charts no safe clearance
// on its charted one, less its margin.
#[test]
fn a_cable_is_passed_on_its_charted_clearance_only_when_the_profile_says_so() {
    let span = || Shape::Line(vec![m(1000.0, -100.0), m(1000.0, 100.0)]);
    let charted =
        |class| thing("B", class, span()).values(|v| v.vertical_clearance = Value::Given(40.0));
    let checked = |thing: Thing, cable_margin: Option<f64>| {
        let limits = CheckLimits {
            cable_margin,
            traffic_rules: true,
            avoid_ship_channels: false,
            scheme_distance: None,
            turbulence_detour: 0.0,
            ..LIMITS
        };
        let points = line(&[origin(), at(2000.0, 0.0)]);
        check(&points, &limits, &Chart(with([thing]))).unwrap()
    };
    let low = FindingKind::OverheadTooLow { clearance: None };
    let cable = || charted(Class::OverheadCable);

    assert_eq!(checked(cable(), None).findings[0].kind, low);
    // 15 m of air draft, 1 m above and 24 m more come to the 40 m charted.
    let passed = checked(cable(), Some(24.0));
    assert!(passed.clear);
    assert_eq!(
        passed.findings[0].kind,
        FindingKind::PassUnderCharted {
            clearance: 40.0,
            datum: ChartValue::Given(17),
        }
    );
    assert_eq!(checked(cable(), Some(24.1)).findings[0].kind, low);
    // A safe clearance, where given, is the one that counts.
    let safe = cable().values(|v| v.safe_clearance = Value::Given(10.0));
    assert!(!checked(safe, Some(1.0)).clear);
    // No clearance at all stays impassable, and only cables are meant.
    let none = thing("B", Class::OverheadCable, span());
    assert_eq!(checked(none, Some(1.0)).findings[0].kind, low);
    assert_eq!(
        checked(charted(Class::OverheadPipe), Some(1.0)).findings[0].kind,
        low
    );
}

/// A dredged area across the leg that charts no depth, with the depth taken for it.
fn uncharted(taken: Option<f64>) -> Thing {
    thing(
        "B",
        Class::DredgedArea,
        square(900.0, -100.0, 1100.0, 100.0),
    )
    .values(|v| {
        v.depth_from = Value::Unknown;
        v.depth_taken = taken.map_or(Value::Absent, Value::Given);
    })
}

/// SPEC-0204, criteria 2 and 3.
#[test]
fn a_dredged_area_with_no_depth_is_judged_by_the_depth_taken() {
    let kinds = |taken| {
        run(with([uncharted(taken)]))
            .findings
            .iter()
            .map(|f| f.kind.clone())
            .collect::<Vec<_>>()
    };
    let note = FindingKind::DredgedDepthTaken { depth: 12.0 };
    assert_eq!(kinds(Some(12.0)), [note]);
    assert!(kinds(Some(1.0)).contains(&FindingKind::Shallow { depth: 1.0 }));
    assert!(kinds(None).contains(&FindingKind::UnknownDepth));
}

/// The S-101 name of what the S-57 number of the attribute means.
fn s101(number: u16) -> Code {
    Code::Name(
        match number {
            131 => "restriction",
            117 => "orientationValue",
            36 => "categoryOfLateralMark",
            69 => "categoryOfWaterTurbulence",
            _ => panic!("{number}"),
        }
        .into(),
    )
}

// SPEC-0205, criterion 16: with the traffic rules off, the check says nothing of a lane, a zone or
// a line, and still says what else is there.
#[test]
fn with_the_rules_off_nothing_is_said_of_a_scheme() {
    let limits = CheckLimits {
        traffic_rules: false,
        ..LIMITS
    };
    let over = || square(900.0, -100.0, 1100.0, 100.0);
    let said = |things: Vec<Thing>| {
        let line = line(&[origin(), at(2000.0, 0.0)]);
        let answer = check(&line, &limits, &Chart(things)).unwrap();
        let kinds = answer.findings.iter().map(|f| f.kind.clone());
        kinds.collect::<Vec<_>>()
    };
    let scheme = [
        thing("B", Class::TrafficLane, over()).attribute(117, "270"),
        thing("B", Class::TrafficSeparationZone, over()),
        thing(
            "B",
            Class::TrafficSeparationLine,
            Shape::Line(vec![m(1000.0, -100.0), m(1000.0, 100.0)]),
        ),
    ];
    assert_eq!(said(with(scheme)), []);
    // What may not be entered may not, whatever else the area is.
    let closed = thing("B", Class::TrafficLane, over()).attribute(131, "7");
    assert_eq!(said(with([closed])), [FindingKind::EntryProhibited]);
    // A restriction is noted, and the lane or zone that it is on stays unsaid.
    for class in [Class::TrafficLane, Class::TrafficSeparationZone] {
        let noted = thing("B", class, over())
            .attribute(117, "270")
            .attribute(131, "8");
        assert_eq!(said(with([noted])), [FindingKind::Restricted], "{class:?}");
    }
}

// SPEC-0205, criteria 12, 14 and 16: a leg outside a mark says so, whichever way it is sailed; a
// pair tells the channel side by itself.
#[test]
fn a_leg_that_passes_outside_a_lateral_mark_is_noted() {
    let mark = |category: &str, y: f64| {
        thing("B", Class::LateralBuoy, point(1000.0, y)).attribute(36, category)
    };
    let outside = |checked: &RouteCheck| {
        checked
            .findings
            .iter()
            .filter(|f| f.kind == FindingKind::OutsideChannel)
            .count()
    };
    // A port-hand mark south of its starboard-hand one by 200 m: the channel is between them.
    let pair = |y: f64| with([mark("1", y + 100.0), mark("2", y - 100.0)]);
    assert_eq!(outside(&run(pair(-250.0))), 1);
    assert_eq!(outside(&run(pair(0.0))), 0);
    assert_eq!(outside(&run(pair(250.0))), 1);
    assert!(run(pair(-250.0)).clear);
    // Beyond the reach of a pair, a leg is not passing the mark.
    assert_eq!(outside(&run(pair(-450.0))), 0);
    // With no other mark and no direction, no side is told.
    assert_eq!(outside(&run(with([mark("1", -100.0)]))), 0);
}

// SPEC-0205, criterion 12: a pair set aslant tells a side aslant, which reaches 300 m from the
// mark and no farther.
#[test]
fn the_side_of_a_pair_set_aslant_runs_on_from_each_mark_away_from_the_other() {
    let mark = |category: &str, x: f64, y: f64| {
        thing("B", Class::LateralBuoy, point(x, y)).attribute(36, category)
    };
    // 200 m apart, the port-hand one to the north-east.
    let pair = |y: f64| {
        let part = 100.0 * std::f64::consts::FRAC_1_SQRT_2;
        run(with([
            // A mark with no pair, far off, so that the pair is not measured from one of its own.
            mark("1", 100.0, -700.0),
            mark("1", 1000.0 + part, y + part),
            mark("2", 1000.0 - part, y - part),
        ]))
    };
    let east = |checked: &RouteCheck| {
        let plane = Plane::at(origin());
        checked
            .findings
            .iter()
            .filter(|f| f.kind == FindingKind::OutsideChannel)
            .map(|f| plane.xy(Point::new(f.position)).x.round())
            .collect::<Vec<_>>()
    };
    // Past the port-hand mark, then past the starboard-hand one.
    assert_eq!(east(&pair(-150.0)), [1150.0]);
    assert_eq!(east(&pair(150.0)), [850.0]);
    assert_eq!(east(&pair(-270.0)), [1270.0]);
    assert_eq!(east(&pair(-300.0)), [] as [f64; 0]);
}

// SPEC-0205, criteria 12 to 14: only a stated direction of buoyage gives a single mark a side,
// only a mark of a cell that decides has one, and the answer names the mark's cell.
#[test]
fn only_what_tells_of_buoyage_gives_a_mark_a_side() {
    let mark = |cell: &'static str| {
        thing(cell, Class::LateralBuoy, point(1000.0, -150.0)).attribute(36, "1")
    };
    let around = |class: Class| {
        let all = square(-500.0, -500.0, 2500.0, 500.0);
        thing("B", class, all).attribute(117, "90")
    };
    let outside = |checked: &RouteCheck| {
        checked
            .findings
            .iter()
            .any(|f| f.kind == FindingKind::OutsideChannel)
    };
    let stated = || around(Class::LocalDirectionOfBuoyage);
    assert!(outside(&run(with([mark("B"), stated()]))));
    // Another thing that says which way it goes says nothing of buoyage.
    assert!(!outside(&run(with([
        mark("B"),
        around(Class::CautionArea)
    ]))));
    // A mark of a less detailed cell, where a detailed one covers.
    assert!(!outside(&run(with([mark("A"), stated()]))));
    // A cell that the leg has nothing else of is named for the mark.
    // Its data is good, so that the mark is no hazard so far off.
    let good = thing(
        "C",
        Class::DataQuality,
        square(-500.0, -500.0, 2500.0, 500.0),
    )
    .values(|v| v.zone_of_confidence = Value::Given(1));
    let checked = run(with([mark("C"), stated(), good]));
    assert!(outside(&checked));
    assert!(checked.cells.iter().any(|cell| cell.name == "C"));
}

/// SPEC-0193, criterion 15.
#[test]
fn no_margin_is_worked_out_for_a_thing_too_far_for_any_margin_to_reach() {
    let asked = |north: f64| {
        let things = with([
            thing("B", Class::UnderwaterRock, point(500.0, north)).depth(1.0),
            thing("B", Class::Land, point(800.0, north)),
            thing("B", Class::Bridge, point(1100.0, north)),
        ]);
        let before = ASKED.get();
        run(things);
        ASKED.get() - before
    };
    // Past the clearance and the widest margin; the areas the leg lies in are within both.
    let without = asked(2_900.0);
    assert_eq!(asked(700.0), without);
    // Within them, the margin decides.
    assert!(asked(300.0) > without);
}

fn numbered(mut thing: Thing, number: u32, name: &str) -> Thing {
    thing.record.id.number = number;
    thing.record.name = name.into();
    thing
}

fn linked(mut thing: Thing, targets: &[u32]) -> Thing {
    for &number in targets {
        thing.record.links.push(Link {
            target: FeatureId {
                agency: 1,
                number,
                subdivision: 0,
            },
            association: None,
            role: None,
        });
    }
    thing
}

/// A bridge without a clearance over `shape`, the leg's, that has the span numbered 2.
fn aggregating(shape: Shape) -> Thing {
    linked(
        numbered(thing("B", Class::Bridge, shape), 1, "Bridge"),
        &[2],
    )
}

fn span(shape: Shape, clearance: f64) -> Thing {
    let span = thing("B", Class::Bridge, shape).values(|v| {
        v.vertical_clearance = Value::Given(clearance);
    });
    numbered(span, 2, "SpanFixed")
}

fn found(things: Vec<Thing>) -> Vec<FindingKind> {
    let answer = run(with(things));
    blocking(&answer).iter().map(|f| f.kind.clone()).collect()
}

const UNKNOWN_HEIGHT: FindingKind = FindingKind::OverheadTooLow { clearance: None };

#[test]
fn a_bridge_is_passed_under_where_a_span_covers_it() {
    // SPEC-0209, criteria 1 to 3: 16 m are needed.
    let bridge = || aggregating(square(990.0, -100.0, 1010.0, 100.0));
    let over = |south, north, clearance| span(square(990.0, south, 1010.0, north), clearance);
    let answer = run(with([bridge(), over(-20.0, 20.0, 20.0)]));
    assert!(answer.clear, "{:?}", answer.findings);
    assert_eq!(
        answer
            .findings
            .iter()
            .map(|f| f.kind.clone())
            .collect::<Vec<_>>(),
        [FindingKind::PassUnder {
            clearance: 20.0,
            datum: ChartValue::Given(17),
        }]
    );
    // Beside the leg, and across half the beam.
    assert_eq!(
        found(vec![bridge(), over(30.0, 60.0, 20.0)]),
        [UNKNOWN_HEIGHT]
    );
    assert_eq!(
        found(vec![bridge(), over(0.0, 20.0, 20.0)]),
        [UNKNOWN_HEIGHT]
    );
    assert_eq!(
        found(vec![bridge(), over(-20.0, 20.0, 10.0)]),
        [FindingKind::OverheadTooLow {
            clearance: Some(10.0)
        }]
    );
    // Two spans side by side cover what neither does alone.
    let two = linked(aggregating(square(990.0, -100.0, 1010.0, 100.0)), &[3]);
    let second = numbered(over(0.0, 20.0, 20.0), 3, "SpanOpening");
    assert!(found(vec![two, over(-20.0, 0.0, 20.0), second]).is_empty());
}

#[test]
fn only_its_own_spans_cover_a_bridge_without_a_clearance() {
    // SPEC-0209, criteria 4 and 5.
    let over = || span(square(990.0, -20.0, 1010.0, 20.0), 20.0);
    let shape = || square(990.0, -100.0, 1010.0, 100.0);
    let bridge = || aggregating(shape());
    let unlinked = numbered(thing("B", Class::Bridge, shape()), 1, "Bridge");
    assert_eq!(found(vec![unlinked.clone(), over()]), [UNKNOWN_HEIGHT]);
    // Linked from the span, it is its span all the same.
    assert!(found(vec![unlinked, linked(over(), &[1])]).is_empty());
    let other = numbered(over(), 2, "Bridge");
    assert_eq!(found(vec![bridge(), other]), [UNKNOWN_HEIGHT]);
    let low = bridge().values(|v| v.vertical_clearance = Value::Given(12.0));
    assert_eq!(
        found(vec![low, over()]),
        [FindingKind::OverheadTooLow {
            clearance: Some(12.0)
        }]
    );
    let unreadable = bridge().values(|v| v.vertical_clearance = Value::Unknown);
    assert_eq!(found(vec![unreadable, over()]), [UNKNOWN_HEIGHT]);
}

#[test]
fn a_bridge_drawn_as_a_line_is_covered_by_spans_along_it() {
    // SPEC-0209, criterion 6.
    let line = |south, north| Shape::Line(vec![m(1000.0, south), m(1000.0, north)]);
    let bridge = || aggregating(line(-100.0, 100.0));
    assert!(found(vec![bridge(), span(line(-20.0, 20.0), 20.0)]).is_empty());
    assert_eq!(
        found(vec![bridge(), span(line(1.0, 20.0), 20.0)]),
        [UNKNOWN_HEIGHT]
    );
    // A span drawn as an area covers the line too.
    let area = span(square(990.0, -20.0, 1010.0, 20.0), 20.0);
    assert!(found(vec![bridge(), area]).is_empty());
}

#[test]
fn nothing_but_a_spans_own_cover_opens_a_bridge() {
    // SPEC-0209, criteria 2 and 6: a line covers no area, however near, and a narrow gap or a thin
    // deck is a part of the bridge like any other.
    let deck = || aggregating(square(900.0, -100.0, 1100.0, 100.0));
    let line = Shape::Line(vec![m(1000.0, -20.0), m(1000.0, 20.0)]);
    assert_eq!(found(vec![deck(), span(line, 30.0)]), [UNKNOWN_HEIGHT]);
    let two = |gap: f64| {
        let bridge = linked(aggregating(square(990.0, -100.0, 1010.0, 100.0)), &[3]);
        let below = span(square(990.0, -20.0, 1010.0, -gap), 30.0);
        let above = numbered(span(square(990.0, gap, 1010.0, 20.0), 30.0), 3, "SpanFixed");
        found(vec![bridge, below, above])
    };
    assert_eq!(two(0.9), [UNKNOWN_HEIGHT]);
    assert_eq!(two(0.2), [UNKNOWN_HEIGHT]);
    assert!(two(0.0).is_empty());
    // A span turned against the leg leaves a corner of the bridge open.
    let turned = Shape::Area(vec![vec![
        m(985.0, -20.0),
        m(1007.0, -20.0),
        m(1013.0, 20.0),
        m(985.0, 20.0),
    ]]);
    let bridge = aggregating(square(990.0, -100.0, 1010.0, 100.0));
    assert_eq!(found(vec![bridge, span(turned, 30.0)]), [UNKNOWN_HEIGHT]);
    let thin = aggregating(square(900.0, -0.2, 1100.0, 0.2));
    let elsewhere = span(square(900.0, 60.0, 1100.0, 80.0), 30.0);
    assert_eq!(found(vec![thin, elsewhere.clone()]), [UNKNOWN_HEIGHT]);
    // A bridge of one position is not covered by a span elsewhere.
    let one = aggregating(Shape::Line(vec![m(1000.0, 0.0)]));
    assert_eq!(found(vec![one, elsewhere]), [UNKNOWN_HEIGHT]);
}

#[test]
fn a_long_side_of_a_bridge_is_not_stepped_over() {
    // SPEC-0209, criteria 2 and 6.
    let plane = Plane::at(origin());
    let bridge = Shape::Line(vec![m(1000.3, -20_000.7), m(1000.3, 20_000.0)]);
    let span = Shape::Line(vec![m(1000.3, 500.0), m(1000.3, 600.0)]);
    let (a, b) = (Xy { x: 0.0, y: 0.0 }, Xy { x: 2000.0, y: 0.0 });
    for within in [0.3, 2.0, 40.0] {
        assert!(open_beside_spans(&plane, &bridge, &[&span], a, b, within));
    }
}

#[test]
fn a_bridge_too_intricate_to_judge_stays_shut() {
    // SPEC-0209, criterion 8.
    let plane = Plane::at(origin());
    let mut comb: Vec<Point> = (0..400)
        .map(|tooth| {
            m(
                990.0 + f64::from(tooth % 2) * 20.0,
                -20.0 + f64::from(tooth) * 0.1,
            )
        })
        .collect();
    comb.push(m(980.0, 20.0));
    let span = square(900.0, -100.0, 1100.0, 100.0);
    let (a, b) = (Xy { x: 0.0, y: 0.0 }, Xy { x: 2000.0, y: 0.0 });
    let shape = Shape::Area(vec![comb]);
    assert!(open_beside_spans(&plane, &shape, &[&span], a, b, 50.0));
}

#[test]
fn a_corner_of_the_window_and_thin_strips_are_looked_at() {
    // SPEC-0209, criterion 2: a deck across the end of the leg, and many sides close to each other.
    let plane = Plane::at(origin());
    let (a, b) = (Xy { x: 0.0, y: 0.0 }, Xy { x: 100.0, y: 0.0 });
    let far = square(100.0, 30.0, 200.0, 50.0);
    let deck = Shape::Area(vec![vec![
        m(61.0, -50.0),
        m(80.0, -50.0),
        m(180.0, 50.0),
        m(161.0, 50.0),
    ]]);
    for (a, b) in [(a, b), (b, a)] {
        assert!(open_beside_spans(&plane, &deck, &[&far], a, b, 10.0));
    }
    let star = Shape::Area(vec![
        (0..121)
            .map(|corner| {
                let turn = f64::from(corner * 60 % 121) / 121.0 * std::f64::consts::TAU;
                m(20.0 + 12.0 * turn.cos(), 12.0 * turn.sin())
            })
            .collect(),
    ]);
    let block = square(60.0, -0.5, 70.0, 0.5);
    assert!(open_beside_spans(&plane, &block, &[&star], a, b, 10.0));
    // A side of a few centimetres with nothing on it is not covered by a span elsewhere.
    let short = Shape::Line(vec![m(50.0, 0.0), m(50.0, 0.03)]);
    assert!(open_beside_spans(&plane, &short, &[&far], a, b, 10.0));
}

// SPEC-0205, criteria 10, 14, 16 and 17: a leg in or across a fairway says to keep out of the way,
// and with the traffic rules off nothing is said of it.
#[test]
fn a_leg_in_or_across_a_fairway_says_to_keep_out_of_the_way() {
    let fairway = |west: f64, south: f64, east: f64, north: f64| {
        thing("B", Class::Fairway, square(west, south, east, north))
    };
    let noted = |checked: &RouteCheck| {
        checked
            .findings
            .iter()
            .filter(|f| f.kind == FindingKind::InFairway)
            .count()
    };
    // Along it, across it, and past it.
    let along = run(with([fairway(-100.0, -100.0, 2100.0, 100.0)]));
    assert!(along.clear);
    assert_eq!(noted(&along), 1);
    assert_eq!(
        noted(&run(with([fairway(900.0, -500.0, 1100.0, 500.0)]))),
        1
    );
    assert_eq!(noted(&run(with([fairway(-100.0, 10.0, 2100.0, 200.0)]))), 0);
    let limits = CheckLimits {
        traffic_rules: false,
        ..LIMITS
    };
    let chart = with([fairway(-100.0, -100.0, 2100.0, 100.0)]);
    let checked = check(&line(&[origin(), at(2000.0, 0.0)]), &limits, &Chart(chart)).unwrap();
    assert_eq!(noted(&checked), 0);
}

// SPEC-0205, criteria 8 and 14: a leg that runs along a wide fairway on its port side says so; one
// on the starboard side, across it, or in a narrow one does not.
#[test]
fn a_leg_on_the_port_side_of_a_fairway_is_noted() {
    let noted = |shape: Shape| {
        run(with([thing("B", Class::Fairway, shape)]))
            .findings
            .iter()
            .any(|f| f.kind == FindingKind::PortSideOfFairway)
    };
    // The leg goes east along y = 0: port of a middle to its south.
    assert!(noted(square(-600.0, -300.0, 2600.0, 100.0)));
    assert!(!noted(square(-600.0, -100.0, 2600.0, 300.0)));
    assert!(!noted(square(900.0, -900.0, 1100.0, 500.0)));
    assert!(!noted(square(-600.0, -45.0, 2600.0, 25.0)));
}

// SPEC-0205, criteria 4 and 14: a leg within the distance of a scheme that is avoided names
// Rule 10, and says nothing where none is avoided.
#[test]
fn a_leg_near_a_scheme_that_is_avoided_says_so() {
    let noted = |north: f64, distance: Option<f64>| {
        let lane = thing(
            "B",
            Class::TrafficLane,
            square(500.0, north, 1500.0, north + 100.0),
        );
        let limits = CheckLimits {
            scheme_distance: distance,
            ..LIMITS
        };
        let chart = Chart(with([lane.attribute(117, "90")]));
        check(&line(&[origin(), at(2000.0, 0.0)]), &limits, &chart)
            .unwrap()
            .findings
            .iter()
            .any(|f| f.kind == FindingKind::NearScheme)
    };
    assert!(noted(100.0, Some(200.0)));
    // At the distance itself, where a route that keeps clear runs.
    assert!(noted(200.0, Some(200.0)));
    assert!(!noted(300.0, Some(200.0)));
    assert!(!noted(100.0, None));
}

// SPEC-0205, criteria 4, 16 and 17: a scheme is looked for as far as the distance to keep from
// it, however far that is, and not at all with the traffic rules off.
#[test]
fn a_scheme_far_off_is_noted_as_far_as_the_distance_to_keep() {
    let noted = |traffic_rules: bool| {
        let lane = thing(
            "B",
            Class::TrafficLane,
            square(500.0, 3250.0, 1500.0, 3350.0),
        );
        let limits = CheckLimits {
            traffic_rules,
            scheme_distance: Some(3000.0),
            turbulence_detour: 0.0,
            ..LIMITS
        };
        let chart = Chart(with([lane.attribute(117, "90")]));
        check(&line(&[origin(), at(2000.0, 0.0)]), &limits, &chart)
            .unwrap()
            .findings
            .iter()
            .any(|f| f.kind == FindingKind::NearScheme)
    };
    assert!(noted(true));
    assert!(!noted(false));
}

#[test]
fn a_thing_of_a_cell_with_no_zone_beside_the_leg_has_the_zone_stated_where_it_is() {
    // Criterion 10: "for one thing, those as near the leg as it is". Cell A is surveyed along the
    // leg; cell B states its zone only from 250 m north of it, where its land is.
    let north = || square(-3000.0, 250.0, 6000.0, 3000.0);
    let found = |zone| {
        let mut things = sea("A", 20.0, 1);
        things.extend([
            thing("B", Class::Land, square(900.0, 300.0, 1100.0, 400.0)),
            thing("B", Class::DataQuality, north())
                .values(|v| v.zone_of_confidence = Value::Given(zone)),
        ]);
        run(things)
    };
    let land = |zone| {
        found(zone)
            .findings
            .iter()
            .any(|one| one.kind == FindingKind::Land)
    };
    assert!(!land(1), "{:?}", found(1).findings);
    assert!(land(6));
}

// SPEC-0230, criteria 2, 3 and 8: turbulence within 500 m is found with its category and does not
// block; with a detour of 0 nothing is said.
#[test]
fn water_turbulence_is_noted_and_never_blocks() {
    let found = |north: f64, turbulence_detour: f64| {
        let limits = CheckLimits {
            turbulence_detour,
            ..LIMITS
        };
        let things =
            with([thing("B", Class::WaterTurbulence, point(1000.0, north)).attribute(69, "3")]);
        check(&line(&[origin(), at(2000.0, 0.0)]), &limits, &Chart(things)).unwrap()
    };
    let near = found(490.0, 1.0);
    assert!(near.clear, "{:?}", near.findings);
    let [one] = near.findings.as_slice() else {
        panic!("{:?}", near.findings);
    };
    assert_eq!(one.kind, FindingKind::Turbulence { category: Some(3) });
    assert_eq!(one.cell.as_deref(), Some("B"));
    // The answer lists the cell it came from.
    let cells: Vec<&str> = near.cells.iter().map(|cell| cell.name.as_str()).collect();
    assert_eq!(cells, ["B"]);
    assert!(found(510.0, 1.0).findings.is_empty());
    assert!(found(490.0, 0.0).findings.is_empty());
}

#[test]
fn a_shortcut_takes_on_nothing_that_the_legs_it_replaces_were_clear_of() {
    // SPEC-0175, criterion 13. The line goes round, 500 m north, of a place 1 km along.
    let line = |north: f64| {
        [(0.0, 0.0), (1000.0, north), (2000.0, 0.0)].map(|(x, y)| CheckPoint {
            position: at(x, y),
            method: LegMethod::Rhumb,
            set: None,
        })
    };
    let area = |class| thing("B", class, square(900.0, -100.0, 1100.0, 100.0));
    let may = |things: Vec<Thing>, north| {
        may_replace(&line(north), &LIMITS, &Chart(things), None).unwrap()
    };
    assert!(may(with([]), 500.0));
    // What blocks, and what is only noted.
    for class in [Class::Land, Class::CautionArea] {
        assert!(!may(with([area(class)]), 500.0), "{class:?}");
    }
    // The line itself is in the area to take care in, so the shortcut takes on nothing.
    assert!(may(with([area(Class::CautionArea)]), 0.0));
    // Another area to take care in is not the one that the legs cross.
    let north = thing("B", Class::CautionArea, square(900.0, 400.0, 1100.0, 600.0));
    assert!(!may(with([north, area(Class::CautionArea)]), 500.0));
    // A note of another kind than those of the rules does not hold a shortcut back.
    assert!(may(sea("B", 20.0, 4), 500.0));
    // Nor does one that only the shortcut has: a patch of a poor survey on the straight line.
    let mut patch = sea("C", 20.0, 4);
    for part in &mut patch {
        part.shape = square(900.0, -100.0, 1100.0, 100.0);
    }
    let straight = check(&line(0.0), &LIMITS, &Chart(with(patch.clone()))).unwrap();
    assert!(
        straight
            .findings
            .iter()
            .any(|f| f.kind == FindingKind::LowQuality),
        "{:?}",
        straight.findings
    );
    assert!(may(with(patch), 500.0));
}
