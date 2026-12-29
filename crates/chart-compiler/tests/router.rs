//! SPEC-0199, criterion 12: routes on the NOAA cells, across Puget Sound and from San Francisco
//! Bay round the peninsula to Santa Cruz. They compile all the cells of a region, so they run in
//! release, in the nightly workflow.

// The times are printed for the nightly run, which is where they are read.
#![allow(clippy::unwrap_used, clippy::panic, clippy::print_stdout)]

use std::path::{Path, PathBuf};
use std::time::Instant;

use chart::model::Header;
use chart::query::Stored;
use chart_compiler::compile::compile;
use database::chart::Charts;
use engine_api::{Area, ChartQueryError, CheckLimits, CloseQuarters, Margins, RouteTiming};
use geodesy::Position;
use route::check::{Revision, Source};
use route::router::{Kept, Problem, Solved, solve};

struct Dir(PathBuf);

impl Drop for Dir {
    fn drop(&mut self) {}
}

struct Store(Charts);

impl Source for Store {
    fn revision(&self) -> Result<Revision, ChartQueryError> {
        Ok((0, 0))
    }

    fn near(
        &self,
        area: &Area,
        then: &mut dyn FnMut(&[Stored<'_>], &[Header]),
    ) -> Result<(), ChartQueryError> {
        let (found, cells) = self.0.read(area, None, &[], usize::MAX).unwrap();
        let stored: Vec<Stored<'_>> = found
            .iter()
            .map(|one| Stored {
                cell: &one.cell,
                place: one.place,
                class: one.class,
                record: &one.record,
                pieces: &one.pieces,
            })
            .collect();
        then(&stored, &cells);
        Ok(())
    }
}

/// A latitude and a longitude.
type Place = (f64, f64);

/// The charts of every exchange set of a region, compiled.
fn compiled(region: &str) -> (Dir, Store) {
    let dir =
        Dir(std::env::temp_dir().join(format!("noaa-router-{region}-{}", std::process::id())));
    std::fs::create_dir_all(&dir.0).unwrap();
    let noaa =
        Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../third-party-data/noaa/{region}"));
    for set in std::fs::read_dir(noaa).unwrap() {
        let set = set.unwrap().path();
        if set.is_dir() {
            compile(&set, &dir.0).unwrap();
        }
    }
    let store = Store(Charts::open(&dir.0).unwrap());
    (dir, store)
}

/// A boat of 2 m draft with the clearances of the Standard profile.
/// Standard's close quarters.
fn close() -> CloseQuarters {
    CloseQuarters {
        margins: Margins {
            under_keel: 0.2,
            land: 0.5,
            dangers: 0.5,
            lit_marks: 0.5,
            unlit_marks: 0.5,
            structures: 0.5,
            zone_margin: 0.0,
        },
        length: 2_000.0,
    }
}

/// Standard's minima.
fn minimum() -> Margins {
    Margins {
        under_keel: 0.3,
        land: 25.0,
        dangers: 25.0,
        lit_marks: 10.0,
        unlit_marks: 15.0,
        structures: 10.0,
        zone_margin: 50.0,
    }
}

fn standard() -> CheckLimits {
    CheckLimits {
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
    }
}

fn at((latitude, longitude): Place) -> Position {
    Position::from_degrees(latitude, longitude).unwrap()
}

fn solved(store: &Store, (start, goal): (Place, Place), limits: CheckLimits) -> Solved {
    let problem = Problem {
        channel_preference: 0.25,
        start: at(start),
        goal: at(goal),
        day: limits,
        night: limits,
        minimum: minimum(),
        close: close(),
        timing: RouteTiming::Any,
    };
    solve(&problem, store, &Kept::default()).unwrap()
}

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
