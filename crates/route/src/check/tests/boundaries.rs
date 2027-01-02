//! SPEC-0193: the limits themselves, where a finding starts and stops.

use std::cell::RefCell;

use chart::model::Quality;
use chart::record::Record;

use super::*;

fn stored<'a>(thing: &'a Thing, pieces: &'a [Piece; 1]) -> Stored<'a> {
    Stored {
        cell: thing.cell,
        place: 0,
        class: thing.class,
        record: &thing.record,
        pieces,
    }
}

fn piece(thing: &Thing) -> [Piece; 1] {
    [Piece {
        shape: thing.shape.clone(),
        quality: Default::default(),
    }]
}

fn header(name: &str, usage: u8) -> Header {
    Header {
        name: name.to_owned(),
        agency: 1,
        edition: 1,
        update: 0,
        issued: (2026, 1, 1),
        behind: None,
        usage: Value::Given(usage),
        scale: Value::Given(20_000),
        vertical_datum: Value::Given(17),
        sounding_datum: Value::Given(12),
        signing: Default::default(),
    }
}

fn around_piece<'a, 'b>(
    cells: &'a [Header],
    quality: Vec<&'a Stored<'b>>,
    zone: u8,
) -> Around<'a, 'b> {
    Around {
        sounded_from_mean: Vec::new(),
        limits: &LIMITS,
        plane: Plane::at(origin()),
        a: Xy { x: 0.0, y: 0.0 },
        b: Xy { x: 2000.0, y: 0.0 },
        cells,
        quality,
        level: 5,
        water: None,
        sounded_otherwise: Vec::new(),
        measured_otherwise: Vec::new(),
        zones: HashMap::from([("B", zone)]),
    }
}

#[test]
fn each_zone_of_confidence_has_its_margins() {
    assert_eq!(margins(1), (5.0, 0.5, 0.01));
    assert_eq!(margins(2), (20.0, 1.0, 0.02));
    assert_eq!(margins(3), (50.0, 1.0, 0.02));
    for worst in [4, 5, 6] {
        assert_eq!(margins(worst), (500.0, 2.0, 0.05));
    }
}

#[test]
fn every_limit_has_its_own_range() {
    type Set = fn(&mut CheckLimits, f64);
    let ranges: [(Set, f64, f64); 10] = [
        (|l, v| l.draft = v, f64::MIN_POSITIVE, 30.0),
        (|l, v| l.air_draft = v, f64::MIN_POSITIVE, 100.0),
        (|l, v| l.beam = v, f64::MIN_POSITIVE, 40.0),
        (|l, v| l.under_keel = v, 0.1, 50.0),
        (|l, v| l.overhead = v, 0.1, 50.0),
        (|l, v| l.land = v, 1.0, 3704.0),
        (|l, v| l.dangers = v, 1.0, 3704.0),
        (|l, v| l.lit_marks = v, 1.0, 3704.0),
        (|l, v| l.unlit_marks = v, 1.0, 3704.0),
        (|l, v| l.structures = v, 1.0, 3704.0),
    ];
    for (set, least, most) in ranges {
        for (value, ok) in [
            (least, true),
            (most, true),
            (most + 0.01, false),
            (if least < 0.001 { 0.0 } else { least - 0.01 }, false),
        ] {
            let mut limits = LIMITS;
            set(&mut limits, value);
            assert_eq!(valid(&limits), ok, "{value} {limits:?}");
        }
    }
}

fn finding(distance: f64, along: f64, from_data_quality: bool, name: &str) -> Finding {
    Finding {
        leg: 0,
        kind: FindingKind::Land,
        position: origin(),
        along: Distance::from_metres(along),
        distance: Distance::from_metres(distance),
        cell: Some(name.to_owned()),
        place: Some(1),
        class: None,
        from_data_quality,
    }
}

#[test]
fn one_thing_keeps_its_nearest_finding_and_one_not_from_quality() {
    let mut found = Found::default();
    found.add(finding(10.0, 1.0, true, "B"));
    found.add(finding(20.0, 2.0, true, "B"));
    assert_eq!(found.findings, [finding(10.0, 1.0, true, "B")]);
    found.add(finding(5.0, 3.0, true, "B"));
    assert_eq!(found.findings, [finding(5.0, 3.0, true, "B")]);
    // As near: the first is kept.
    found.add(finding(5.0, 4.0, true, "B"));
    assert_eq!(found.findings, [finding(5.0, 3.0, true, "B")]);
    found.add(finding(50.0, 5.0, false, "B"));
    assert_eq!(found.findings, [finding(50.0, 5.0, false, "B")]);
    found.add(finding(1.0, 6.0, true, "B"));
    assert_eq!(found.findings, [finding(50.0, 5.0, false, "B")]);
    found.add(finding(1.0, 6.0, true, "C"));
    assert_eq!(found.findings.len(), 2);
}

