//! SPEC-0187, criteria 2, 3 and 8.

use proptest::prelude::*;

use super::*;
use crate::model::{Class, Code, Edge, EdgeUse, FeatureId, Geometry, Header, Node, Sounding};
use crate::model::{SoundingGroup, Value, Values};

const DEGREE: i32 = 10_000_000;

fn p(longitude: i32, latitude: i32) -> Point {
    Point {
        longitude,
        latitude,
    }
}

fn at(longitude: f64, latitude: f64) -> Position {
    Position::from_degrees(latitude, longitude).unwrap()
}

/// A square ring of side `side` from (`x`, `y`), with `per_side` positions on each side.
fn square(x: i32, y: i32, side: i32, per_side: i32) -> Vec<Point> {
    let step = side / per_side;
    let mut ring = Vec::new();
    ring.extend((0..per_side).map(|i| p(x + i * step, y)));
    ring.extend((0..per_side).map(|i| p(x + side, y + i * step)));
    ring.extend((0..per_side).map(|i| p(x + side - i * step, y + side)));
    ring.extend((0..per_side).map(|i| p(x, y + side - i * step)));
    ring
}

fn count(pieces: &[Vec<Vec<Point>>]) -> usize {
    pieces.iter().flatten().map(Vec::len).sum()
}

fn in_any(pieces: &[Vec<Vec<Point>>], at: Point) -> bool {
    pieces.iter().any(|rings| covers(rings, at))
}

#[test]
fn a_small_area_is_one_piece() {
    let rings = vec![square(0, 0, 1_000, 10), square(200, 200, 100, 2)];
    assert_eq!(cut_area(rings.clone()), [rings]);
}

#[test]
fn a_large_area_with_a_hole_is_cut() {
    let rings = vec![
        square(0, 0, DEGREE, 500),
        square(DEGREE / 4, DEGREE / 4, DEGREE / 2, 300),
    ];
    let pieces = cut_area(rings.clone());
    assert!(pieces.len() > 4);
    for piece in &pieces {
        assert!(piece.iter().map(Vec::len).sum::<usize>() <= AREA_POSITIONS);
    }
    for i in 0..=40 {
        for j in 0..=40 {
            // Off the edges of both rings.
            let at = p(i * (DEGREE / 40) + 137, j * (DEGREE / 40) + 211);
            assert_eq!(in_any(&pieces, at), covers(&rings, at), "{at:?}");
        }
    }
}

#[test]
fn a_hole_is_never_covered_on_a_cut() {
    let rings = vec![
        square(0, 0, DEGREE, 200),
        square(100_000, 100_000, DEGREE - 200_000, 200),
    ];
    let pieces = cut_area(rings.clone());
    for piece in &pieces {
        let xs = || piece.iter().flatten().map(|at| at.longitude);
        let ys = || piece.iter().flatten().map(|at| at.latitude);
        for x in [xs().min().unwrap(), xs().max().unwrap()] {
            for y in [ys().min().unwrap(), ys().max().unwrap()] {
                let at = p(x, y);
                let in_hole =
                    x > 100_000 && x < DEGREE - 100_000 && y > 100_000 && y < DEGREE - 100_000;
                if in_hole {
                    assert!(!covers(piece, at), "{at:?}");
                }
            }
        }
    }
}

#[test]
fn the_edge_of_an_area_belongs_to_it() {
    let rings = vec![square(0, 0, 1_000, 1)];
    for at in [p(0, 0), p(500, 0), p(1_000, 1_000), p(0, 999)] {
        assert!(covers(&rings, at), "{at:?}");
    }
    assert!(!covers(&rings, p(1_001, 0)));
}

#[test]
fn an_area_across_180_degrees_is_cut_there() {
    let west = HALF_TURN - DEGREE;
    let rings = vec![vec![
        p(west, 0),
        p(-HALF_TURN + DEGREE, 0),
        p(-HALF_TURN + DEGREE, DEGREE),
        p(west, DEGREE),
    ]];
    let pieces = cut_area(rings);
    assert_eq!(pieces.len(), 2);
    for piece in &pieces {
        let xs = || piece.iter().flatten().map(|at| at.longitude);
        assert_eq!(xs().max().unwrap() - xs().min().unwrap(), DEGREE);
    }
    assert!(in_any(&pieces, p(HALF_TURN - 5, DEGREE / 2)));
    assert!(in_any(&pieces, p(-HALF_TURN + 5, DEGREE / 2)));
    assert!(!in_any(&pieces, p(0, DEGREE / 2)));
}

