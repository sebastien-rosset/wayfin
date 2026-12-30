//! SPEC-0199, criterion 2: the parts of the search, on graphs made by hand.

use std::cell::RefCell;

use chart::index::Water as At;
use proptest::prelude::*;

use super::*;
use crate::router::Halt;

/// No leg counts for more than its length.
const NONE: fn(Position, Position) -> f64 = |_, _| 0.0;

fn at(east: f64, north: f64) -> Position {
    Position::from_degrees(north / 1000.0, east / 1000.0).unwrap()
}

#[test]
fn a_triangle_holds_what_is_inside_it_also_across_180_degrees() {
    let place = |longitude, latitude| Position::from_degrees(latitude, longitude).unwrap();
    let triangle = |west: f64, east: f64| Triangle {
        corners: [place(west, 10.0), place(east, 10.0), place(west, 12.0)],
        water: At::Depth(5.0),
        neighbours: [None; 3],
    };
    let plain = triangle(20.0, 22.0);
    assert!(holds(&plain, place(20.5, 10.5)));
    assert!(holds(&plain, place(21.0, 10.0)));
    assert!(!holds(&plain, place(21.8, 11.8)));
    assert!(!holds(&plain, place(19.5, 10.5)));
    let across = triangle(179.0, -179.0);
    assert!(holds(&across, place(-179.6, 10.2)));
    assert!(!holds(&across, place(178.5, 10.2)));
}

/// The shortest way, with what is left to the goal taken at its true length.
fn shortest_of(graph: &Graph, level: Level<'_>) -> Result<Vec<Position>, Option<(Position, f64)>> {
    shortest(graph, level, &NONE, 1.0, &Estimate::new(graph, &|| None))
}

/// Two ways round: over place 2, which is shorter, and over place 3.
fn graph() -> Graph {
    Graph {
        places: vec![at(0.0, 0.0), at(20.0, 0.0), at(10.0, 1.0), at(10.0, 8.0)],
        around: vec![vec![(0, 3), (2, 0), (3, 1)], vec![(2, 0), (3, 1), (1, 3)]],
        ends: [vec![0], vec![1]],
        borders: vec![[0, 1], [0, 1]],
        linked: Default::default(),
    }
}

#[test]
fn the_shorter_way_is_taken_and_each_leg_knows_how_far_was_sailed() {
    let graph = graph();
    let seen = RefCell::new(Vec::new());
    let way = shortest_of(&graph, &|from, to, sailed| {
        seen.borrow_mut().push((from, to, sailed));
        // The straight line is blocked.
        (!(from == graph.places[0] && to == graph.places[1])).then_some(0)
    })
    .unwrap();
    assert_eq!(way, [graph.places[0], graph.places[2], graph.places[1]]);
    let first = length(graph.places[0], graph.places[2]);
    for &(from, to, sailed) in seen.borrow().iter() {
        let expected = if from == graph.places[0] { 0.0 } else { first };
        assert!((sailed - expected).abs() < 1e-6, "{from:?} {to:?} {sailed}");
    }
    // Where no leg into the goal is clear there is no way.
    let stopped = shortest_of(&graph, &|_, to, _| (to != graph.places[1]).then_some(0));
    let (reached, sailed) = stopped.unwrap_err().unwrap();
    // The nearest to the goal that was reached, and how far it is from the start.
    assert_eq!(reached, graph.places[2]);
    assert!((sailed - first).abs() < 1e-6, "{sailed}");
}

#[test]
fn the_distance_along_a_way_adds_up() {
    let way = [at(0.0, 0.0), at(10.0, 0.0), at(10.0, 10.0)];
    let along = sailed(&way);
    let (one, two) = (length(way[0], way[1]), length(way[1], way[2]));
    assert_eq!(along.len(), 3);
    assert!((along[1] - one).abs() < 1e-6 && (along[2] - one - two).abs() < 1e-6);
}

