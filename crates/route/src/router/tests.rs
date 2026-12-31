//! SPEC-0199, criteria 1 to 11. The passage runs 2 km east from 50° N 10° E over 20 m of water
//! charted to zone of confidence A1. The boat needs 2.5 m of water and 50 m from land by day.

use std::cell::Cell;

use chart::model::{Attribute, Class, Code, FeatureId, Header, Value, Values};
use chart::pieces::{Piece, Point, Shape};
use chart::plane::{Plane, Xy};
use chart::query::Stored;
use chart::record::Record;
use engine_api::{Area, CloseQuarters, Margins, NightBegins};
use geodesy::sun;

use super::*;

use crate::check::Revision;

mod avoid;
mod berth;
mod binding;
mod buoyage;
mod channel;
mod close;
mod course;
mod fairway;
mod limits;
mod long;
mod margins;
mod sets;
mod traffic;
mod turbulence;

const DAY: CheckLimits = CheckLimits {
    draft: 2.0,
    under_keel: 0.5,
    air_draft: 15.0,
    overhead: 1.0,
    beam: 4.0,
    land: 50.0,
    dangers: 40.0,
    lit_marks: 30.0,
    unlit_marks: 30.0,
    structures: 20.0,
    zone_margin: 500.0,
    lane_angle: std::f64::consts::FRAC_PI_6,
    cable_margin: None,
    traffic_rules: true,
    avoid_ship_channels: false,
    scheme_distance: None,
    turbulence_detour: 0.0,
};

/// The night keeps farther from unlit marks.
const NIGHT: CheckLimits = CheckLimits {
    unlit_marks: 150.0,
    ..DAY
};

/// Never nearer than the wanted values, so that only what is below them is given up.
const LEAST: Margins = Margins {
    under_keel: 0.5,
    land: 50.0,
    dangers: 40.0,
    lit_marks: 30.0,
    unlit_marks: 30.0,
    structures: 20.0,
    zone_margin: 500.0,
};

/// Close quarters that add nothing to [`LEAST`].
const NOT_CLOSE: CloseQuarters = CloseQuarters {
    margins: LEAST,
    length: 50.0,
};

/// Noon and midnight at midsummer.
const NOON: i64 = 1_782_043_200_000;
const MIDNIGHT: i64 = NOON + 12 * 3_600_000;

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

/// A cell covering everything within 25 km, with water of the depth and a zone of confidence.
fn sea(cell: &'static str, depth: f64, zone: u8) -> Vec<Thing> {
    let all = || square(-25_000.0, -25_000.0, 27_000.0, 25_000.0);
    vec![
        thing(cell, Class::Coverage, all()).values(|v| v.coverage_category = Value::Given(1)),
        thing(cell, Class::DepthArea, all()).depth(depth),
        thing(cell, Class::DataQuality, all())
            .values(|v| v.zone_of_confidence = Value::Given(zone)),
    ]
}

