//! SPEC-0199, criterion 12: routes on the NOAA cells, across Puget Sound and from San Francisco
//! Bay round the peninsula to Santa Cruz. They compile all the cells of a region, so they run in
//! release, in the nightly workflow.

// The times are printed for the nightly run, which is where they are read.
#![allow(clippy::unwrap_used, clippy::panic, clippy::print_stdout)]

use std::time::Instant;

use engine_api::{CheckLimits, FindingKind};
use geodesy::Position;
use route::long::solve_long;
use route::router::{Kept, Problem, Solved};

mod routes;
use routes::{Place, at, compiled, compiled_together, solved, standard};

/// The route of each pair of places, which must be clear.
fn run(region: &str, pairs: &[(Place, Place)]) -> Vec<Vec<Position>> {
    let (_dir, store) = compiled(region);
    let mut routes = Vec::new();
    for &pair in pairs {
        let began = Instant::now();
        let solved = solved(&store, pair, standard());
        let took = began.elapsed();
        match solved {
            Solved::Route {
                points,
                length,
                check,
                ..
            } => {
                println!(
                    "{:.1} NM in {} points, {took:?}",
                    length.metres() / 1852.0,
                    points.len()
                );
                assert!(check.clear);
                routes.push(points.iter().map(|p| p.position).collect());
            }
            Solved::NoRoute(why) => panic!("{pair:?}: {why:?}, {took:?}"),
        }
    }
    routes
}

#[test]
#[ignore = "compiles the NOAA cells of Washington; run in release"]
fn routes_across_puget_sound_are_found() {
    run(
        "enc-wa",
        &[
            ((47.690, -122.430), (47.810, -122.400)),
            ((47.610, -122.390), (47.795, -122.470)),
            ((47.690, -122.430), (48.160, -122.740)),
        ],
    );
}

/// SPEC-0199, criterion 16: the cables over Tacoma Narrows chart 60.9 m and no safe clearance.
#[test]
#[ignore = "compiles the NOAA cells of Washington; run in release"]
fn tacoma_narrows_is_passed_only_when_the_profile_opts_in_for_cables() {
    let (_dir, store) = compiled("enc-wa");
    let narrows = ((47.22838, -122.58853), (47.31827, -122.54909));
    // A zone margin of 500 m leaves no room in the sound.
    let off = CheckLimits {
        zone_margin: 50.0,
        ..standard()
    };
    let without = solved(&store, narrows, off);
    assert!(matches!(without, Solved::NoRoute(_)), "a route");
    let opted = CheckLimits {
        cable_margin: Some(5.0),
        traffic_rules: true,
        avoid_ship_channels: false,
        scheme_distance: None,
        ..off
    };
    match solved(&store, narrows, opted) {
        Solved::Route { check, .. } => assert!(check.clear),
        Solved::NoRoute(why) => panic!("{why:?}"),
    }
}

#[test]
#[ignore = "compiles the NOAA cells of California and takes minutes; run in release"]
fn a_route_from_brisbane_round_the_peninsula_to_santa_cruz_is_found() {
    let routes = run("enc-ca", &[((37.670, -122.340), (36.930, -122.020))]);
    let route = routes.first().unwrap();
    // Out through the Golden Gate, which is west of the start and away from the goal.
    assert!(
        route
            .iter()
            .any(|p| p.latitude_degrees() > 37.80 && p.longitude_degrees() < -122.47),
        "{route:?}"
    );
    // No run of short legs, as when the way was made against the lane off the city front in
    // zigzags (SPEC-0199, criterion 15).
    let short = |pair: &[Position]| {
        geodesy::rhumb_line::inverse(pair[0], pair[1])
            .distance
            .metres()
            < 250.0
    };
    let legs: Vec<bool> = route.windows(2).map(short).collect();
    assert!(!legs.windows(2).any(|two| two == [true, true]), "{route:?}");
}

/// SPEC-0203, criterion 11: from a berth of Brisbane Marina, whose water charts less than the
/// boat draws, out to San Francisco Bay.
#[test]
#[ignore = "compiles the NOAA cells of California and takes minutes; run in release"]
fn a_route_from_a_marina_berth_is_found() {
    let (_dir, store) = compiled("enc-ca");
    let (berth, bay) = ((37.6716, -122.3846), (37.670, -122.340));
    match solved(&store, (berth, bay), standard()) {
        Solved::Route {
            points, warnings, ..
        } => {
            assert_eq!(points.first().map(|p| p.position), Some(at(berth)));
            assert_eq!(points.last().map(|p| p.position), Some(at(bay)));
            // What the berth gives up is said.
            assert!(!warnings.is_empty());
        }
        Solved::NoRoute(why) => panic!("{why:?}"),
    }
}