#[test]
fn places_that_are_not_needed_are_left_out() {
    let way: Vec<Position> = (0..20).map(|n| at(f64::from(n), 0.0)).collect();
    assert_eq!(
        shortened(&way, &|_, _, _| Some(0), &NONE),
        [way[0], way[19]]
    );
    assert_eq!(shortened(&way, &|_, _, _| None, &NONE), way);
    // Legs of at most 7 steps are clear: each goes as far as it can, and knows how far in it is.
    let reach = length(way[0], way[7]) + 0.01;
    let kept = shortened(
        &way,
        &|from, to, before| {
            assert!((before - length(way[0], from)).abs() < 1e-6, "{before}");
            (length(from, to) < reach).then_some(0)
        },
        &NONE,
    );
    assert_eq!(kept, [way[0], way[7], way[14], way[19]]);
}

#[test]
fn a_corner_is_pulled_towards_the_straight_line() {
    let mut way = vec![at(0.0, 0.0), at(10.0, 8.0), at(20.0, 0.0)];
    pulled(&mut way, &|_, _, _| Some(0), &NONE);
    assert!(way[1].latitude_degrees() < 1e-4, "{way:?}");
    // Not past what is in the way: here nothing south of 4 m north.
    let mut way = vec![at(0.0, 0.0), at(10.0, 8.0), at(20.0, 0.0)];
    let low = at(0.0, 4.0).latitude_degrees();
    pulled(
        &mut way,
        &|from, to, _| (from.latitude_degrees().max(to.latitude_degrees()) >= low).then_some(0),
        &NONE,
    );
    assert!((way[1].latitude_degrees() - low).abs() < 1e-4, "{way:?}");
}

// SPEC-0203, criteria 3 and 4: a longer way is taken over one that keeps less.
#[test]
fn a_way_that_keeps_more_is_taken_though_it_is_longer() {
    let graph = graph();
    let (short, long) = (graph.places[2], graph.places[3]);
    let way = |over_short: u8, over_long: u8| {
        shortest_of(&graph, &|from, to, _| {
            if from == short || to == short {
                Some(over_short)
            } else if from == long || to == long {
                Some(over_long)
            } else {
                None
            }
        })
        .unwrap()[1]
    };
    assert_eq!(way(0, 0), short);
    assert_eq!(way(1, 0), long);
    assert_eq!(way(0, 1), short);
    assert_eq!(way(7, 4), long);
    assert_eq!(way(4, 7), short);
}

// SPEC-0203, criteria 3 and 4: a leg that is moved is asked about with the distance sailed to
// where it starts, as the night depends on it.
#[test]
fn a_pulled_leg_knows_how_far_was_sailed_to_it() {
    let mut way = vec![at(0.0, 0.0), at(10.0, 8.0), at(20.0, 0.0)];
    let start = way[0];
    pulled(
        &mut way,
        &|from, _, so_far| {
            assert!((so_far - length(start, from)).abs() < 1e-6, "{so_far}");
            Some(0)
        },
        &NONE,
    );
    assert!(way[1].latitude_degrees() < 1e-4, "{way:?}");
}

fn east(longitude: f64) -> Position {
    Position::from_degrees(0.0, longitude).unwrap()
}

/// The two ends, and a place in the one triangle that the first end borders.
fn beside_the_start(longitude: f64) -> Graph {
    Graph {
        places: vec![east(0.0), east(0.1), east(longitude)],
        around: vec![vec![(0, 3), (2, 0)]],
        ends: [vec![0], Vec::new()],
        borders: vec![[0, 0]],
        linked: Default::default(),
    }
}