#[test]
fn a_cell_is_told_once() {
    let cell = |name: &str| header(name, 5);
    let mut found = Found::default();
    for name in ["B", "B", "C", "B"] {
        found.cell(&cell(name));
    }
    let names: Vec<_> = found.cells.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["B", "C"]);
}

#[test]
fn only_coverage_of_category_one_is_coverage() {
    let area = || square(0.0, 0.0, 10.0, 10.0);
    for (class, category, is) in [
        (Class::Coverage, 1, true),
        (Class::Coverage, 2, false),
        (Class::DepthArea, 1, false),
    ] {
        let thing =
            thing("B", class, area()).values(|v| v.coverage_category = Value::Given(category));
        assert_eq!(
            is_coverage(&stored(&thing, &piece(&thing))),
            is,
            "{class:?} {category}"
        );
    }
}

#[test]
fn a_line_of_one_point_is_that_point() {
    let plane = Plane::at(origin());
    let (a, b) = (Xy { x: 0.0, y: 0.0 }, Xy { x: 100.0, y: 0.0 });
    let (distance, at) = nearest(&plane, &Shape::Line(vec![m(25.0, 30.0)]), a, b);
    assert!((distance - 30.0).abs() < 0.01 && (at - 0.25).abs() < 0.001);
}

#[test]
fn a_thing_is_as_near_as_its_nearest_piece() {
    let lone = thing("B", Class::Land, point(500.0, 40.0));
    let lone_pieces = piece(&lone);
    let pieces = [
        Piece {
            shape: point(1500.0, 70.0),
            quality: Default::default(),
        },
        Piece {
            shape: point(500.0, 40.0),
            quality: Default::default(),
        },
    ];
    let both = Stored {
        pieces: &pieces,
        ..stored(&lone, &lone_pieces)
    };
    let cells = [header("B", 5)];
    let (distance, at) = around_piece(&cells, Vec::new(), 1).distance(&both);
    assert!((distance - 40.0).abs() < 0.01 && (at - 0.25).abs() < 0.001);
}

#[test]
fn a_position_takes_what_it_states_else_the_worst_zone_that_near() {
    let cells = [header("B", 5)];
    let bare = thing("B", Class::Land, point(1000.0, 100.0));
    let pieces = piece(&bare);
    let margin = |stored: &Stored<'_>, quality: Vec<&Stored<'_>>, at: f64, distance: f64| {
        around_piece(&cells, quality, 1).position_margin(stored, at, distance)
    };
    assert_eq!(margin(&stored(&bare, &pieces), Vec::new(), 0.5, 100.0), 5.0);
    // The largest that is stated, of the qualities and of the feature itself.
    let mut stated = thing("B", Class::Land, point(1000.0, 100.0))
        .values(|v| v.position_accuracy = Value::Given(30.0));
    stated.record.qualities = vec![Quality {
        accuracy: Value::Given(40.0),
        ..quality_of(&stated.record)
    }];
    let pieces_of = piece(&stated);
    assert_eq!(
        margin(&stored(&stated, &pieces_of), Vec::new(), 0.5, 100.0),
        40.0
    );
    // A zone that starts just beyond the distance counts, one farther does not.
    for (from, expected) in [(100.5, 50.0), (101.5, 5.0)] {
        let zone = thing("B", Class::DataQuality, square(900.0, from, 1100.0, 3000.0))
            .values(|v| v.zone_of_confidence = Value::Given(3));
        let pieces_of = piece(&zone);
        let zone = stored(&zone, &pieces_of);
        assert_eq!(
            margin(&stored(&bare, &pieces), vec![&zone], 0.5, 100.0),
            expected,
            "{from}"
        );
        // Of another cell it says nothing.
        let other = Stored { cell: "C", ..zone };
        assert_eq!(
            margin(&stored(&bare, &pieces), vec![&other], 0.5, 100.0),
            5.0
        );
    }
    // Beyond the widest margin, half the beam and the widest clearance, nothing can matter.
    let zone = thing(
        "B",
        Class::DataQuality,
        square(0.0, -3000.0, 2000.0, 3000.0),
    )
    .values(|v| v.zone_of_confidence = Value::Given(3));
    let pieces_of = piece(&zone);
    let zone = stored(&zone, &pieces_of);
    let far = |distance| margin(&stored(&bare, &pieces), vec![&zone], 0.5, distance);
    assert_eq!(far(4206.0), 50.0);
    assert_eq!(far(4206.5), 5.0);
}

