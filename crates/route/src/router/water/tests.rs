//! The boxes that spare looking at charted things far from a leg.

use super::super::walls::Walls;
use chart::model::Attribute;
use chart::model::Header;
use chart::model::{Code, FeatureId, Values};
use chart::pieces::Piece;
use chart::record::Record;

use super::*;

/// A box from 10° to 10.02° east and 50° to 50.01° north, and the plane at its south-west corner.
fn boxed() -> (Bounds, Plane) {
    let corner = |longitude: f64, latitude: f64| Point {
        longitude: (longitude * 1e7).round() as i32,
        latitude: (latitude * 1e7).round() as i32,
    };
    let ring = vec![
        corner(10.0, 50.0),
        corner(10.02, 50.01),
        corner(10.01, 50.005),
    ];
    let origin = Position::from_degrees(50.0, 10.0).unwrap();
    (Bounds::of(&Shape::Area(vec![ring])), Plane::at(origin))
}

/// The width and height of that box in metres.
fn size(plane: &Plane) -> (f64, f64) {
    let far = plane.xy(Point {
        longitude: 100_200_000,
        latitude: 500_100_000,
    });
    (far.x, far.y)
}

fn span(west: f64, south: f64, east: f64, north: f64) -> Span {
    Span(Xy { x: west, y: south }, Xy { x: east, y: north })
}

/// SPEC-0199, criteria 2 and 10: a leg is inside a box only with the spare on all four sides.
#[test]
fn a_box_holds_a_leg_with_room_on_every_side() {
    let (bounds, plane) = boxed();
    let (w, h) = size(&plane);
    let spare = 100.0;
    let holds = |leg| bounds.holds(&plane, leg, spare);
    assert!(holds(span(101.0, 101.0, w - 101.0, h - 101.0)));
    assert!(!holds(span(99.0, 101.0, w - 101.0, h - 101.0)));
    assert!(!holds(span(101.0, 99.0, w - 101.0, h - 101.0)));
    assert!(!holds(span(101.0, 101.0, w - 99.0, h - 101.0)));
    assert!(!holds(span(101.0, 101.0, w - 101.0, h - 99.0)));
}

/// SPEC-0199, criteria 8 and 10: a box is near a leg within the distance on any side of it.
#[test]
fn a_box_is_near_a_leg_within_the_distance_on_every_side() {
    let (bounds, plane) = boxed();
    let (w, h) = size(&plane);
    let near = |leg| bounds.near(&plane, leg, 100.0);
    let inside = (10.0, 20.0);
    assert!(near(span(inside.0, inside.0, inside.1, inside.1)));
    for (by, expected) in [(99.0, true), (101.0, false)] {
        assert_eq!(near(span(-by - 10.0, 10.0, -by, 20.0)), expected, "west");
        assert_eq!(
            near(span(w + by, 10.0, w + by + 10.0, 20.0)),
            expected,
            "east"
        );
        assert_eq!(near(span(10.0, -by - 10.0, 20.0, -by)), expected, "south");
        assert_eq!(
            near(span(10.0, h + by, 20.0, h + by + 10.0)),
            expected,
            "north"
        );
    }
}

/// Deep water with a lane for westbound traffic 1 km wide, its west side 500 m east of the origin.
fn westbound_lane() -> Water {
    let origin = Position::from_degrees(50.0, 10.0).unwrap();
    let lane = Barrier {
        cell: "A".to_owned(),
        bar: Bar::Lane(Box::new(record("270"))),
        shape: lane_area(origin),
        bounds: Bounds::of(&lane_area(origin)),
    };
    let area = Area {
        south: 49.95,
        west: 9.95,
        north: 50.05,
        east: 10.05,
    };
    Water {
        stopped: std::cell::Cell::default(),
        answers: RefCell::default(),
        tested: std::cell::Cell::default(),
        built: Arc::new(Built {
            index: Index::build(&area, &[], &[]).unwrap(),
            bars: Bars::new(vec![lane]),
            coverage: Vec::new(),
            sides: Sides::new(Vec::new()),
            fairways: Vec::new(),
            avoided: Vec::new(),
            rough: Vec::new(),
            bytes: 0,
        }),
        zones: RefCell::default(),
        ruled: Vec::new(),
        level: 0,
        ends: Vec::new(),
        walls: Walls::default(),
    }
}

fn lane_area(origin: Position) -> Shape {
    let plane = Plane::at(origin);
    let at = |x, y| plane.point(Xy { x, y });
    Shape::Area(vec![vec![
        at(500.0, -500.0),
        at(1500.0, -500.0),
        at(1500.0, 500.0),
        at(500.0, 500.0),
    ]])
}