/// SPEC-0205, criterion 15: along the Strait of Juan de Fuca, between Port Angeles and Port
/// Townsend both ways, the route runs neither against a lane nor along a separation zone.
///
/// The zone margin is the smallest that a profile allows: with Standard's 500 m the overview
/// charts' rocks leave no way into Port Townsend at the wanted values, and the search for the
/// least bad one takes minutes (#895). The western end is off Port Angeles, whose harbour has no
/// chart here that is detailed enough to enter on.
#[test]
#[ignore = "compiles the NOAA cells of Washington; run in release"]
fn a_route_along_the_strait_keeps_the_traffic_schemes() {
    let (_dir, store) = compiled("enc-wa");
    let (angeles, townsend) = ((48.16, -123.40), (48.12, -122.72));
    let limits = CheckLimits {
        zone_margin: 50.0,
        ..standard()
    };
    for pair in [(angeles, townsend), (townsend, angeles)] {
        match solved(&store, pair, limits) {
            Solved::Route { check, .. } => {
                assert!(check.clear, "{pair:?}");
                let wrong: Vec<_> = check
                    .findings
                    .iter()
                    .filter(|finding| {
                        matches!(
                            finding.kind,
                            FindingKind::AgainstLane
                                | FindingKind::LaneAngle
                                | FindingKind::TrafficZone
                        )
                    })
                    .collect();
                assert!(wrong.is_empty(), "{pair:?}: {wrong:?}");
            }
            Solved::NoRoute(why) => panic!("{pair:?}: {why:?}"),
        }
    }
}

/// SPEC-0233, criterion 9: more than the index takes at once, from south of the Tacoma Narrows to
/// off Cape Flattery, in pieces.
#[test]
#[ignore = "compiles the NOAA cells of Washington and takes ten minutes; run in release"]
fn a_passage_too_long_to_index_whole_is_found() {
    let (_dir, store) = compiled("enc-wa");
    let limits = CheckLimits {
        zone_margin: 50.0,
        cable_margin: Some(3.0),
        ..standard()
    };
    let problem = Problem {
        channel_preference: 1.0,
        night_begins: engine_api::NightBegins::Sunset,
        start: at((47.250, -122.580)),
        goal: at((48.492, -124.7268)),
        day: limits,
        night: limits,
        minimum: routes::minimum(),
        close: routes::close(),
        timing: engine_api::RouteTiming::Any,
    };
    let began = Instant::now();
    let solved = solve_long(&problem, &store, &Kept::default(), &|| None).unwrap();
    let Solved::Route { length, check, .. } = solved else {
        panic!("{solved:?}, {:?}", began.elapsed());
    };
    println!("{:.1} NM, {:?}", length.metres() / 1852.0, began.elapsed());
    assert!(check.clear);
}

/// SPEC-0233, criterion 10: down the coast of California, wider than 3°: out of Brisbane Marina,
/// under the Bay Bridge and the Golden Gate Bridge with the air draft checked, to Santa Barbara.
#[test]
#[ignore = "compiles the NOAA cells of California and takes many minutes; run in release"]
fn a_passage_from_san_francisco_bay_to_santa_barbara_is_found() {
    let (_dir, store) = compiled_together(&["enc-ca", "enc-ca-coast"]);
    let limits = standard();
    let problem = Problem {
        channel_preference: 1.0,
        night_begins: engine_api::NightBegins::Sunset,
        start: at((37.6716, -122.3846)),
        goal: at((34.4040, -119.6880)),
        day: limits,
        night: limits,
        minimum: routes::minimum(),
        close: routes::close(),
        timing: engine_api::RouteTiming::Any,
    };
    let began = Instant::now();
    let solved = solve_long(&problem, &store, &Kept::default(), &|| None).unwrap();
    let Solved::Route {
        length,
        check,
        points,
        ..
    } = solved
    else {
        panic!("{solved:?}, {:?}", began.elapsed());
    };
    println!("{:.1} NM, {:?}", length.metres() / 1852.0, began.elapsed());
    // Out by the Golden Gate, which lies north of both ends.
    assert!(
        points
            .iter()
            .any(|p| p.position.latitude_degrees() > 37.8
                && p.position.longitude_degrees() < -122.45),
        "{points:?}"
    );
    // The berth and the harbour chart less than the boat draws; nothing else is in the way, and
    // no bridge is too low anywhere.
    let near = |place: Position| {
        [problem.start, problem.goal]
            .iter()
            .any(|&end| geodesy::rhumb_line::inverse(end, place).distance.metres() < 2_000.0)
    };
    let barring: Vec<_> = check
        .findings
        .iter()
        .filter(|f| f.kind.blocks())
        .filter(|f| !(matches!(f.kind, FindingKind::Shallow { .. }) && near(f.position)))
        .collect();
    assert!(barring.is_empty(), "{barring:?}");
}