fn quality_of(_: &Record) -> Quality {
    Quality::default()
}

#[test]
fn a_depth_is_too_little_below_what_the_boat_and_the_zone_need() {
    let cells = [header("B", 5)];
    let around = around_piece(&cells, Vec::new(), 1);
    let needed = 2.5;
    let with_margin = needed + 0.5 + 0.01 * needed;
    let area = thing("B", Class::DepthArea, square(0.0, -10.0, 10.0, 10.0));
    let pieces = piece(&area);
    let area = stored(&area, &pieces);
    let too_shallow = |depth| around.too_shallow(&area, depth, (0.0, 0.0));
    assert_eq!(too_shallow(with_margin), None);
    assert_eq!(too_shallow(with_margin - 0.001), Some(true));
    assert_eq!(too_shallow(needed), Some(true));
    assert_eq!(too_shallow(needed - 0.001), Some(false));
}

fn sounded(things: &[(f64, f64, f64)]) -> Option<(FindingKind, bool, f64)> {
    let soundings = thing(
        "B",
        Class::Soundings,
        Shape::Soundings(things.iter().map(|&(x, y, d)| (m(x, y), d)).collect()),
    );
    let pieces = piece(&soundings);
    let cells = [header("B", 5)];
    let around = around_piece(&cells, Vec::new(), 1);
    hazard(&around, &stored(&soundings, &pieces), &[]).map(|h| (h.kind, h.by_depth, h.distance))
}

#[test]
fn the_shallowest_sounding_within_reach_is_told() {
    let depth = |found: Option<(FindingKind, bool, f64)>| match found {
        Some((FindingKind::Shallow { depth }, _, _)) => depth,
        other => panic!("{other:?}"),
    };
    // Half the beam, 40 m and 5 m of the zone: 47 m.
    assert_eq!(
        depth(sounded(&[(500.0, 20.0, 2.0), (900.0, 40.0, 1.0)])),
        1.0
    );
    let (_, by_depth, distance) = sounded(&[(500.0, 40.0, 1.0), (900.0, 20.0, 1.0)]).unwrap();
    assert!((distance - 20.0).abs() < 0.01 && !by_depth);
    // One within reach comes before a shallower one beyond it.
    assert_eq!(
        depth(sounded(&[(500.0, 46.9, 2.0), (900.0, 300.0, 0.5)])),
        2.0
    );
    // Beyond reach it is kept to 500 m, for a chart that is too coarse.
    assert_eq!(depth(sounded(&[(500.0, 47.5, 0.5)])), 0.5);
    assert_eq!(depth(sounded(&[(500.0, 499.9, 0.5)])), 0.5);
    assert_eq!(sounded(&[(500.0, 500.5, 0.5)]), None);
    assert_eq!(sounded(&[(500.0, 10.0, 9.0)]), None);
}

#[test]
fn a_mark_is_lit_by_a_light_at_its_place() {
    let buoy = thing("B", Class::LateralBuoy, point(1000.0, 30.0));
    let pieces = piece(&buoy);
    let cells = [header("B", 5)];
    let around = around_piece(&cells, Vec::new(), 1);
    for (off, clearance) in [(0.0, 30.0), (0.9, 30.0), (1.2, 60.0)] {
        let (longitude, latitude) = m(1000.0 + off, 30.0).degrees();
        let lit = [Position::from_degrees(latitude, longitude).unwrap()];
        let found = hazard(&around, &stored(&buoy, &pieces), &lit).unwrap();
        assert_eq!(found.clearance, clearance, "{off}");
    }
}

#[test]
fn what_is_passed_under_and_what_a_note_does_not_hide() {
    let cells = [header("B", 5)];
    let around = around_piece(&cells, Vec::new(), 1);
    let of = |thing: Thing| {
        let pieces = piece(&thing);
        under(&around, &stored(&thing, &pieces), 90.0)
    };
    let area = |class| thing("B", class, square(0.0, -10.0, 100.0, 10.0));
    let conveyor = area(Class::Conveyor).values(|v| v.vertical_clearance = Value::Given(5.0));
    assert_eq!(
        of(conveyor),
        Some(FindingKind::OverheadTooLow {
            clearance: Some(5.0)
        })
    );
    // Its own vertical datum before the cell's.
    let own = area(Class::Bridge).values(|v| {
        v.vertical_clearance = Value::Given(20.0);
        v.vertical_datum = Value::Given(3);
    });
    assert_eq!(
        of(own),
        Some(FindingKind::PassUnder {
            clearance: 20.0,
            datum: ChartValue::Given(3)
        })
    );
    for class in [Class::CautionArea, Class::TrafficSeparationZone] {
        assert_eq!(
            of(area(class).attribute(131, "14")),
            Some(FindingKind::Restricted),
            "{class:?}"
        );
    }
    assert_eq!(
        of(area(Class::TrafficSeparationZone)),
        Some(FindingKind::TrafficZone)
    );
}