// SPEC-0203, criterion 5: an end is shut where the passage set gets no farther than the length
// of close quarters from it.
#[test]
fn an_end_is_shut_until_the_passage_set_gets_past_the_length() {
    let graph = beside_the_start(0.001);
    let passage = |_, _, _| Some(levels::MINIMUM);
    let tight = |_, _, _| Some(levels::CLOSE);
    let reach = length(east(0.0), east(0.001));
    // To the other end over no triangle at all, which the passage set may or may not keep.
    let across = |_, to: Position, _| (to == east(0.1)).then_some(0);
    assert!(!shut(&graph, 0, 10_000.0, &across));
    assert!(shut(&graph, 0, reach, &|from, to, so_far| {
        passage(from, to, so_far).filter(|_| to != east(0.1))
    }));
    let near = |_, to: Position, _| (to == east(0.001)).then_some(0);
    assert!(
        shut(&graph, 0, reach, &near),
        "as far as the length is not past it"
    );
    assert!(!shut(&graph, 0, reach - 0.001, &near));
    assert!(shut(&graph, 0, reach - 0.001, &|from, to, so_far| {
        tight(from, to, so_far).filter(|_| to != east(0.1))
    }));
}

#[test]
fn the_goal_is_looked_at_from_its_own_side() {
    let graph = beside_the_start(0.001);
    // Only the way to the start is kept: the goal reaches it directly, over no triangle.
    let to_start = |_, to: Position, _| (to == east(0.0)).then_some(0);
    assert!(!shut(&graph, 1, 10_000.0, &to_start));
    let to_goal = |_, to: Position, _| (to == east(0.1)).then_some(0);
    assert!(
        shut(&graph, 1, 10_000.0, &to_goal),
        "nothing else leads there"
    );
}

// SPEC-0003, criterion 29: close quarters end at the first water where the passage margins hold.
#[test]
fn a_leg_in_close_quarters_is_parted_where_the_passage_margins_hold_again() {
    // Passage margins hold everywhere but between 13 and 16 of the way east.
    let way = [at(0.0, 0.0), at(10.0, 0.0), at(20.0, 0.0), at(30.0, 0.0)];
    let east = |place: Position| length(way[0], place) / length(way[0], at(1.0, 0.0));
    let tight = |west: f64, east_end: f64| {
        move |from: Position, to: Position, sailed: f64| {
            // Each leg is asked about with how far was sailed to its start.
            assert!((sailed - length(way[0], from)).abs() < 0.01, "{sailed}");
            let clear = east(to) <= west || east(from) >= east_end;
            Some(if clear { 0 } else { levels::CLOSE })
        }
    };
    let found = |way: &[Position], shut, level: Level<'_>| {
        parted(way, shut, level)
            .into_iter()
            .map(|place| east(place).round())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        found(&way, [false; 2], &tight(13.0, 16.0)),
        [0.0, 10.0, 13.0, 16.0, 20.0, 30.0]
    );
    // A leg alone is parted only on the side away from an end that is shut.
    let leg = [way[0], way[1]];
    assert_eq!(found(&leg, [false; 2], &tight(0.0, 3.0)), [0.0, 10.0]);
    assert_eq!(
        found(&leg, [true, false], &tight(0.0, 3.0)),
        [0.0, 3.0, 10.0]
    );
    assert_eq!(
        found(&leg, [false, true], &tight(7.0, 10.1)),
        [0.0, 7.0, 10.0]
    );
    // Nothing of a leg is taken off a shut end towards its way out.
    assert_eq!(found(&leg, [true, false], &tight(7.0, 10.1)), [0.0, 10.0]);
}

// SPEC-0204, criterion 4: metres outside a channel count when a way is chosen.
#[test]
fn metres_outside_a_channel_count_for_a_way() {
    let graph = graph();
    let (short, long) = (graph.places[2], graph.places[3]);
    let way = |share: f64| {
        let outside = |from: Position, to: Position| {
            if from == short || to == short {
                share * length(from, to)
            } else {
                0.0
            }
        };
        // The straight line is blocked.
        let level = |from, to, _| (from != graph.places[0] || to != graph.places[1]).then_some(0);
        shortest(
            &graph,
            &level,
            &outside,
            1.0,
            &Estimate::new(&graph, &|| None),
        )
        .unwrap()[1]
    };
    // The long way is a little over a quarter longer.
    assert_eq!(way(0.2), short);
    assert_eq!(way(0.4), long);
}