#[test]
fn an_area_that_cannot_be_cut_small_stays_within_four_times_its_positions() {
    // A comb: every cut across the teeth adds positions to every tooth.
    let mut ring = Vec::new();
    for i in 0..2_000 {
        ring.push(p(i * 20, 0));
        ring.push(p(i * 20 + 10, DEGREE));
    }
    ring.push(p(40_000, -10));
    ring.push(p(0, -10));
    let total = ring.len();
    assert!(count(&cut_area(vec![ring])) <= 4 * total);
}

#[test]
fn an_area_that_crosses_180_degrees_again_and_again_stays_within_four_times() {
    let mut ring = Vec::new();
    for i in 0..1_000 {
        ring.push(p(HALF_TURN - 10, i * 200));
        ring.push(p(-HALF_TURN + 10, i * 200 + 100));
    }
    ring.push(p(HALF_TURN - 1_000, DEGREE));
    let total = ring.len();
    assert!(count(&cut_area(vec![ring])) <= 4 * total);
}

#[test]
fn rings_without_positions_are_left_out() {
    // Found by fuzzing: the box of nothing overflowed.
    assert_eq!(cut_area(vec![Vec::new()]), Vec::<Vec<Vec<Point>>>::new());
    assert_eq!(cut_area(vec![Vec::new(), square(0, 0, 100, 1)]).len(), 0);
    let ring = square(0, 0, 100, 1);
    assert_eq!(cut_area(vec![ring.clone(), Vec::new()]), [vec![ring]]);
}

#[test]
fn positions_all_in_one_place_are_not_cut_without_end() {
    let pieces = cut_area(vec![vec![p(5, 5); 1_000]]);
    assert!(count(&pieces) <= 4_000);
}

#[test]
fn a_long_line_is_cut_into_runs_that_share_their_ends() {
    let line: Vec<Point> = (0..200).map(|i| p(i, i)).collect();
    let runs = cut_line(&line);
    assert_eq!(runs.len(), 4);
    assert!(runs.iter().all(|run| run.len() <= LINE_POSITIONS));
    for pair in runs.windows(2) {
        assert_eq!(pair[0].last(), pair[1].first());
    }
    let mut joined = runs[0].clone();
    for run in &runs[1..] {
        joined.extend_from_slice(&run[1..]);
    }
    assert_eq!(joined, line);
}