/// What a source was asked for, around a chart.
struct Asked(Chart, RefCell<Vec<Area>>);

impl Source for Asked {
    fn revision(&self) -> Result<Revision, ChartQueryError> {
        Ok((0, 0))
    }

    fn near(
        &self,
        area: &Area,
        then: &mut dyn FnMut(&[Stored<'_>], &[Header]),
    ) -> Result<(), ChartQueryError> {
        self.1.borrow_mut().push(*area);
        self.0.near(area, then)
    }
}

fn asked(things: Vec<Thing>, to: Position) -> (RouteCheck, Vec<Area>) {
    let source = Asked(Chart(things), RefCell::default());
    let answer = check(&line(&[origin(), to]), &LIMITS, &source).unwrap();
    (answer, source.1.into_inner())
}

#[test]
fn a_leg_is_looked_at_in_pieces_with_a_kilometre_around_them() {
    let (_, areas) = asked(with([]), at(2000.0, 0.0));
    // Half the beam, the 500 m of near hazards and the widest margin.
    assert_eq!(areas, [around(origin(), at(2000.0, 0.0), 1002.0)]);
    let (_, areas) = asked(with([]), at(5000.0, 0.0));
    assert_eq!(areas.len(), 2);
}

#[test]
fn a_box_around_a_piece_goes_the_shorter_way_round() {
    let at = |longitude| Position::from_degrees(10.0, longitude).unwrap();
    for (from, to) in [
        (10.0, 10.1),
        (10.1, 10.0),
        (179.95, -179.95),
        (-179.95, 179.95),
    ] {
        let area = around(at(from), at(to), 100.0);
        let wide = (area.east - area.west).rem_euclid(360.0);
        assert!(wide < 0.2 && wide > 0.1, "{from} {to} {area:?}");
        assert!(area.south < 10.0 && area.north > 10.0);
    }
}

#[test]
fn a_piece_is_halved_where_finer_coverage_ends() {
    // The harbour chart covers only the first half of the leg, and the coarse one has a rock and
    // land near the second half.
    let mut things = sea("A", 20.0, 1);
    let half = || square(-3000.0, -3000.0, 1000.0, 3000.0);
    things.extend([
        thing("B", Class::Coverage, half()).values(|v| v.coverage_category = Value::Given(1)),
        thing("B", Class::DepthArea, half()).depth(20.0),
    ]);
    things.push(thing("A", Class::Land, square(1800.0, -10.0, 1900.0, 10.0)));
    let (answer, areas) = asked(things, at(2000.0, 0.0));
    assert!(areas.len() > 1, "{areas:?}");
    let land: Vec<_> = answer
        .findings
        .iter()
        .filter(|f| f.kind == FindingKind::Land)
        .collect();
    assert_eq!(land.len(), 1, "{:?}", answer.findings);
    assert!(
        (land[0].along.metres() - 1800.0).abs() < 1.0,
        "{:?}",
        land[0]
    );
}

#[test]
fn what_blocks_comes_first_then_along_the_line_and_the_limit_is_not_truncation() {
    let answer = run(with([
        thing("B", Class::CautionArea, square(100.0, -10.0, 200.0, 10.0)),
        thing("B", Class::Land, square(1500.0, -10.0, 1600.0, 10.0)),
        thing("B", Class::Land, square(500.0, -10.0, 600.0, 10.0)),
    ]));
    let order: Vec<_> = answer
        .findings
        .iter()
        .map(|f| f.along.metres().round())
        .collect();
    assert_eq!(order, [500.0, 1500.0, 100.0]);
    let rocks = (0..MAX_FINDINGS)
        .map(|i| thing("B", Class::UnderwaterRock, point(i as f64, 10.0)).depth(1.0));
    let answer = run(with(rocks));
    assert_eq!(answer.findings.len(), MAX_FINDINGS);
    assert!(!answer.truncated);
}