// SPEC-0204, criterion 4: a leg that keeps less counts its metres outside at the same weight.
#[test]
fn metres_outside_a_channel_are_weighed_with_the_leg() {
    let graph = graph();
    let (short, long) = (graph.places[2], graph.places[3]);
    let over = |place| length(graph.places[0], place) + length(place, graph.places[1]);
    let level = |from: Position, to: Position, _| {
        if from == short || to == short {
            Some(0)
        } else {
            (from == long || to == long).then_some(1)
        }
    };
    // The short way, which keeps what is wanted, counts for this many times the long one, which
    // does not and so counts for 1,000 times its length.
    let way = |times: f64| {
        let more = times * over(long) - over(short);
        let outside = |from: Position, to: Position| {
            if from == short || to == short {
                more / 2.0
            } else {
                0.0
            }
        };
        shortest(
            &graph,
            &level,
            &outside,
            1.0,
            &Estimate::new(&graph, &|| None),
        )
        .unwrap()[1]
    };
    assert_eq!(way(999.5), short);
    assert_eq!(way(1_000.5), long);
}

// SPEC-0204, criterion 4: places are left out of a way that is partly outside channels, where the
// leg that takes their place is no more outside than they were.
#[test]
fn places_are_left_out_of_a_way_outside_channels() {
    let way: Vec<Position> = (0..20).map(|n| at(f64::from(n), 0.0)).collect();
    let half = |from, to| 0.5 * length(from, to);
    assert_eq!(
        shortened(&way, &|_, _, _| Some(0), &half),
        [way[0], way[19]]
    );
}

// SPEC-0204, criterion 4: a corner is not pulled to where the legs count for more.
#[test]
fn a_corner_is_not_pulled_farther_out_of_a_channel() {
    let low = at(0.0, 4.0).latitude_degrees();
    // Outside channels for half of each leg that reaches 4 m north, and for all of the others.
    let outside = |from: Position, to: Position| {
        let north = from.latitude_degrees().max(to.latitude_degrees());
        length(from, to) * if north >= low { 0.5 } else { 1.0 }
    };
    let mut way = vec![at(0.0, 0.0), at(10.0, 8.0), at(20.0, 0.0)];
    pulled(&mut way, &|_, _, _| Some(0), &outside);
    assert!((way[1].latitude_degrees() - low).abs() < 1e-4, "{way:?}");
    // A corner that saves less than a centimetre is still pulled.
    let mut way = vec![at(0.0, 0.0), at(10.0, 0.018), at(20.0, 0.0)];
    let half = |from, to| 0.5 * length(from, to);
    pulled(&mut way, &|_, _, _| Some(0), &half);
    assert!(way[1].latitude_degrees() < 1e-6, "{way:?}");
}

/// A graph in which each place is joined to every other: all on the edges of one triangle, each
/// on an edge of its own. The first two are the ends.
fn joined(places: Vec<Position>) -> Graph {
    let around = (0..places.len())
        .map(|place| (place as u32, place as u8))
        .collect();
    let borders = vec![[0, 0]; places.len() - 2];
    Graph {
        places,
        around: vec![around],
        ends: [vec![0], vec![0]],
        borders,
        linked: Default::default(),
    }
}

/// The length of a way.
fn long(way: &[Position]) -> f64 {
    sailed(way).last().copied().unwrap_or(0.0)
}