#[test]
fn a_line_across_180_degrees_is_cut_there() {
    let line = [p(HALF_TURN - 10, 0), p(-HALF_TURN + 30, 400)];
    assert_eq!(
        cut_line(&line),
        [
            vec![p(HALF_TURN - 10, 0), p(HALF_TURN, 100)],
            vec![p(-HALF_TURN, 100), p(-HALF_TURN + 30, 400)],
        ]
    );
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

fn quality(position: u8) -> Quality {
    Quality {
        position: Value::Given(position),
        accuracy: Value::Absent,
    }
}

fn feature(geometry: Geometry) -> Feature {
    Feature {
        id: FeatureId {
            agency: 550,
            number: 1,
            subdivision: 1,
        },
        class: Class::Coastline,
        source: Code::Number(30),
        name: "".into(),
        geometry,
        values: Values::default(),
        attributes: Vec::new(),
        written: Vec::new(),
        links: Vec::new(),
    }
}

fn along(edge: usize) -> EdgeUse {
    EdgeUse {
        edge,
        reversed: false,
        data_limit: false,
        masked: false,
    }
}

/// A line of two edges of different quality, a point, and 150 soundings.
fn cell() -> Cell {
    let node = |x: f64| Node {
        position: at(x, 0.0),
        quality: Quality::default(),
    };
    let edge = |start, end, x: f64, q| Edge {
        start,
        end,
        between: vec![at(x, 0.5)],
        quality: q,
    };
    let soundings = (0..150)
        .map(|i| Sounding {
            position: at(f64::from(i) * 1e-4, 1.0),
            depth: f64::from(i) / 10.0,
        })
        .collect();
    let features = vec![
        feature(Geometry::Lines(vec![vec![along(0), along(1)]])),
        feature(Geometry::Point(0)),
        feature(Geometry::Soundings(vec![0])),
    ];
    Cell::new(
        header(),
        vec![node(0.0), node(1.0), node(2.0)],
        vec![edge(0, 1, 0.5, quality(1)), edge(1, 2, 1.5, quality(4))],
        vec![SoundingGroup {
            soundings,
            quality: quality(10),
        }],
        features,
    )
    .unwrap()
}

#[test]
fn a_line_starts_a_new_piece_where_its_quality_changes() {
    let cell = cell();
    let line = &cell.features()[0];
    let got = pieces(&cell, line);
    let (d, half) = (DEGREE, DEGREE / 2);
    assert_eq!(
        got,
        [
            Piece {
                shape: Shape::Line(vec![p(0, 0), p(half, half), p(d, 0)]),
                quality: quality(1),
            },
            Piece {
                shape: Shape::Line(vec![p(d, 0), p(d + half, half), p(2 * d, 0)]),
                quality: quality(4),
            },
        ]
    );
    assert_eq!(
        qualities(&cell, line),
        [Quality::default(), quality(1), quality(4)]
    );
}

#[test]
fn a_point_and_soundings_are_pieces() {
    let cell = cell();
    assert_eq!(
        pieces(&cell, &cell.features()[1]),
        [Piece {
            shape: Shape::Point(p(0, 0)),
            quality: Quality::default(),
        }]
    );
    let soundings = pieces(&cell, &cell.features()[2]);
    let lengths: Vec<usize> = soundings
        .iter()
        .map(|piece| match &piece.shape {
            Shape::Soundings(s) => s.len(),
            _ => 0,
        })
        .collect();
    assert_eq!(lengths, [64, 64, 22]);
    assert!(soundings.iter().all(|piece| piece.quality == quality(10)));
    assert!(
        matches!(&soundings[2].shape, Shape::Soundings(s) if s[21] == (p(149_000, DEGREE), 14.9))
    );
}

#[test]
fn a_shape_comes_back_from_its_bytes() {
    let ring = vec![
        p(HALF_TURN, QUARTER_TURN),
        p(-HALF_TURN, -QUARTER_TURN),
        p(0, 7),
    ];
    for shape in [
        Shape::Point(p(-HALF_TURN, QUARTER_TURN)),
        Shape::Soundings(vec![(p(1, 2), -3.25), (p(-4, 5), 1e9)]),
        Shape::Line(ring.clone()),
        Shape::Area(vec![ring.clone(), ring]),
    ] {
        assert_eq!(decode(&encode(&shape)), Some(shape));
    }
}

#[test]
fn numbers_of_each_length_come_back() {
    // Differences that take one to five bytes.
    for longitude in [
        0,
        63,
        64,
        8_191,
        8_192,
        1_048_575,
        1_048_576,
        134_217_728,
        HALF_TURN,
    ] {
        for longitude in [longitude, -longitude] {
            let shape = Shape::Point(p(longitude, 0));
            assert_eq!(decode(&encode(&shape)), Some(shape));
        }
    }
    assert_eq!(encode(&Shape::Point(p(0, 0))), [0, 0, 0]);
    assert_eq!(encode(&Shape::Point(p(64, -64))), [0, 0x80, 0x01, 0x7f]);
}

#[test]
fn bytes_that_are_no_shape_are_none() {
    let good = encode(&Shape::Area(vec![square(0, 0, 100, 4)]));
    for end in 0..good.len() {
        assert_eq!(decode(&good[..end]), None, "{end}");
    }
    let mut longer = good.clone();
    longer.push(0);
    assert_eq!(decode(&longer), None);
    // A count far beyond the bytes, and a position off the earth.
    assert_eq!(decode(&[2, 0xff, 0xff, 0xff, 0xff, 0x0f]), None);
    assert_eq!(decode(&[0, 0, 0xfe, 0xff, 0xff, 0xff, 0x0f]), None);
    assert_eq!(decode(&[9]), None);
}

proptest! {
    #[test]
    fn a_cut_area_covers_what_the_area_covers(
        radii in prop::collection::vec(200_000..1_000_000_i32, 300..900),
        x in prop::sample::select(vec![0, HALF_TURN - 100_000]),
        probes in prop::collection::vec((-1_000_000..1_000_000_i32, -1_000_000..1_000_000_i32), 50),
    ) {
        // A star about (x, 0), which may be on both sides of 180 degrees.
        let wrap = |v: i64| {
            let turn = 2 * i64::from(HALF_TURN);
            let v = (v + i64::from(HALF_TURN)).rem_euclid(turn) - i64::from(HALF_TURN);
            i32::try_from(v).unwrap()
        };
        let n = radii.len();
        let flat: Vec<Point> = radii.iter().enumerate().map(|(i, &r)| {
            let angle = std::f64::consts::TAU * i as f64 / n as f64;
            p((f64::from(r) * angle.cos()) as i32, (f64::from(r) * angle.sin()) as i32)
        }).collect();
        let ring = flat.iter().map(|at| p(wrap(i64::from(x) + i64::from(at.longitude)), at.latitude)).collect();
        let pieces = cut_area(vec![ring]);
        for (dx, dy) in probes {
            let near = |d: i32| {
                let near_edge = [-3, 0, 3].iter().flat_map(|&a| [-3, 0, 3].map(|b| (a, b)));
                near_edge.map(|(a, b)| covers(std::slice::from_ref(&flat), p(dx + a * d, dy + b * d)))
                    .collect::<std::collections::HashSet<_>>().len() > 1
            };
            if near(3) {
                continue;
            }
            let want = covers(std::slice::from_ref(&flat), p(dx, dy));
            prop_assert_eq!(in_any(&pieces, p(wrap(i64::from(x) + i64::from(dx)), dy)), want);
        }
    }

    /// Columns side by side make edges along the lines the cuts are made on, and across the gaps
    /// between them.
    #[test]
    fn a_cut_of_columns_and_holes_is_exact(
        heights in prop::collection::vec(1..40_i32, 80..200),
        holes in prop::collection::btree_set(0..80_i32, 0..20),
        probes in prop::collection::vec((0..2_000_i32, 0..42_i32), 300),
    ) {
        let mut outer = vec![p(0, -2)];
        for (i, &height) in heights.iter().enumerate() {
            let x = i32::try_from(i).unwrap() * 10;
            outer.extend([p(x, height), p(x + 10, height)]);
        }
        outer.push(p(i32::try_from(heights.len()).unwrap() * 10, -2));
        outer.dedup();
        let mut rings = vec![outer];
        rings.extend(holes.iter().map(|&i| square(i * 10 + 2, -1, 1, 1)));
        let pieces = cut_area(rings.clone());
        for (x, y) in probes {
            let at = p(x, y - 2);
            prop_assert_eq!(in_any(&pieces, at), covers(&rings, at), "{:?}", at);
        }
    }

    #[test]
    fn no_bytes_make_the_decoder_panic(bytes in prop::collection::vec(any::<u8>(), 0..200)) {
        let _ = decode(&bytes);
    }
}

#[test]
fn an_area_with_a_hole_listed_twice_is_not_lost() {
    let hole = square(100, 100, 800, 100);
    let rings = vec![square(0, 0, 1_000, 100), hole.clone(), hole];
    let pieces = cut_area(rings.clone());
    for at in [p(50, 50), p(500, 500), p(950, 950)] {
        assert_eq!(in_any(&pieces, at), covers(&rings, at), "{at:?}");
    }
}

#[test]
fn a_cut_leaves_no_edge_across_a_gap() {
    // A U open to the north, with many positions on its sides.
    let mut ring = Vec::new();
    ring.extend((0..100).map(|i| p(i * 30, 0)));
    ring.extend((0..90).map(|i| p(3_000, i * 100)));
    ring.extend((0..10).map(|i| p(3_000 - i * 100, 9_000)));
    ring.extend((0..80).map(|i| p(2_000, 9_000 - i * 100)));
    ring.extend((0..10).map(|i| p(2_000 - i * 100, 1_000)));
    ring.extend((0..80).map(|i| p(1_000, 1_000 + i * 100)));
    ring.extend((0..10).map(|i| p(1_000 - i * 100, 9_000)));
    ring.extend((0..90).map(|i| p(0, 9_000 - i * 100)));
    let pieces = cut_area(vec![ring.clone()]);
    assert!(pieces.len() > 1);
    let rings = [ring];
    for y in 1_001..9_000 {
        for x in [1_100, 1_500, 1_900] {
            assert!(!in_any(&pieces, p(x, y)), "{x} {y}");
        }
        assert_eq!(in_any(&pieces, p(500, y)), covers(&rings, p(500, y)), "{y}");
    }
}

/// SPEC-0191, criterion 12.
#[test]
fn a_sounding_that_is_not_finite_is_no_shape() {
    for bad in [f64::NAN, f64::INFINITY] {
        let shape = Shape::Soundings(vec![(p(1, 1), bad)]);
        assert_eq!(decode(&encode(&shape)), None, "{bad}");
    }
}