/// Deep water of a harbour chart, zone A1, with the things in it.
fn with(things: impl IntoIterator<Item = Thing>) -> Chart {
    let mut all = sea("B", 20.0, 1);
    all.extend(things);
    Chart(all)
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

fn problem(timing: RouteTiming) -> Problem {
    Problem {
        start: origin(),
        goal: at(2000.0, 0.0),
        day: DAY,
        night: NIGHT,
        minimum: LEAST,
        close: NOT_CLOSE,
        channel_preference: 0.0,
        night_begins: NightBegins::Sunset,
        timing,
    }
}

fn by_day() -> Problem {
    problem(RouteTiming::Departing {
        at: NOON,
        speed: 3.0,
    })
}

/// The route's places and length; it must be clear.
fn route(problem: &Problem, chart: &Chart) -> (Vec<Position>, f64) {
    match solve(problem, chart, &Kept::default(), &|| None).unwrap() {
        Solved::Route {
            points,
            length,
            legs,
            check,
            warnings,
            cut_short,
        } => {
            assert!(!cut_short);
            assert!(check.clear, "{check:?}");
            assert_eq!(warnings, []);
            assert_eq!(legs.len() + 1, points.len());
            let places: Vec<_> = points.iter().map(|p| p.position).collect();
            assert_eq!(places.first(), Some(&problem.start));
            assert_eq!(places.last(), Some(&problem.goal));
            (places, length.metres())
        }
        Solved::NoRoute(why) => panic!("no route: {why:?}"),
    }
}

fn none(problem: &Problem, chart: &Chart) -> NoRoute {
    match solve(problem, chart, &Kept::default(), &|| None).unwrap() {
        Solved::NoRoute(why) => why,
        Solved::Route { points, .. } => panic!("a route: {points:?}"),
    }
}

/// The route's places and what it warns of; it must be clear of what it was searched under.
fn warned(problem: &Problem, chart: &Chart) -> (Vec<Position>, Vec<Finding>) {
    match solve(problem, chart, &Kept::default(), &|| None).unwrap() {
        Solved::Route {
            points,
            check,
            warnings,
            ..
        } => {
            assert!(check.clear, "{check:?}");
            (points.iter().map(|p| p.position).collect(), warnings)
        }
        Solved::NoRoute(why) => panic!("no route: {why:?}"),
    }
}

/// The nearest that the line comes to the place, in metres.
fn passes(places: &[Position], x: f64, y: f64) -> f64 {
    let plane = Plane::at(origin());
    places
        .windows(2)
        .map(|pair| {
            let a = plane.xy(Point::new(pair[0]));
            let b = plane.xy(Point::new(pair[1]));
            chart::plane::point_to_edge(Xy { x, y }, a, b)
        })
        .fold(f64::INFINITY, f64::min)
}

fn island() -> Thing {
    thing("B", Class::Land, square(800.0, -300.0, 1200.0, 300.0))
}

/// Criterion 1.
#[test]
fn open_water_is_crossed_straight() {
    let (places, length) = route(&by_day(), &with([]));
    assert_eq!(places.len(), 2);
    assert!((length - 2000.0).abs() < 5.0, "{length}");
}

/// Criteria 2, 10 and 11.
#[test]
fn an_island_is_gone_round_the_short_way() {
    let chart = with([island()]);
    let (places, length) = route(&by_day(), &chart);
    // Round the corners at 57 m off: 876 m, 400 m and 876 m.
    assert!(length > 2100.0 && length < 2152.0 * 1.1, "{length}");
    for x in [800.0, 1200.0] {
        let near = passes(&places, x, 300.0).min(passes(&places, x, -300.0));
        assert!(near >= 52.0, "{near}");
    }
    assert_eq!(route(&by_day(), &chart).0, places);
}

/// Criterion 3.
#[test]
fn the_profile_says_how_far_off_to_pass() {
    let mut wide = by_day();
    wide.day.land = 250.0;
    let chart = with([island()]);
    let (places, length) = route(&wide, &chart);
    let near = |places: &[Position]| {
        [-300.0, 300.0]
            .into_iter()
            .flat_map(|y| [passes(places, 800.0, y), passes(places, 1200.0, y)])
            .fold(f64::INFINITY, f64::min)
    };
    assert!(near(&places) >= 250.0, "{}", near(&places));
    assert!(length > route(&by_day(), &chart).1 + 100.0);
}

/// Criterion 4.
#[test]
fn a_shoal_is_crossed_only_by_a_boat_that_floats_over_it() {
    let shoal = thing("B", Class::DepthArea, square(800.0, -300.0, 1200.0, 300.0)).depth(4.0);
    let chart = with([shoal]);
    assert_eq!(route(&by_day(), &chart).0.len(), 2);
    let mut deep = by_day();
    deep.day.draft = 4.0;
    deep.night.draft = 4.0;
    let (places, length) = route(&deep, &chart);
    assert!(places.len() > 2 && length > 2050.0, "{length}");
}

/// Criterion 5.
#[test]
fn an_unlit_mark_is_given_more_room_in_the_dark() {
    let chart = with([thing("B", Class::SpecialBuoy, point(1000.0, 100.0))]);
    assert_eq!(route(&by_day(), &chart).0.len(), 2);
    for timing in [
        RouteTiming::Departing {
            at: MIDNIGHT,
            speed: 3.0,
        },
        RouteTiming::Arriving {
            at: MIDNIGHT,
            speed: 3.0,
        },
        RouteTiming::Any,
    ] {
        let (places, _) = route(&problem(timing), &chart);
        let near = passes(&places, 1000.0, 100.0);
        assert!(near >= 150.0, "{timing:?}: {near}");
    }
}

/// Two walls of land across the way with a gap between them, from a start beside the gap.
fn walls(gap: f64) -> (Problem, Chart) {
    let wall = |from: f64, to: f64| thing("B", Class::Land, square(900.0, from, 1100.0, to));
    let chart = with([wall(-24_000.0, -gap / 2.0), wall(gap / 2.0, 24_000.0)]);
    let mut beside = by_day();
    beside.start = at(0.0, 500.0);
    (beside, chart)
}

/// Criterion 6.
#[test]
fn a_gap_is_taken_when_it_is_wide_enough() {
    let (problem, chart) = walls(200.0);
    let (places, _) = route(&problem, &chart);
    assert!(passes(&places, 1000.0, 0.0) < 50.0);
    // Narrower than the boat.
    let (problem, chart) = walls(3.0);
    assert!(matches!(none(&problem, &chart), NoRoute::NoWay(_)));
}

/// Criterion 7. An end on land with no water near is named; nearer to water it is joined to it
/// (SPEC-0203, criterion 8).
#[test]
fn an_end_far_inside_land_is_named() {
    let near = |x: f64| {
        with([thing(
            "B",
            Class::Land,
            square(x - 80.0, -100.0, x + 120.0, 100.0),
        )])
    };
    let why = none(&by_day(), &near(-20.0));
    assert!(
        matches!(&why, NoRoute::StartNotClear(found) if found[0].found.class == Some(Class::Land)),
        "{why:?}"
    );
    let why = none(&by_day(), &near(1980.0));
    assert!(matches!(why, NoRoute::GoalNotClear(_)), "{why:?}");
}

/// Criterion 8.
#[test]
fn what_is_overhead_or_barred_is_kept_out_of() {
    let across = || square(900.0, -400.0, 1100.0, 400.0);
    let cable = Shape::Line(vec![m(1000.0, -400.0), m(1000.0, 400.0)]);
    let low =
        thing("B", Class::OverheadCable, cable).values(|v| v.safe_clearance = Value::Given(5.0));
    let prohibited = thing("B", Class::RestrictedArea, across()).attribute(131, "7");
    let against = thing("B", Class::TrafficLane, across()).attribute(117, "270");
    for barred in [low, prohibited, against] {
        let class = barred.class;
        let (places, length) = route(&by_day(), &with([barred]));
        assert!(length > 2100.0, "{class:?}: {places:?}");
    }
}

/// SPEC-0199, criterion 16: a cable with only a charted clearance bars the way unless the profile
/// opts in.
#[test]
fn a_cable_is_passed_under_on_its_charted_clearance_when_opted_in() {
    let cable = || {
        let across = Shape::Line(vec![m(1000.0, -25_000.0), m(1000.0, 25_000.0)]);
        thing("B", Class::OverheadCable, across)
            .values(|v| v.vertical_clearance = Value::Given(40.0))
    };
    assert!(matches!(
        none(&by_day(), &with([cable()])),
        NoRoute::NoWay(_)
    ));
    let mut opted = by_day();
    opted.day.cable_margin = Some(5.0);
    opted.night.cable_margin = Some(5.0);
    assert_eq!(route(&opted, &with([cable()])).0.len(), 2);
}

/// Criterion 9.
#[test]
fn a_passage_wider_than_the_index_takes_is_too_far() {
    let mut far = by_day();
    far.goal = Position::from_degrees(50.0, 15.0).unwrap();
    let mut wide = with([]);
    // Covered and deep at both ends.
    let there = Position::from_degrees(50.0, 15.0).unwrap();
    let plane = Plane::at(there);
    let around = Shape::Area(vec![vec![
        plane.point(Xy {
            x: -900.0,
            y: -900.0,
        }),
        plane.point(Xy {
            x: 900.0,
            y: -900.0,
        }),
        plane.point(Xy { x: 900.0, y: 900.0 }),
        plane.point(Xy {
            x: -900.0,
            y: 900.0,
        }),
    ]]);
    wide.0.push(
        thing("B", Class::Coverage, around.clone())
            .values(|v| v.coverage_category = Value::Given(1)),
    );
    wide.0
        .push(thing("B", Class::DepthArea, around.clone()).depth(20.0));
    wide.0.push(
        thing("B", Class::DataQuality, around).values(|v| v.zone_of_confidence = Value::Given(1)),
    );
    assert_eq!(none(&far, &wide), NoRoute::TooFar);
}

#[test]
fn a_speed_that_is_not_allowed_is_refused() {
    let timing = RouteTiming::Departing {
        at: NOON,
        speed: 0.0,
    };
    assert!(matches!(
        solve(&problem(timing), &with([]), &Kept::default(), &|| None),
        Err(ChartQueryError::BadRequest)
    ));
}

/// Criterion 13.
#[test]
fn a_bar_of_a_less_detailed_chart_is_left_to_the_finer_one() {
    let bridge = |cell| {
        thing(
            cell,
            Class::Bridge,
            square(900.0, -20_000.0, 1100.0, 20_000.0),
        )
        .values(|v| v.vertical_clearance = Value::Unknown)
    };
    // "A" is the less detailed cell, under the whole of the finer "B".
    let mut chart = with([bridge("A")]);
    chart.0.extend(sea("A", 20.0, 1));
    assert_eq!(route(&by_day(), &chart).0.len(), 2);
    // The same bridge where the finer chart has it is in the way.
    assert!(matches!(
        none(&by_day(), &with([bridge("B")])),
        NoRoute::NoWay(_)
    ));
}

/// Criteria 1 and 8: the course at an end is the route's to choose.
#[test]
fn an_end_in_a_traffic_lane_is_left_with_the_lane() {
    let lane = |degrees: &str| {
        thing(
            "B",
            Class::TrafficLane,
            square(-500.0, -500.0, 2500.0, 500.0),
        )
        .attribute(117, degrees)
    };
    assert_eq!(route(&by_day(), &with([lane("90")])).0.len(), 2);
    // Against it, the boat goes out of the lane, past the goal and comes back with it.
    let (places, length) = route(&by_day(), &with([lane("270")]));
    assert!(places.len() > 2 && length > 2_500.0, "{length}");
}

/// Criterion 15: no way is made against a lane, not even by zigzags just off the reverse of its
/// direction or across it.
#[test]
fn no_way_is_made_against_a_lane() {
    // A lane from shore to shore, so that the only way east is through it.
    let shores = |direction: &str| {
        let land = |south: f64, north: f64| {
            thing("B", Class::Land, square(-25_000.0, south, 27_000.0, north))
        };
        let lane = square(500.0, -600.0, 1500.0, 600.0);
        with([
            land(600.0, 25_000.0),
            land(-25_000.0, -600.0),
            thing("B", Class::TrafficLane, lane).attribute(117, direction),
        ])
    };
    assert_eq!(route(&by_day(), &shores("90")).0.len(), 2);
    assert!(matches!(none(&by_day(), &shores("270")), NoRoute::NoWay(_)));
}

/// Criterion 6: water that no chart covers is gone round.
#[test]
fn a_gap_in_the_charts_is_gone_round() {
    let ring = |west: f64, south: f64, east: f64, north: f64| {
        vec![
            m(west, south),
            m(east, south),
            m(east, north),
            m(west, north),
        ]
    };
    let all = || {
        Shape::Area(vec![
            ring(-25_000.0, -25_000.0, 27_000.0, 25_000.0),
            ring(900.0, -1_000.0, 1_100.0, 1_000.0),
        ])
    };
    let chart = Chart(vec![
        thing("B", Class::Coverage, all()).values(|v| v.coverage_category = Value::Given(1)),
        thing("B", Class::DepthArea, all()).depth(20.0),
        thing("B", Class::DataQuality, all()).values(|v| v.zone_of_confidence = Value::Given(1)),
    ]);
    let (places, length) = route(&by_day(), &chart);
    assert!(places.len() > 2 && length > 2_800.0, "{length}");
}

/// Criterion 9.
#[test]
fn ends_on_the_other_side_of_the_world_are_too_far() {
    let mut problem = by_day();
    problem.goal = Position::from_degrees(-40.0, 170.0).unwrap();
    assert_eq!(none(&problem, &with([])), NoRoute::TooFar);
}

/// An area as wide as may be is not refused over rounding.
#[test]
fn the_widest_area_is_one_the_index_takes() {
    let start = Position::from_degrees(48.273_140_514_755, -127.516_893_968_193_16).unwrap();
    let goal = Position::from_degrees(50.474_509_310_169_815, -125.722_423_424_301_67).unwrap();
    for times in [1.0, 2.0] {
        let area = area(start, goal, times).unwrap();
        assert!(area.north - area.south <= SPAN, "{area:?}");
        assert!(
            (area.east - area.west).rem_euclid(360.0) <= SPAN,
            "{area:?}"
        );
    }
}

/// Criterion 2: SPEC-0003 cases S2, a tiny islet on the direct line, and S4, an obstruction just
/// too shallow.
#[test]
fn a_thing_of_a_few_metres_on_the_line_is_not_stepped_over() {
    let islet = thing("B", Class::Land, square(999.0, -1.0, 1001.0, 1.0));
    let obstruction = thing("B", Class::Obstruction, point(1000.0, 0.0)).depth(2.4);
    for one in [islet, obstruction] {
        let (places, _) = route(&by_day(), &with([one]));
        assert!(passes(&places, 1000.0, 0.0) >= 40.0, "{places:?}");
    }
}

/// The first time after noon when the sun at the origin is below `degrees`.
fn sinks_below(degrees: f64) -> i64 {
    (0..24 * 60)
        .map(|minute| NOON + minute * 60_000)
        .find(|&time| sun::elevation(origin(), time).degrees() < degrees)
        .unwrap()
}

/// Criterion 5: the night margins are for when the sun is down.
#[test]
fn the_dark_starts_when_the_sun_is_down() {
    let departing = |at| problem(RouteTiming::Departing { at, speed: 2.0 });
    let unlit = |problem: Problem, sailed| problem.limits(origin(), sailed).unlit_marks;
    assert!((unlit(departing(sinks_below(0.5)), 0.0) - DAY.unlit_marks).abs() < 1e-9);
    assert!((unlit(departing(sinks_below(-1.2)), 0.0) - NIGHT.unlit_marks).abs() < 1e-9);
    // Ten minutes before dark, 2.4 km at 2 m/s is reached after it, and 1.2 km is not.
    let dusk = sinks_below(-0.833) - 600_000;
    assert!((unlit(departing(dusk), 600.0) - DAY.unlit_marks).abs() < 1e-9);
    assert!((unlit(departing(dusk), 2_400.0) - NIGHT.unlit_marks).abs() < 1e-9);
    // Counted back from an arrival, the same distance is that long before it.
    let arriving = problem(RouteTiming::Arriving {
        at: dusk + 1_200_000,
        speed: 2.0,
    });
    assert!((unlit(arriving, 600.0) - NIGHT.unlit_marks).abs() < 1e-9);
    assert!((unlit(arriving, 2_400.0) - DAY.unlit_marks).abs() < 1e-9);
}

/// Criterion 5: with an arrival, the start is as dark as when it is left.
#[test]
fn an_arrival_after_dark_leaves_the_start_by_day() {
    let chart = with([thing("B", Class::SpecialBuoy, point(0.0, 100.0))]);
    // 2 km at 0.6 m/s is 55 minutes.
    let late = problem(RouteTiming::Arriving {
        at: sinks_below(-0.833) + 1_800_000,
        speed: 0.6,
    });
    route(&late, &chart);
}

/// The route check's last word: what the search did not know is kept off in the next one.
#[test]
fn what_the_check_blocks_is_searched_round() {
    let rock = thing("B", Class::UnderwaterRock, point(1000.0, 0.0))
        .depth(1.0)
        .values(|v| v.position_accuracy = Value::Given(300.0));
    let before = super::search::BUILT.get();
    let worked_out = super::search::estimate::ESTIMATED.get();
    let (places, _) = route(&by_day(), &with([rock]));
    assert!(passes(&places, 1000.0, 0.0) >= 300.0, "{places:?}");
    // SPEC-0199, criterion 21: searched again, in the graph that was built for the first search.
    assert_eq!(super::search::BUILT.get() - before, 1);
    // Criterion 23: nor is the estimate over it worked out again.
    assert_eq!(super::search::estimate::ESTIMATED.get() - worked_out, 1);
}

#[test]
fn the_area_reaches_a_quarter_of_the_way_beyond_both_ends() {
    let place = |latitude, longitude| Position::from_degrees(latitude, longitude).unwrap();
    let close = |one: f64, other: f64| (one - other).abs() < 0.002;
    // 1° of latitude at 60° N is 111.4 km, a quarter of which is 0.2507° of latitude.
    let one = area(place(59.5, 10.0), place(60.5, 10.0), 1.0).unwrap();
    assert!(
        close(one.south, 59.249) && close(one.north, 60.751),
        "{one:?}"
    );
    assert!(close(one.west, 9.499) && close(one.east, 10.501), "{one:?}");
    // And to the west, across 180°.
    let across = area(place(0.0, -179.5), place(0.0, 179.5), 1.0).unwrap();
    assert!(
        close(across.west, 179.249) && close(across.east, -179.249),
        "{across:?}"
    );
    // Ends 3° apart fit, and none farther.
    assert!(area(place(0.0, 0.0), place(3.0, 0.0), 1.0).is_some());
    assert!(area(place(0.0, 0.0), place(0.0, 3.0), 1.0).is_some());
    assert!(area(place(0.0, 0.0), place(3.1, 0.0), 1.0).is_none());
    assert!(area(place(0.0, 0.0), place(0.0, 3.1), 1.0).is_none());
}

/// A chart that counts what it is asked for, and whose revision a test moves.
struct Counted {
    chart: Chart,
    reads: Cell<usize>,
    revision: Cell<i64>,
}

impl Source for Counted {
    fn revision(&self) -> Result<Revision, ChartQueryError> {
        Ok((self.revision.get(), 0))
    }

    fn near(
        &self,
        area: &Area,
        then: &mut dyn FnMut(&[Stored<'_>], &[Header]),
    ) -> Result<(), ChartQueryError> {
        self.reads.set(self.reads.get() + 1);
        self.chart.near(area, then)
    }
}

impl Counted {
    fn new(chart: Chart) -> Self {
        Self {
            chart,
            reads: Cell::new(0),
            revision: Cell::new(0),
        }
    }

    /// The answer, and how often the chart was read for it.
    fn solved(&self, problem: &Problem, kept: &Kept) -> (Solved, usize) {
        let before = self.reads.get();
        let solved = solve(problem, self, kept, &|| None).unwrap();
        (solved, self.reads.get() - before)
    }
}

/// Criterion 14.
#[test]
fn the_same_area_is_not_built_twice() {
    let chart = Counted::new(with([]));
    let kept = Kept::default();
    let (first, reads) = chart.solved(&by_day(), &kept);
    // One read less: the area is not read to build it again.
    assert_eq!(chart.solved(&by_day(), &kept), (first.clone(), reads - 1));
    // The area is that of the ends, so another boat takes the same.
    let mut deeper = by_day();
    deeper.day.draft += 1.0;
    assert_eq!(chart.solved(&deeper, &kept).1, reads - 1);
    let mut elsewhere = by_day();
    elsewhere.goal = at(2000.0, 500.0);
    assert_eq!(chart.solved(&elsewhere, &kept).1, reads);
    // The first is still kept beside it.
    assert_eq!(chart.solved(&by_day(), &kept), (first, reads - 1));
}

/// Criterion 14.
#[test]
fn a_changed_chart_is_built_again() {
    let mut chart = Counted::new(with([]));
    let kept = Kept::default();
    let (first, _) = chart.solved(&by_day(), &kept);
    let island = square(900.0, -300.0, 1100.0, 300.0);
    chart.chart.0.push(thing("B", Class::Land, island));
    chart.revision.set(1);
    let (second, again) = chart.solved(&by_day(), &kept);
    assert_ne!(first, second);
    assert_eq!(
        (second, again),
        Counted::new(chart.chart).solved(&by_day(), &Kept::default())
    );
}

/// Criterion 14.
#[test]
fn the_longest_unused_goes_first() {
    let chart = Counted::new(with([]));
    let to = |y: f64| {
        let mut problem = by_day();
        problem.goal = at(2000.0, y);
        problem
    };
    let [a, b, c] = [to(0.0), to(300.0), to(600.0)];
    let bytes = |problem: &Problem| {
        let kept = Kept::default();
        let reads = chart.solved(problem, &kept).1;
        (kept.bytes(), reads)
    };
    let ((first, reads), (second, _), (third, _)) = (bytes(&a), bytes(&b), bytes(&c));
    // Room for any two of them.
    let kept = Kept::holding(first + second + third - 1);
    chart.solved(&a, &kept);
    chart.solved(&b, &kept);
    chart.solved(&a, &kept);
    chart.solved(&c, &kept);
    assert_eq!(chart.solved(&a, &kept).1, reads - 1);
    assert_eq!(chart.solved(&b, &kept).1, reads);
}

/// Criterion 14.
#[test]
fn nothing_over_the_limit_is_kept() {
    let chart = Counted::new(with([]));
    let kept = Kept::holding(0);
    let (first, reads) = chart.solved(&by_day(), &kept);
    assert_eq!(chart.solved(&by_day(), &kept), (first, reads));
}

/// SPEC-0003, criterion 28: a long way with no route names what stands between, not what else
/// was in the way of a leg that was tried.
#[test]
fn a_way_that_is_closed_names_what_closes_it_only() {
    let land = |west: f64, south: f64, east: f64, north: f64| {
        thing("B", Class::Land, square(west, south, east, north))
    };
    // Two walls from shore to shore far along, and a pier that is only gone round.
    let chart = with([
        land(-25_000.0, 2_000.0, 27_000.0, 25_000.0),
        land(-25_000.0, -25_000.0, 27_000.0, -2_000.0),
        // A pier, so that it is told from the second wall.
        thing(
            "B",
            Class::ShorelineConstruction,
            square(1_000.0, -500.0, 1_200.0, 500.0),
        ),
        thing(
            "B",
            Class::ShorelineConstruction,
            square(12_000.0, -2_100.0, 12_100.0, 2_100.0),
        ),
        land(16_000.0, -2_100.0, 16_100.0, 2_100.0),
    ]);
    let arriving = problem(RouteTiming::Arriving {
        at: NOON,
        speed: 3.0,
    });
    // The search goes from the start, or back from an arrival: the wall that it comes to is
    // what is named.
    for (mut problem, wall) in [
        (by_day(), Class::ShorelineConstruction),
        (arriving, Class::Land),
    ] {
        problem.goal = at(20_000.0, 0.0);
        let why = none(&problem, &chart);
        let NoRoute::NoWay(closing) = &why else {
            panic!("{why:?}");
        };
        let classes: Vec<_> = closing.iter().map(|named| named.found.class).collect();
        assert_eq!(classes, [Some(wall)]);
    }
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

// SPEC-0197, criterion 9: the router takes the margins of the day until the profile's night.
#[test]
fn a_twilight_keeps_the_day_margins_for_longer() {
    let departing = problem(RouteTiming::Departing {
        at: sinks_below(-0.833) + 60_000,
        speed: 2.0,
    });
    let civil = Problem {
        night_begins: NightBegins::CivilTwilight,
        ..departing
    };
    assert!((departing.limits(origin(), 0.0).unlit_marks - NIGHT.unlit_marks).abs() < 1e-9);
    assert!((civil.limits(origin(), 0.0).unlit_marks - DAY.unlit_marks).abs() < 1e-9);
}