// SPEC-0199, criterion 20: a way a little longer than the shortest is taken where it leads more
// straight to the goal, so that less is looked at; never below the wanted margins.
#[test]
fn a_way_a_little_longer_is_taken_to_look_at_less() {
    let graph = joined(vec![
        at(0.0, 0.0),
        at(20.0, 0.0),
        at(2.0, 5.0),
        at(18.0, 5.8),
    ]);
    let [start, goal, early, late] = [0, 1, 2, 3].map(|place| graph.places[place]);
    let level = |from: Position, to: Position, _| {
        let legs = [(start, early), (early, goal), (start, late), (late, goal)];
        legs.contains(&(from, to)).then_some(0)
    };
    let exact = shortest(&graph, &level, &NONE, 1.0, &Estimate::new(&graph, &|| None)).unwrap();
    assert_eq!(exact, [start, early, goal]);
    let eager = shortest(
        &graph,
        &level,
        &NONE,
        eagerness(0, false),
        &Estimate::new(&graph, &|| None),
    )
    .unwrap();
    assert_eq!(eager, [start, late, goal]);
    assert!(long(&eager) < long(&exact) * 1.1);
    // Where margins are given up, the way that gives up the fewest is wanted.
    for lowest in [1, levels::MINIMUM, levels::LOWEST] {
        assert_eq!(eagerness(lowest, false), 1.0, "{lowest}");
    }
    // With a clock a longer way may come to a place after dark.
    assert_eq!(eagerness(0, true), 1.0);
}

proptest! {
    // SPEC-0199, criteria 2 and 20: never more than a tenth longer than the shortest way over the
    // graph, whatever bars the legs.
    #[test]
    fn no_way_is_more_than_a_tenth_longer_than_the_shortest(
        places in prop::collection::vec((0.0..20.0_f64, 0.0..20.0_f64), 3..14),
        barred in prop::collection::vec((0..14_usize, 0..14_usize), 0..60),
    ) {
        let places: Vec<Position> = places.iter().map(|&(east, north)| at(east, north)).collect();
        let graph = joined(places.clone());
        let number = |place| places.iter().position(|&one| one == place).unwrap_or(0);
        let clear = |from: usize, to: usize| {
            !barred.contains(&(from, to)) && !barred.contains(&(to, from))
        };
        // The shortest, found by shortening until nothing gets shorter.
        let mut least = vec![f64::INFINITY; places.len()];
        least[0] = 0.0;
        for _ in 0..places.len() {
            for from in 0..places.len() {
                for to in (0..places.len()).filter(|&to| clear(from, to)) {
                    least[to] = least[to].min(least[from] + length(places[from], places[to]));
                }
            }
        }
        let level = |from, to, _| clear(number(from), number(to)).then_some(0);
        match shortest(&graph, &level, &NONE, eagerness(0, false), &Estimate::new(&graph, &|| None)) {
            Ok(way) => prop_assert!(long(&way) <= least[1] * 1.1 + 0.001, "{} {}", long(&way), least[1]),
            Err(_) => prop_assert!(least[1].is_infinite(), "{}", least[1]),
        }
    }
}

/// Round by places 2 and 3, north of the straight line, with a place 4 on the line just short of
/// the goal from which nothing leads on.
fn round_about() -> Graph {
    Graph {
        places: vec![
            at(0.0, 0.0),
            at(10.0, 0.0),
            at(0.0, 5.0),
            at(10.0, 5.0),
            at(9.0, 0.0),
        ],
        around: vec![
            vec![(0, 3), (2, 0), (4, 1)],
            vec![(2, 0), (3, 1)],
            vec![(3, 0), (1, 3)],
        ],
        ends: [vec![0], vec![2]],
        borders: vec![[0, 1], [1, 2], [0, 0]],
        linked: Default::default(),
    }
}

// SPEC-0199, criterion 22: the estimate follows the water, so a place that is near the goal only in
// a straight line is left alone.
#[test]
fn a_place_near_the_goal_only_in_a_straight_line_is_not_looked_at() {
    let graph = round_about();
    let dead_end = graph.places[4];
    let tried = RefCell::new(0);
    let way = shortest_of(&graph, &|from, to, _| {
        // Nothing crosses straight from the start to the goal.
        if to == dead_end {
            *tried.borrow_mut() += 1;
        }
        (!(from == graph.places[0] && to == graph.places[1])).then_some(0)
    })
    .unwrap();
    assert_eq!(way, [0, 2, 3, 1].map(|place| graph.places[place]));
    assert_eq!(*tried.borrow(), 0);
}

