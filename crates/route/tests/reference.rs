//! SPEC-0003: the channel and traffic cases S3, S13, S15 and S20 (criteria 4, 13, 18 and 23), and
//! the berth and margin cases S22 to S25: criteria 27 to 30 (SPEC-0203, criterion 12). The boat draws 2 m, is
//! 4 m wide and has the margins of the Standard routing profile but where a case states others.

#![allow(clippy::expect_used, clippy::unwrap_used)]

use chart::model::{Attribute, Class, Code, FeatureId, Header, Value, Values};
use chart::pieces::{Piece, Point, Shape};
use chart::plane::{Plane, Xy};
use chart::query::Stored;
use chart::record::Record;
use engine_api::{
    Area, BoatDimensions, ChartQueryError, CheckPoint, Finding, FindingKind, LegSet, NoRoute,
    RouteTiming,
};
use geodesy::Position;
use route::check::{Revision, Source};
use route::router::{Kept, Problem, Solved, solve};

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

    fn attribute(mut self, name: &str, text: &str) -> Self {
        self.record.attributes.push(Attribute {
            code: Code::Name(name.into()),
            text: text.to_owned(),
            national: false,
        });
        self
    }

    fn depth(self, metres: f64) -> Self {
        self.values(|v| {
            v.depth_from = Value::Given(metres);
            v.sounding_depth = Value::Given(metres);
            v.contour_depth = Value::Given(metres);
        })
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

/// The chart of a case: a harbour chart of zone B over everything within 25 km, with water of
/// the depth, and the things.
fn chart(depth: f64, things: impl IntoIterator<Item = Thing>) -> Chart {
    surveyed(3, depth, things)
}

/// [`chart`] with another zone of confidence, as a `CATZOC` code.
fn surveyed(zone: u8, depth: f64, things: impl IntoIterator<Item = Thing>) -> Chart {
    let all = || square(-25_000.0, -25_000.0, 27_000.0, 25_000.0);
    let mut chart = vec![
        thing("B", Class::Coverage, all()).values(|v| v.coverage_category = Value::Given(1)),
        thing("B", Class::DepthArea, all()).depth(depth),
        thing("B", Class::DataQuality, all()).values(|v| v.zone_of_confidence = Value::Given(zone)),
    ];
    chart.extend(things);
    Chart(chart)
}

fn land(west: f64, south: f64, east: f64, north: f64) -> Thing {
    thing("B", Class::Land, square(west, south, east, north))
}

/// The problem of going from one place to another by day with Standard.
fn problem(start: Position, goal: Position) -> Problem {
    let boat = BoatDimensions {
        draft: 2.0,
        air_draft: 15.0,
        beam: 4.0,
    };
    let standard = route::profile::standard();
    Problem {
        channel_preference: 0.25,
        night_begins: standard.night_begins,
        start,
        goal,
        day: route::profile::limits(&boat, &standard.settings),
        night: route::profile::limits(&boat, &standard.night),
        minimum: standard.minimum,
        close: standard.close_quarters,
        timing: RouteTiming::Departing {
            at: 1_782_043_200_000,
            speed: 3.0,
        },
    }
}

struct Found {
    points: Vec<CheckPoint>,
    warnings: Vec<Finding>,
    clear: bool,
}

impl Found {
    /// The set of each leg.
    fn sets(&self) -> Vec<LegSet> {
        self.points
            .iter()
            .skip(1)
            .map(|point| point.set.expect("a set"))
            .collect()
    }

    /// Places 1 m apart along the line, in metres from the origin, each with its leg.
    fn samples(&self) -> Vec<(usize, Xy)> {
        let plane = Plane::at(origin());
        let mut found = Vec::new();
        for (leg, pair) in self.points.windows(2).enumerate() {
            let a = plane.xy(Point::new(pair[0].position));
            let b = plane.xy(Point::new(pair[1].position));
            let steps = (b.x - a.x).hypot(b.y - a.y).ceil().max(1.0) as u32;
            for step in 0..=steps {
                let part = f64::from(step) / f64::from(steps);
                let at = Xy {
                    x: a.x + (b.x - a.x) * part,
                    y: a.y + (b.y - a.y) * part,
                };
                found.push((leg, at));
            }
        }
        found
    }
}

fn solved(problem: &Problem, chart: &Chart) -> Result<Found, NoRoute> {
    match solve(problem, chart, &Kept::default(), &|| None).expect("solved") {
        Solved::Route {
            points,
            warnings,
            check,
            ..
        } => Ok(Found {
            points,
            warnings,
            clear: check.clear,
        }),
        Solved::NoRoute(why) => Err(why),
    }
}

/// The pontoons of a slip 5 m wide that opens to the east, the boat at the origin in it.
fn pontoons() -> [Thing; 3] {
    let pontoon =
        |south: f64, north: f64| thing("B", Class::Pontoon, square(-10.0, south, 10.0, north));
    let head = thing("B", Class::Pontoon, square(-12.0, -3.5, -10.0, 3.5));
    [pontoon(2.5, 3.5), pontoon(-3.5, -2.5), head]
}

/// The basin of the slip: 1.8 m at most, so a boat that draws 2 m is warned of its depth.
fn basin() -> Thing {
    thing("B", Class::DepthArea, square(-80.0, -80.0, 80.0, 80.0)).depth(1.8)
}

fn outside() -> Position {
    at(1_500.0, 0.0)
}

/// The legs under close quarters run from the start to the first under the passage set, and
/// cross no pontoon; a warning names the depth and, by it, the draft.
fn leaves_a_berth(found: &Found) {
    let sets = found.sets();
    let close = sets
        .iter()
        .take_while(|&&set| set == LegSet::CloseQuarters)
        .count();
    assert!(close > 0 && close < sets.len(), "{sets:?}");
    assert!(
        sets[close..].iter().all(|&set| set == LegSet::Passage),
        "{sets:?}"
    );
    assert!(
        found
            .warnings
            .iter()
            .any(|warning| warning.leg < close
                && warning.kind == FindingKind::Shallow { depth: 1.8 }),
        "{:?}",
        found.warnings
    );
    crosses_no_pontoon(found);
}

/// The boat, 2 m either side, stays 0.5 m off the pontoons of the slip.
fn crosses_no_pontoon(found: &Found) {
    for (_, at) in found.samples() {
        if at.x.abs() <= 10.0 {
            assert!(at.y.abs() <= 0.55 || at.y.abs() >= 5.95, "{at:?}");
        }
    }
}

// SPEC-0003, criterion 27.
#[test]
fn a_route_from_a_slip_is_under_close_quarters_until_the_passage_set_holds() {
    let chart = chart(20.0, pontoons().into_iter().chain([basin()]));
    let found = solved(&problem(origin(), outside()), &chart).expect("a route");
    leaves_a_berth(&found);
}

// SPEC-0003, criterion 27: a wide basin whose only entrance is narrower than passage allows.
#[test]
fn a_basin_behind_a_narrow_entrance_is_left_in_close_quarters() {
    let walls = [
        land(-200.0, 100.0, 200.0, 140.0),
        land(-200.0, -140.0, 200.0, -100.0),
        land(-240.0, -140.0, -200.0, 140.0),
        land(200.0, 10.0, 240.0, 140.0),
        land(200.0, -140.0, 240.0, -10.0),
    ];
    let found = solved(&problem(origin(), outside()), &chart(20.0, walls)).expect("a route");
    let sets = found.sets();
    assert_eq!(sets.first(), Some(&LegSet::CloseQuarters), "{sets:?}");
    assert_eq!(sets.last(), Some(&LegSet::Passage), "{sets:?}");
    assert!(found.clear);
}

// SPEC-0003, criterion 28: arriving.
#[test]
fn a_route_to_a_slip_arrives_under_close_quarters() {
    let chart = chart(20.0, pontoons().into_iter().chain([basin()]));
    let mut found = solved(&problem(outside(), origin()), &chart).expect("a route");
    found.points.reverse();
    let sets: Vec<_> = found.points.iter().map(|point| point.set).collect();
    assert_eq!(sets.first(), Some(&Some(LegSet::CloseQuarters)), "{sets:?}");
    assert_eq!(
        sets.iter().rev().nth(1),
        Some(&Some(LegSet::Passage)),
        "{sets:?}"
    );
    crosses_no_pontoon(&found);
}

// SPEC-0003, criterion 28: a rock on the straight way out is gone round (SPEC-0203, criterion 15).
#[test]
fn a_rock_on_the_way_out_of_a_berth_is_gone_round() {
    let rock = thing("B", Class::UnderwaterRock, point(45.0, 0.0))
        .values(|v| v.sounding_depth = Value::Given(0.5));
    let chart = chart(20.0, pontoons().into_iter().chain([basin(), rock]));
    let found = solved(&problem(origin(), outside()), &chart).expect("a route");
    for (_, at) in found.samples() {
        assert!((at.x - 45.0).hypot(at.y) >= 2.0, "{at:?}");
    }
}

// SPEC-0003, criterion 28: no way out, no route.
#[test]
fn there_is_no_route_out_of_a_closed_basin() {
    let breakwater = |west, south, east, north| {
        thing(
            "B",
            Class::ShorelineConstruction,
            square(west, south, east, north),
        )
    };
    let closed = [
        breakwater(-120.0, 100.0, 120.0, 110.0),
        breakwater(-120.0, -110.0, 120.0, -100.0),
        breakwater(-120.0, -110.0, -110.0, 110.0),
        breakwater(110.0, -110.0, 120.0, 110.0),
    ];
    let chart = chart(20.0, pontoons().into_iter().chain([basin()]).chain(closed));
    for (start, goal) in [(origin(), outside()), (outside(), origin())] {
        let why = solved(&problem(start, goal), &chart).err();
        let Some(NoRoute::NoWay(closing)) = why else {
            panic!("{why:?}");
        };
        // The answer names the breakwater.
        assert_eq!(
            closing
                .iter()
                .map(|named| named.found.class)
                .collect::<Vec<_>>(),
            [Some(Class::ShorelineConstruction)]
        );
    }
}

// SPEC-0003, criterion 28: nothing is close quarters in open water.
#[test]
fn a_route_from_open_water_has_no_close_quarters() {
    let found = solved(&problem(origin(), outside()), &chart(20.0, [])).expect("a route");
    assert!(found.sets().iter().all(|&set| set == LegSet::Passage));
}

/// Passage wanting 1 NM from land and accepting 100 m.
fn offshore(start: Position, goal: Position) -> Problem {
    let mut problem = problem(start, goal);
    problem.day.land = 1_852.0;
    problem.night.land = 1_852.0;
    problem.minimum.land = 100.0;
    problem
}

// SPEC-0003, criterion 29: a coast to the south, and past it a strait 1 NM wide.
#[test]
fn a_mile_is_kept_from_land_but_in_a_strait() {
    let coast = land(-25_000.0, -25_000.0, 27_000.0, -2_200.0);
    let north = land(8_000.0, 926.0, 8_500.0, 25_000.0);
    let south = land(8_000.0, -25_000.0, 8_500.0, -926.0);
    let problem = offshore(origin(), at(16_000.0, 0.0));
    let found = solved(&problem, &chart(20.0, [coast, north, south])).expect("a route");
    assert!(found.clear);
    assert!(found.sets().iter().all(|&set| set == LegSet::Passage));
    // To the nearest of the coast and the two walls.
    let nearest = |at: Xy| {
        let wall = |south: f64, north: f64| {
            let east = (8_000.0 - at.x).max(at.x - 8_500.0).max(0.0);
            east.hypot((south - at.y).max(at.y - north).max(0.0))
        };
        (at.y + 2_200.0)
            .min(wall(926.0, 25_000.0))
            .min(wall(-25_000.0, -926.0))
    };
    let mut through = f64::INFINITY;
    for (_, at) in found.samples() {
        let near = nearest(at);
        assert!(near >= 100.0, "{at:?}");
        if (8_000.0..=8_500.0).contains(&at.x) {
            through = through.min(near);
        } else if (at.x - 8_250.0).abs() > 2_500.0 {
            assert!(near >= 1_852.0, "{near} at {at:?}");
        }
    }
    // As far off both sides as the strait allows, within a tenth of its half width.
    assert!(through >= 0.9 * 926.0 - 2.0, "{through}");
    let land: Vec<_> = found
        .warnings
        .iter()
        .filter(|warning| warning.kind == FindingKind::Land)
        .collect();
    assert!(!land.is_empty());
    assert!(
        land.iter()
            .all(|warning| warning.distance.metres() >= 100.0)
    );
}

/// A pass between rocks and a shore, 40 m from one to the other, and nothing else open for
/// 3 km each way but what `other` leaves.
fn pass(zone: u8, other: Option<f64>) -> Chart {
    let mut things = vec![
        land(900.0, 20.0, 1_100.0, other.unwrap_or(25_000.0)),
        land(900.0, -25_000.0, 1_100.0, -20.5),
    ];
    if let Some(south) = other {
        things.push(land(900.0, south + 200.0, 1_100.0, 25_000.0));
    }
    for step in 0..=40 {
        let east = 900.0 + 5.0 * f64::from(step);
        things.push(
            thing("B", Class::UnderwaterRock, point(east, -20.0))
                .values(|v| v.sounding_depth = Value::Given(0.5)),
        );
    }
    surveyed(zone, 20.0, things)
}

// SPEC-0003, criterion 30, in zones A1 and B: B's margin of position, 50 m, is wider than the
// whole pass, and is given up in parts as the clearances are (SPEC-0203, criterion 13).
#[test]
fn a_pass_narrower_than_twice_the_minimum_is_taken_near_its_middle() {
    for zone in [1, 3] {
        near_the_middle(zone);
    }
}

fn near_the_middle(zone: u8) {
    let found = solved(&problem(origin(), at(2_000.0, 0.0)), &pass(zone, None)).expect("a route");
    let sets = found.sets();
    let below: Vec<usize> = (0..sets.len())
        .filter(|&leg| sets[leg] == LegSet::BelowMinimum)
        .collect();
    assert!(!below.is_empty(), "{sets:?}");
    for (leg, at) in found.samples() {
        if (900.0..=1_100.0).contains(&at.x) {
            // To the nearest of the rocks and the shore, within the router's own 5 cm.
            assert!(
                (at.y + 20.0).min(20.0 - at.y) >= 0.8 * 20.0 - 0.05,
                "{at:?}"
            );
            assert_eq!(sets[leg], LegSet::BelowMinimum, "{at:?}");
        }
    }
    for leg in below {
        assert!(
            found.warnings.iter().any(|warning| warning.leg == leg),
            "leg {leg}: {:?}",
            found.warnings
        );
    }
}

// SPEC-0003, criterion 30: a longer way that keeps the minimum is taken.
#[test]
fn a_longer_way_that_keeps_the_minimum_is_taken_instead_of_the_pass() {
    let found = solved(
        &problem(origin(), at(2_000.0, 0.0)),
        &pass(1, Some(1_500.0)),
    )
    .expect("route");
    assert!(found.sets().iter().all(|&set| set == LegSet::Passage));
    assert!(found.samples().iter().any(|(_, at)| at.y > 1_500.0));
}
#[test]
fn zz_probe() {
    let rock = |x, y| {
        thing("B", Class::UnderwaterRock, point(x, y))
            .values(|v| v.sounding_depth = Value::Given(0.5))
    };
    let r = solved(
        &problem(origin(), outside()),
        &chart(20.0, pontoons().into_iter().chain([rock(45.0, 0.0)])),
    );
    eprintln!("{:?}", r.map(|f| (f.clear, f.sets().len())));
}

/// The legs of a route as pairs of places, in metres.
fn legs(found: &Found) -> Vec<[Xy; 2]> {
    let plane = Plane::at(origin());
    found
        .points
        .windows(2)
        .map(|pair| [pair[0], pair[1]].map(|p| plane.xy(Point::new(p.position))))
        .collect()
}

/// The places of a route within a box, 1 m apart.
fn within(found: &Found, west: f64, south: f64, east: f64, north: f64) -> Vec<(usize, Xy)> {
    let mut samples = found.samples();
    samples.retain(|(_, at)| at.x > west && at.x < east && at.y > south && at.y < north);
    samples
}

/// The angle of a leg from due east, degrees, anticlockwise.
fn heading(leg: [Xy; 2]) -> f64 {
    (leg[1].y - leg[0].y)
        .atan2(leg[1].x - leg[0].x)
        .to_degrees()
}

fn lane(west: f64, south: f64, east: f64, north: f64, direction: &str) -> Thing {
    thing("B", Class::TrafficLane, square(west, south, east, north))
        .attribute("orientationValue", direction)
}

fn mark(category: &str, x: f64, y: f64) -> Thing {
    thing("B", Class::LateralBuoy, point(x, y)).attribute("categoryOfLateralMark", category)
}

// SPEC-0003, criterion 4: case S3, a channel 20 m wide with paired lateral marks and a bend. The
// water outside it is too shallow. The direction of buoyage is east, so port-hand marks are on
// the north side and starboard-hand ones on the south.
#[test]
fn s3_a_buoyed_channel_with_a_bend_is_followed_between_its_marks() {
    // The middle of the channel: east to 600 m, then east-north-east.
    let bend = 600.0;
    let middle = move |x: f64| if x < bend { 0.0 } else { (x - bend) * 0.5 };
    let channel = Shape::Area(vec![vec![
        m(-300.0, -10.0),
        m(bend, -10.0),
        m(1500.0, middle(1500.0) - 10.0),
        m(1500.0, middle(1500.0) + 10.0),
        m(bend, 10.0),
        m(-300.0, 10.0),
    ]]);
    let all = || square(-25_000.0, -25_000.0, 27_000.0, 25_000.0);
    let (Shape::Area(mut rings), Shape::Area(hole)) = (all(), channel.clone()) else {
        unreachable!()
    };
    rings.extend(hole);
    let mut things = vec![
        thing("B", Class::Coverage, all()).values(|v| v.coverage_category = Value::Given(1)),
        thing("B", Class::DepthArea, Shape::Area(rings)).depth(1.0),
        thing("B", Class::DepthArea, channel).depth(20.0),
        thing("B", Class::DataQuality, all()).values(|v| v.zone_of_confidence = Value::Given(1)),
        thing("B", Class::LocalDirectionOfBuoyage, all()).attribute("orientationValue", "90"),
    ];
    let gates = [200.0, 500.0, 900.0, 1200.0];
    for x in gates {
        things.push(mark("1", x, middle(x) + 10.0));
        things.push(mark("2", x, middle(x) - 10.0));
    }
    let problem = problem(at(0.0, 0.0), at(1300.0, middle(1300.0)));
    let found = solved(&problem, &Chart(things)).expect("a route");
    let samples = found.samples();
    for (_, at) in &samples {
        assert!((at.y - middle(at.x)).abs() < 10.0, "{at:?}");
    }
    // Each gate is passed, in order, between its two marks.
    let passed: Vec<usize> = gates
        .iter()
        .map(|&x| {
            samples
                .iter()
                .position(|(_, at)| at.x >= x)
                .expect("passed")
        })
        .collect();
    assert!(passed.is_sorted(), "{passed:?}");
}

// SPEC-0003, criterion 13: case S13, a traffic separation scheme, a prohibited area and an
// unsurveyed area. The problem carries no override, so the unsurveyed water is not entered.
#[test]
fn s13_lanes_are_taken_their_way_and_what_is_closed_is_not_entered() {
    let prohibited = thing(
        "B",
        Class::RestrictedArea,
        square(2600.0, -300.0, 3200.0, 300.0),
    )
    .attribute("restriction", "7");
    let unsurveyed = thing(
        "B",
        Class::UnsurveyedArea,
        square(4000.0, -400.0, 4500.0, 200.0),
    );
    let chart = chart(
        20.0,
        [
            lane(800.0, -2_000.0, 1100.0, 2_000.0, "180"),
            thing(
                "B",
                Class::TrafficSeparationZone,
                square(1100.0, -2_000.0, 1300.0, 2_000.0),
            ),
            lane(1300.0, -2_000.0, 1600.0, 2_000.0, "0"),
            prohibited,
            unsurveyed,
        ],
    );
    let problem = problem(at(0.0, 0.0), at(5500.0, 0.0));
    let found = solved(&problem, &chart).expect("a route");
    assert!(found.clear);
    assert!(within(&found, 2600.0, -300.0, 3200.0, 300.0).is_empty());
    assert!(within(&found, 4000.0, -400.0, 4500.0, 200.0).is_empty());
    // A lane running south is crossed heading east or a little south of it, never north of east
    // by more than the tolerance.
    for (west, east) in [(800.0, 1100.0), (1300.0, 1600.0)] {
        for (leg, at) in within(&found, west, -2_000.0, east, 2_000.0) {
            let off = heading(legs(&found)[leg]);
            assert!(off.abs() <= 30.5, "{off} at {at:?}");
        }
    }
}

// SPEC-0003, criterion 18: case S15, a scheme across the direct line, with a profile that allows
// crossing and one that avoids schemes.
#[test]
fn s15_a_scheme_is_crossed_squarely_or_kept_clear_of() {
    let scheme = || {
        chart(
            20.0,
            [
                lane(700.0, -600.0, 900.0, 400.0, "180"),
                thing(
                    "B",
                    Class::TrafficSeparationZone,
                    square(900.0, -600.0, 1100.0, 400.0),
                ),
                lane(1100.0, -600.0, 1300.0, 400.0, "0"),
            ],
        )
    };
    let mut crossing = problem(at(0.0, 0.0), at(2000.0, 300.0));
    let found = solved(&crossing, &scheme()).expect("a route");
    assert!(found.clear);
    for (leg, at) in within(&found, 700.0, -600.0, 1300.0, 400.0) {
        let off = heading(legs(&found)[leg]);
        assert!(off.abs() <= 30.5, "{off} at {at:?}");
    }
    crossing.day.scheme_distance = Some(200.0);
    crossing.night.scheme_distance = Some(200.0);
    let found = solved(&crossing, &scheme()).expect("a route");
    // No part of the way is nearer the scheme than the margin.
    let nearest = found
        .samples()
        .iter()
        .map(|(_, at)| {
            let east = (700.0 - at.x).max(at.x - 1300.0).max(0.0);
            let north = (-600.0 - at.y).max(at.y - 400.0).max(0.0);
            east.hypot(north)
        })
        .fold(f64::INFINITY, f64::min);
    assert!(nearest >= 197.0, "{nearest} {:?}", found.points);
}

// SPEC-0003, criterion 23: case S20, a dredged channel through shallows, for a deep-draft boat
// and for a shallow-draft one that avoids ship channels.
#[test]
fn s20_the_deep_boat_keeps_to_the_channel_and_the_shallow_one_leaves_it() {
    let dredged = || {
        let all = || square(-25_000.0, -25_000.0, 27_000.0, 25_000.0);
        let channel = square(-400.0, -100.0, 2400.0, 100.0);
        let (Shape::Area(mut rings), Shape::Area(hole)) = (all(), channel.clone()) else {
            unreachable!()
        };
        rings.extend(hole);
        Chart(vec![
            thing("B", Class::Coverage, all()).values(|v| v.coverage_category = Value::Given(1)),
            thing("B", Class::DepthArea, Shape::Area(rings)).depth(2.0),
            thing("B", Class::DepthArea, channel.clone()).depth(20.0),
            thing("B", Class::Fairway, channel),
            thing("B", Class::DataQuality, all())
                .values(|v| v.zone_of_confidence = Value::Given(1)),
        ])
    };
    let boat = |draft| BoatDimensions {
        draft,
        air_draft: 15.0,
        beam: 4.0,
    };
    // 5 m of draft: the 2 m outside is too shallow.
    let standard = route::profile::standard();
    let mut deep = problem(at(0.0, 0.0), at(2000.0, 0.0));
    deep.day = route::profile::limits(&boat(5.0), &standard.settings);
    deep.night = route::profile::limits(&boat(5.0), &standard.night);
    let found = solved(&deep, &dredged()).expect("a route");
    let samples = within(&found, 200.0, -25_000.0, 1800.0, 25_000.0);
    assert!(!samples.is_empty());
    for (_, at) in samples {
        // In the channel, and going east the starboard side is the south one.
        assert!((-100.0..0.0).contains(&at.y), "{at:?}");
    }
    // 0.5 m of draft, and a profile that avoids ship channels.
    let mut shallow = problem(at(0.0, 0.0), at(2000.0, 0.0));
    shallow.day = route::profile::limits(&boat(0.5), &standard.settings);
    shallow.night = route::profile::limits(&boat(0.5), &standard.night);
    shallow.day.avoid_ship_channels = true;
    shallow.night.avoid_ship_channels = true;
    let found = solved(&shallow, &dredged()).expect("a route");
    let outside = within(&found, 200.0, -25_000.0, 1800.0, 25_000.0)
        .iter()
        .all(|(_, at)| at.y.abs() > 100.0);
    assert!(outside, "{:?}", found.points);
}
