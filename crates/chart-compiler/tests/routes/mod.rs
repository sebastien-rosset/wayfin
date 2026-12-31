//! The NOAA cells compiled, and the boat that the route tests sail on them.

// Each test binary uses its own part of this.
#![allow(dead_code, clippy::unwrap_used)]

use std::path::{Path, PathBuf};

use chart::model::Header;
use chart::query::Stored;
use chart_compiler::compile::compile;
use database::chart::Charts;
use engine_api::{Area, ChartQueryError, CheckLimits, CloseQuarters, Margins, RouteTiming};
use geodesy::Position;
use route::check::{Revision, Source};
use route::router::{Kept, Problem, Solved, solve};

pub struct Dir(PathBuf);

impl Drop for Dir {
    fn drop(&mut self) {}
}

pub struct Store(Charts);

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
pub type Place = (f64, f64);

/// The charts of every exchange set of a region, compiled.
pub fn compiled(region: &str) -> (Dir, Store) {
    compiled_together(&[region])
}

/// The charts of several regions, compiled into one store.
pub fn compiled_together(regions: &[&str]) -> (Dir, Store) {
    let dir = Dir(std::env::temp_dir().join(format!(
        "noaa-router-{}-{}",
        regions.join("-"),
        std::process::id()
    )));
    std::fs::create_dir_all(&dir.0).unwrap();
    for region in regions {
        let noaa = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../../third-party-data/noaa/{region}"));
        for set in std::fs::read_dir(noaa).unwrap() {
            let set = set.unwrap().path();
            if set.is_dir() {
                compile(&set, &dir.0).unwrap();
            }
        }
    }
    let store = Store(Charts::open(&dir.0).unwrap());
    (dir, store)
}

/// Standard's close quarters.
pub fn close() -> CloseQuarters {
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
pub fn minimum() -> Margins {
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

/// The clearances of the Standard profile, for a boat of 2 m draft.
pub fn standard() -> CheckLimits {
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
        traffic_rules: true,
        avoid_ship_channels: false,
        scheme_distance: None,
        turbulence_detour: 0.0,
    }
}

pub fn at((latitude, longitude): Place) -> Position {
    Position::from_degrees(latitude, longitude).unwrap()
}

pub fn solved(store: &Store, (start, goal): (Place, Place), limits: CheckLimits) -> Solved {
    let problem = Problem {
        channel_preference: 1.0,
        night_begins: engine_api::NightBegins::Sunset,
        start: at(start),
        goal: at(goal),
        day: limits,
        night: limits,
        minimum: minimum(),
        close: close(),
        timing: RouteTiming::Any,
    };
    solve(&problem, store, &Kept::default(), &|| None).unwrap()
}
