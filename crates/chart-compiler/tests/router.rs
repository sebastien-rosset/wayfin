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
use engine_api::{Area, ChartQueryError, CheckLimits, RouteTiming};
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

/// The route of each pair of places, which must be clear.
fn run(region: &str, pairs: &[(Place, Place)]) -> Vec<Vec<Position>> {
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
    // A boat of 2 m draft with the clearances of the Standard profile.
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
    };
    let at = |latitude, longitude| Position::from_degrees(latitude, longitude).unwrap();
    // Off Shilshole to off Edmonds, off Elliott Bay to off Kingston, and on to Port Townsend.
    let mut routes = Vec::new();
    for &(start, goal) in pairs {
        let (start, goal) = (at(start.0, start.1), at(goal.0, goal.1));
        let began = Instant::now();
        let problem = Problem {
            start,
            goal,
            day: limits,
            night: limits,
            timing: RouteTiming::Any,
        };
        let solved = solve(&problem, &store, &Kept::default()).unwrap();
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
            Solved::NoRoute(why) => panic!("{start:?} to {goal:?}: {why:?}, {took:?}"),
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