fn record(direction: &str) -> Record {
    Record {
        id: FeatureId {
            agency: 1,
            number: 1,
            subdivision: 0,
        },
        source: Code::Number(1),
        name: "".into(),
        values: Values::default(),
        attributes: vec![Attribute {
            code: Code::Name("orientationValue".into()),
            text: direction.to_owned(),
            national: false,
        }],
        written: Vec::new(),
        links: Vec::new(),
        qualities: Vec::new(),
    }
}

/// SPEC-0199, criteria 8 and 15: a course that only the check would let pass against a lane is
/// barred, except on a leg from an end that is in the lane.
#[test]
fn a_lane_is_kept_strictly_except_from_an_end_in_it() {
    let mut water = westbound_lane();
    let origin = Position::from_degrees(50.0, 10.0).unwrap();
    let plane = Plane::at(origin);
    let limits = CheckLimits {
        draft: 2.0,
        under_keel: 0.5,
        air_draft: 18.0,
        overhead: 1.0,
        beam: 4.0,
        land: 50.0,
        dangers: 50.0,
        lit_marks: 20.0,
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
    let at = |x, y| Xy { x, y };
    // Course 045, which is 135° from the lane's direction.
    let (from, to) = (at(900.0, 0.0), at(1000.0, 100.0));
    let end = |p: Xy| plane.point(p);
    let barred = |water: &Water, a, b| water.barred(&plane, a, b, 45.0, 5.0, &limits);
    assert!(barred(&water, from, to));
    // An end in the lane, at either end of the leg.
    for here in [from, to] {
        water.ends = vec![end(here), end(at(3000.0, 0.0))];
        assert!(!barred(&water, from, to), "{here:?}");
    }
    // An end in the lane that the leg does not touch: beside it on each side.
    for off in [at(5.0, 0.0), at(-5.0, 0.0), at(0.0, 5.0), at(0.0, -5.0)] {
        water.ends = vec![end(at(from.x + off.x, from.y + off.y))];
        assert!(barred(&water, from, to), "{off:?}");
    }
    // An end of the leg that is not in the lane.
    let (from, to) = (at(100.0, -600.0), at(900.0, 200.0));
    water.ends = vec![end(from)];
    assert!(barred(&water, from, to));
}

/// SPEC-0199, criterion 15: exactly square across a lane makes no way against it.
#[test]
fn more_than_square_to_a_lane_is_against_it() {
    let record = record("270");
    let feature = Stored {
        cell: "",
        place: 0,
        class: Class::TrafficLane,
        record: &record,
        pieces: &[],
    };
    for (course, expected) in [
        (270.0, false),
        (0.0, false),
        (180.0, false),
        (0.5, true),
        (179.5, true),
        (90.0, true),
    ] {
        assert_eq!(against(&feature, course), expected, "{course}");
    }
}

/// SPEC-0199, criteria 8 and 16: what is overhead bars the way by its safe clearance, or for a
/// cable without one by its charted clearance when the profile opts in.
#[test]
fn a_cable_bars_the_way_by_the_clearance_that_counts() {
    let origin = Position::from_degrees(50.0, 10.0).unwrap();
    let plane = Plane::at(origin);
    let mut water = westbound_lane();
    // 18 m of air draft and 1 m above: 19 m are needed.
    let limits = |cable_margin| CheckLimits {
        draft: 2.0,
        under_keel: 0.5,
        air_draft: 18.0,
        overhead: 1.0,
        beam: 4.0,
        land: 50.0,
        dangers: 50.0,
        lit_marks: 20.0,
        unlit_marks: 30.0,
        structures: 20.0,
        zone_margin: 500.0,
        lane_angle: std::f64::consts::FRAC_PI_6,
        cable_margin,
        traffic_rules: true,
        avoid_ship_channels: false,
        scheme_distance: None,
        turbulence_detour: 0.0,
    };
    let (a, b) = (Xy { x: 900.0, y: 0.0 }, Xy { x: 1100.0, y: 0.0 });
    for (safe, charted, margin, expected) in [
        (Some(19.0), None, None, false),
        (Some(18.9), None, None, true),
        (Some(18.9), Some(40.0), Some(1.0), true),
        (None, Some(24.0), Some(5.0), false),
        (None, Some(23.9), Some(5.0), true),
        (None, Some(40.0), None, true),
        (None, None, Some(5.0), true),
    ] {
        let value = |given: Option<f64>| given.map_or(Value::Absent, Value::Given);
        let mut cable = record("0");
        cable.values.safe_clearance = value(safe);
        cable.values.vertical_clearance = value(charted);
        let pieces = [Piece {
            shape: lane_area(origin),
            quality: Default::default(),
        }];
        let feature = Stored {
            cell: "A",
            place: 0,
            class: Class::OverheadCable,
            record: &cable,
            pieces: &pieces,
        };
        let built = Arc::get_mut(&mut water.built).unwrap();
        built.bars = Bars::new(barriers(&feature, &[]));
        assert_eq!(
            water.barred(&plane, a, b, 90.0, 5.0, &limits(margin)),
            expected,
            "{safe:?} {charted:?} {margin:?}"
        );
    }
}

/// SPEC-0203, criteria 3 and 4: what was blocked under other margins is forgotten.
#[test]
fn what_is_ruled_out_holds_for_its_level_of_margins_only() {
    let mut water = westbound_lane();
    let at = Point::new(Position::from_degrees(50.0, 10.0).unwrap());
    water.ruled.push(Ruled { at, radius: 1.0 });
    water.ruled_at(0);
    assert_eq!(water.ruled.len(), 1);
    water.ruled_at(3);
    assert!(water.ruled.is_empty());
}

/// SPEC-0199, criterion 17: the answer for a leg is kept for the next search, but what is ruled
/// out since is kept off all the same.
#[test]
fn a_leg_is_tested_once_for_the_same_margins() {
    let water = westbound_lane();
    let at = |x, y| {
        let origin = Position::from_degrees(50.0, 10.0).unwrap();
        let (longitude, latitude) = Plane::at(origin).point(Xy { x, y }).degrees();
        Position::from_degrees(latitude, longitude).unwrap()
    };
    // Water that no chart covers bars every leg, so the answer is no.
    let (from, to) = (at(0.0, 0.0), at(0.0, 100.0));
    let limits = CheckLimits {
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
        lane_angle: 0.5,
        cable_margin: None,
        traffic_rules: true,
        avoid_ship_channels: false,
        scheme_distance: None,
        turbulence_detour: 0.0,
    };
    let first = water.clear(from, to, &limits, None);
    assert_eq!(water.clear(from, to, &limits, None), first);
    assert_eq!(water.tested.get(), 1);
    // Other margins, another floor and the other way are other questions.
    let wider = CheckLimits {
        land: 60.0,
        ..limits
    };
    water.clear(from, to, &wider, None);
    water.clear(from, to, &limits, Some(1.0));
    water.clear(to, from, &limits, None);
    assert_eq!(water.tested.get(), 4);
}

/// SPEC-0199, criterion 17.
#[test]
fn what_is_ruled_out_after_a_leg_was_tested_still_bars_it() {
    let origin = Position::from_degrees(50.0, 10.0).unwrap();
    let mut water = westbound_lane();
    water.built = covered();
    let (from, to) = (origin, Position::from_degrees(50.001, 10.0).unwrap());
    let limits = CheckLimits {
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
        lane_angle: 0.5,
        cable_margin: None,
        traffic_rules: true,
        avoid_ship_channels: false,
        scheme_distance: None,
        turbulence_detour: 0.0,
    };
    assert!(water.clear(from, to, &limits, None));
    water.ruled.push(Ruled {
        at: Point::new(from),
        radius: 10.0,
    });
    assert!(!water.clear(from, to, &limits, None));
}

/// Charts that cover 50 km around 50° N 10° E with nothing in them.
fn covered() -> Arc<Built> {
    let area = Area {
        south: 49.95,
        west: 9.95,
        north: 50.05,
        east: 10.05,
    };
    let plane = Plane::at(Position::from_degrees(50.0, 10.0).unwrap());
    let at = |x, y| plane.point(Xy { x, y });
    let rings = vec![vec![
        at(-25_000.0, -25_000.0),
        at(25_000.0, -25_000.0),
        at(25_000.0, 25_000.0),
        at(-25_000.0, 25_000.0),
    ]];
    Arc::new(Built {
        index: Index::build(&area, &[], &[]).unwrap(),
        bars: Bars::new(Vec::new()),
        coverage: vec![Covered::new(rings)],
        sides: Sides::new(Vec::new()),
        fairways: Vec::new(),
        avoided: Vec::new(),
        rough: Vec::new(),
        bytes: 0,
    })
}

/// SPEC-0205, criteria 1 and 2: a zone is entered within the angle of square to the traffic
/// beside it, or from an end in it and only beside that end.
#[test]
fn a_zone_is_crossed_square_to_its_traffic_or_left_from_an_end_in_it() {
    let origin = Position::from_degrees(50.0, 10.0).unwrap();
    let plane = Plane::at(origin);
    let mut water = westbound_lane();
    let zone = Barrier {
        cell: "A".to_owned(),
        bar: Bar::Separation(40.0),
        shape: lane_area(origin),
        bounds: Bounds::of(&lane_area(origin)),
    };
    Arc::get_mut(&mut water.built).unwrap().bars = Bars::new(vec![zone]);
    // Within 30° of a right angle, with a boat 4 m wide.
    let limits = CheckLimits {
        draft: 2.0,
        under_keel: 0.5,
        air_draft: 18.0,
        overhead: 1.0,
        beam: 4.0,
        land: 50.0,
        dangers: 50.0,
        lit_marks: 20.0,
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
    let at = |x, y| Xy { x, y };
    let (west, east) = (at(0.0, 0.0), at(2_000.0, 0.0));
    let barred = |water: &Water, a, b, course| water.barred(&plane, a, b, course, 0.0, &limits);
    for (course, expected) in [
        (130.0, false),
        (310.0, false),
        (101.0, false),
        (159.0, false),
        (99.0, true),
        (161.0, true),
        // Exactly the angle from square is still square.
        (100.0, false),
        (160.0, false),
        (40.0, true),
        (90.0, true),
    ] {
        assert_eq!(barred(&water, west, east, course), expected, "{course}");
    }
    // An end in the zone, which is from 500 m to 1500 m east of the origin.
    water.ends = vec![plane.point(at(1_000.0, 100.0))];
    let end = at(1_000.0, 100.0);
    assert!(!barred(&water, end, at(1_400.0, 100.0), 90.0));
    assert!(!barred(&water, at(600.0, 100.0), at(1_300.0, 100.0), 90.0));
    assert!(barred(&water, end, at(1_501.0, 100.0), 90.0));
    assert!(barred(&water, at(499.0, 100.0), end, 90.0));
    assert!(barred(&water, end, at(1_300.0, -320.0), 90.0));
    // An end outside the zone exempts nothing.
    water.ends = vec![plane.point(at(400.0, 100.0))];
    assert!(barred(&water, at(400.0, 100.0), at(700.0, 100.0), 90.0));
}

#[test]
fn a_covered_bridge_bars_no_way() {
    // SPEC-0209, criterion 7.
    let origin = Position::from_degrees(50.0, 10.0).unwrap();
    let plane = Plane::at(origin);
    let mut water = westbound_lane();
    let limits = CheckLimits {
        traffic_rules: true,
        draft: 2.0,
        under_keel: 0.5,
        air_draft: 18.0,
        overhead: 1.0,
        beam: 4.0,
        land: 50.0,
        dangers: 50.0,
        lit_marks: 20.0,
        unlit_marks: 30.0,
        structures: 20.0,
        zone_margin: 0.0,
        lane_angle: std::f64::consts::FRAC_PI_6,
        cable_margin: None,
        avoid_ship_channels: false,
        scheme_distance: None,
        turbulence_detour: 0.0,
    };
    let (a, b) = (Xy { x: 900.0, y: 0.0 }, Xy { x: 1100.0, y: 0.0 });
    let span = chart::model::FeatureId {
        agency: 1,
        number: 2,
        subdivision: 0,
    };
    for (linked, part, barred) in [(true, 1.0, false), (false, 1.0, true), (true, 0.5, true)] {
        let mut bridge = record("0");
        bridge.name = "Bridge".into();
        if linked {
            bridge.links.push(chart::model::Link {
                target: span,
                association: None,
                role: None,
            });
        }
        let mut under = record("0");
        under.id = span;
        under.name = "SpanFixed".into();
        under.values.vertical_clearance = Value::Given(30.0);
        let pieces = [Piece {
            shape: lane_area(origin),
            quality: Default::default(),
        }];
        // The span over all of the bridge, or over its southern half.
        let Shape::Area(rings) = lane_area(origin) else {
            unreachable!();
        };
        let south = rings[0].iter().map(|at| at.latitude).min().unwrap();
        let rings = rings
            .iter()
            .map(|ring| {
                ring.iter()
                    .map(|at| Point {
                        longitude: at.longitude,
                        latitude: south + (f64::from(at.latitude - south) * part).round() as i32,
                    })
                    .collect()
            })
            .collect();
        let half = [Piece {
            shape: Shape::Area(rings),
            quality: Default::default(),
        }];
        let features = [(&bridge, &pieces), (&under, &half)].map(|(record, pieces)| Stored {
            cell: "A",
            place: 0,
            class: Class::Bridge,
            record,
            pieces,
        });
        let built = Arc::get_mut(&mut water.built).unwrap();
        built.bars = Bars::new(
            features
                .iter()
                .flat_map(|f| barriers(f, &features))
                .collect(),
        );
        assert_eq!(
            water.barred(&plane, a, b, 90.0, 0.0, &limits),
            barred,
            "{linked} {part}"
        );
    }
}

/// Charts given as they are.
struct Charted(Vec<(&'static str, Class, Record, Vec<Piece>)>);

impl Source for Charted {
    fn revision(&self) -> Result<(i64, i64), ChartQueryError> {
        Ok((0, 0))
    }

    fn near(
        &self,
        _: &Area,
        then: &mut dyn FnMut(&[Stored<'_>], &[Header]),
    ) -> Result<(), ChartQueryError> {
        let stored: Vec<Stored<'_>> = (0..)
            .zip(&self.0)
            .map(|(place, (cell, class, record, pieces))| Stored {
                cell,
                place,
                class: *class,
                record,
                pieces,
            })
            .collect();
        then(&stored, &[]);
        Ok(())
    }
}

/// SPEC-0199, criterion 2: a rock keeps the margin of position of its own chart, also where
/// another chart surveys the water of the leg better.
#[test]
fn a_leg_keeps_off_a_rock_by_the_zone_of_the_rocks_chart() {
    let origin = Position::from_degrees(50.0, 10.0).unwrap();
    let plane = Plane::at(origin);
    let at = |x, y| plane.point(Xy { x, y });
    let all = vec![
        at(-3000.0, -3000.0),
        at(3000.0, -3000.0),
        at(3000.0, 3000.0),
        at(-3000.0, 3000.0),
    ];
    let piece = |shape| {
        vec![Piece {
            shape,
            quality: Default::default(),
        }]
    };
    let chart = |rock_zone: Option<u8>| {
        let area = || piece(Shape::Area(vec![all.clone()]));
        let mut coverage = record("0");
        coverage.values.coverage_category = Value::Given(1);
        let mut deep = record("0");
        deep.values.depth_from = Value::Given(20.0);
        let zone = |zone| {
            let mut one = record("0");
            one.values.zone_of_confidence = Value::Given(zone);
            one
        };
        let mut rock = record("0");
        rock.values.sounding_depth = Value::Given(0.5);
        let mut things = vec![
            ("B", Class::Coverage, coverage, area()),
            ("B", Class::DepthArea, deep, area()),
            ("B", Class::DataQuality, zone(1), area()),
            (
                "A",
                Class::UnderwaterRock,
                rock,
                piece(Shape::Point(at(500.0, 300.0))),
            ),
        ];
        if let Some(of) = rock_zone {
            things.push(("A", Class::DataQuality, zone(of), area()));
        }
        Charted(things)
    };
    let area = Area {
        south: 49.98,
        west: 9.97,
        north: 50.02,
        east: 10.04,
    };
    let limits = CheckLimits {
        draft: 2.0,
        under_keel: 0.5,
        air_draft: 18.0,
        overhead: 1.0,
        beam: 4.0,
        land: 50.0,
        dangers: 50.0,
        lit_marks: 20.0,
        unlit_marks: 30.0,
        structures: 20.0,
        zone_margin: 500.0,
        lane_angle: 0.5,
        cable_margin: None,
        traffic_rules: true,
        avoid_ship_channels: false,
        scheme_distance: None,
        turbulence_detour: 0.0,
    };
    let [from, to] = [0.0, 1000.0].map(|x| {
        let (longitude, latitude) = at(x, 0.0).degrees();
        Position::from_degrees(latitude, longitude).unwrap()
    });
    // Unassessed, zone C and zone B: 500 m of margin, 500 m, and 50 m.
    for (rock_zone, kept) in [(None, false), (Some(4), false), (Some(3), true)] {
        let heeded = Heeded {
            traffic: true,
            avoid_channels: false,
            scheme_distance: None,
            turbulence: false,
        };
        let water = Water::read(&area, &chart(rock_zone), &Kept::default(), heeded, &|| None)
            .unwrap()
            .unwrap();
        assert_eq!(water.keeps(from, to, &limits, None), kept, "{rock_zone:?}");
    }
}