// SPEC-0199, criterion 22: what is left is never taken to be less than the straight line, and over
// the graph never more than the shortest way through it.
#[test]
fn what_is_left_lies_between_the_straight_line_and_the_way_through_the_water() {
    let graph = round_about();
    let estimate = Estimate::new(&graph, &|| None);
    let place = |number: usize| graph.places[number];
    let straight = |number: usize| length(place(number), place(1));
    let over = |way: &[usize]| {
        way.windows(2)
            .map(|pair| length(place(pair[0]), place(pair[1])))
            .sum::<f64>()
    };
    for (number, way) in [(3, over(&[3, 1])), (2, over(&[2, 3, 1]))] {
        let left = estimate.left(number, straight(number));
        assert!(left <= way && left > way * 0.98, "{number}: {left} {way}");
    }
    // From the dead end the way is farther than from the start, which is as far as is looked.
    let left = estimate.left(4, straight(4));
    assert!(left > straight(4) * 10.0, "{left}");
    assert!(left <= over(&[4, 2, 3, 1]), "{left}");
}

// SPEC-0206, criteria 7 and 11: told to end, the graph is not gone through.
#[test]
fn an_estimate_that_is_halted_keeps_to_the_straight_line() {
    let graph = round_about();
    let estimate = Estimate::new(&graph, &|| Some(Halt::Stopped));
    let straight = length(graph.places[2], graph.places[1]);
    assert_eq!(estimate.left(2, straight), straight);
}

/// SPEC-0199, criterion 22: the flat measure between two places is never longer than the leg.
#[test]
fn the_flat_measure_is_never_longer_than_the_leg_and_hardly_shorter() {
    let place =
        |latitude: f64, longitude: f64| Position::from_degrees(latitude, longitude).unwrap();
    for (from, to) in [
        ((0.0, 10.0), (0.01, 10.0)),
        ((0.0, 10.0), (0.0, 10.01)),
        ((37.0, -122.0), (37.01, -122.01)),
        ((-60.0, 5.0), (-59.99, 5.02)),
        ((80.0, -30.0), (80.01, -30.04)),
        ((-17.0, 179.995), (-17.01, -179.995)),
    ] {
        let (from, to) = (place(from.0, from.1), place(to.0, to.1));
        let (flat, leg) = (super::estimate::apart(from, to), length(from, to));
        assert!(flat <= leg, "{flat} of {leg}");
        assert!(flat > 0.975 * leg, "{flat} of {leg}");
    }
}

// SPEC-0205, criteria 4 and 9: places beside what is kept off are linked with those within 500 m,
// north or east, and with no others.
#[test]
fn places_beside_what_is_kept_off_are_linked_with_those_near() {
    let start = Position::from_degrees(50.0, 10.0).unwrap();
    let plane = chart::plane::Plane::at(start);
    let at = |x: f64, y: f64| {
        let (longitude, latitude) = plane.point(chart::plane::Xy { x, y }).degrees();
        Position::from_degrees(latitude, longitude).unwrap()
    };
    // The ends, then places 300 m, 300 m and 600 m apart going north, and one 400 m east.
    let places = vec![
        start,
        start,
        at(0.0, 0.0),
        at(0.0, 300.0),
        at(0.0, 600.0),
        at(0.0, 1200.0),
        at(400.0, 0.0),
    ];
    let mut graph = Graph {
        places,
        around: Vec::new(),
        ends: [Vec::new(), Vec::new()],
        borders: Vec::new(),
        linked: Default::default(),
    };
    graph.link(2);
    let linked = |node| {
        let mut all: Vec<usize> = graph.linked(node).collect();
        all.sort_unstable();
        all
    };
    assert_eq!(linked(2), [3, 6]);
    assert_eq!(linked(3), [2, 4, 6]);
    assert_eq!(linked(4), [3]);
    assert_eq!(linked(5), [0; 0]);
    assert_eq!(linked(0), [0; 0]);
}
