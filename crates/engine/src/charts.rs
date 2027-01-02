//! The chart queries of SPEC-0191: the store read, and `chart` asked what it says.

pub(crate) mod library;
mod sea;
#[cfg(test)]
mod tests;

use route::router::Halt;
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use chart::model::Header;
use chart::pieces::Bounds;
use timezones::ZoneFile;

use crate::local_time::Zones;
use chart::portray::{Arrow, Sheet};
use chart::query::{AREA_CLASSES, DEPTH_CLASSES, Stored, area_answer, depth, search_box};
use database::chart::{ChartError, Found};
use engine_api::{
    Amount, Area, BoatDimensions, ChartCatalogue, ChartCell, ChartClass, ChartFeatures, ChartMesh,
    ChartMeshes, ChartPicture, ChartPictureError, ChartPictureRequest, ChartPictures,
    ChartQueryError, ChartRead, ChartValue, CheckPoint, CheckedRoute, CheckedSimplifyError,
    DepthAnswer, Distance, ForecastSample, MAX_CHART_FEATURES, MAX_DEPTH_RADIUS_METRES,
    MAX_PICTURE_CELLS, PlannedRoute, Position, ProfileEntry, ProfileRead, RasterChart, Route,
    RouteAnswer, RouteTiming, RoutingProblem, RoutingProfile, Saved, Simplified, Simplify,
    Source as Forecast, Stop, WaterProduct, When,
};
use route::check::{Revision, Source};
use route::water::Tides;

use crate::routing_profiles;

/// The chart store of one data directory.
#[derive(Debug)]
pub(crate) struct Charts {
    store: database::chart::Charts,
    data: PathBuf,
    kept: route::router::Kept,
}

/// The middle of what a picture shows: of the area asked for, else of the box of the features.
fn middle<'a>(area: Option<&Area>, features: impl Iterator<Item = &'a Found>) -> Option<Position> {
    let [south, west, north, east] = match area {
        Some(area) => [area.south, area.west, area.north, area.east],
        None => {
            let all = features
                .flat_map(|feature| &feature.pieces)
                .filter_map(|piece| piece.shape.bounds())
                .reduce(|all, one| Bounds {
                    west: all.west.min(one.west),
                    east: all.east.max(one.east),
                    south: all.south.min(one.south),
                    north: all.north.max(one.north),
                })?;
            let degrees = |units: i32| f64::from(units) / 1e7;
            [all.south, all.west, all.north, all.east].map(degrees)
        }
    };
    // An area across the 180° meridian has its east below its west.
    let across = if east < west { east + 360.0 } else { east } - west;
    let longitude = (west + across / 2.0 + 180.0).rem_euclid(360.0) - 180.0;
    Position::from_degrees(f64::midpoint(south, north), longitude).ok()
}

/// What the clocks at a position show at an instant; UTC where that cannot be told.
fn local_millis(file: &ZoneFile, position: Option<Position>, unix_millis: i64) -> i64 {
    position
        .and_then(|position| crate::local_time::at(file, position, unix_millis).ok())
        .map_or(unix_millis, |local| local.local_millis)
}

/// Whether a picture of the days from `at` to `until` is of something other than today, all
/// three as the clocks at the chart show them.
fn other_day(at: i64, until: Option<i64>, today: i64) -> bool {
    let day = |time: i64| time.div_euclid(86_400_000);
    day(at) != day(today) || until.is_some_and(|until| day(until) > day(at))
}

/// How much deeper to search for, least first, where a route is too shallow for the water that
/// was found: the fall below the stations' datum, then below their mean sea level, which is what
/// counts where a chart sounds from it (SPEC-0346).
fn low_water(answer: &RouteAnswer) -> Vec<f64> {
    let RouteAnswer::Route(route) = answer else {
        return Vec::new();
    };
    let checked = &route.checked;
    let shallow = checked.check.findings.iter().any(|finding| {
        matches!(finding.kind, engine_api::FindingKind::Shallow { .. }) && finding.kind.blocks()
    });
    if !shallow {
        return Vec::new();
    }
    let water = || checked.water.iter().flatten();
    let datum = -water().map(|water| water.lowest).fold(0.0, f64::min);
    let mean = -water()
        .map(|water| water.lowest_from_mean)
        .fold(0.0, f64::min);
    let mut falls = vec![datum, mean];
    falls.retain(|&fall| fall > 0.0);
    falls.sort_by(f64::total_cmp);
    falls.dedup();
    falls
}

/// Whether a route searched again keeps the water, without giving up a margin that the first
/// did not.
fn keeps_the_water(again: &RouteAnswer, first: &RouteAnswer) -> bool {
    let (RouteAnswer::Route(again), RouteAnswer::Route(first)) = (again, first) else {
        return false;
    };
    let had = |set| first.points.iter().any(|point| point.set == set);
    again.checked.check.clear
        && again
            .points
            .iter()
            .all(|point| point.set.is_none() || had(point.set))
}

/// How far the water is predicted to fall in the next 12 hours from where it is now, by the tide
/// stations within 10 NM (SPEC-0347); 0 with none, or where they cannot be read. `now` is the
/// engine's date.
pub(crate) fn fall_ahead(data: &Path, position: Position, now: i64) -> f64 {
    const AHEAD: i64 = 12 * 3_600_000;
    let Ok(Some(sea)) = sea::Sea::open(data) else {
        return 0.0;
    };
    let fall = sea
        .stations()
        .iter()
        .enumerate()
        .filter(|(_, station)| {
            let away = geodesy::geodesic::inverse(station.position, position);
            away.distance.metres() <= 18_520.0
        })
        .map(|(index, _)| {
            let (here, _) = sea.range(index, Some((now, now)));
            let (low, _) = sea.range(index, Some((now, now + AHEAD)));
            here - low
        })
        .fold(0.0, f64::max);
    if sea.whole().is_ok() { fall } else { 0.0 }
}

impl Charts {
    pub(crate) fn open(data: &Path) -> Result<Self, ChartQueryError> {
        Ok(Self {
            store: database::chart::Charts::open(data).map_err(told)?,
            data: data.to_path_buf(),
            kept: route::router::Kept::default(),
        })
    }
}

impl Charts {
    /// The boat the client gives, else the one of the settings as they are saved now.
    fn boat(&self, given: Option<&BoatDimensions>) -> Result<BoatDimensions, ChartQueryError> {
        if let Some(boat) = given {
            return Ok(*boat);
        }
        let registry = crate::config::registry()
            .map_err(|_| ChartQueryError::Failed("the settings are badly defined".to_owned()))?;
        let saved = crate::config::load(&registry, &self.data).map_err(ChartQueryError::Failed)?;
        let metres = |key| match saved.get(key) {
            Some((::config::Value::Number(metres), _)) => Ok(*metres),
            _ => Err(ChartQueryError::NoDimension(key)),
        };
        Ok(BoatDimensions {
            draft: metres(navcore::settings::DESIGN_DRAFT)?,
            air_draft: metres(navcore::settings::DESIGN_AIR_HEIGHT)?,
            beam: metres(navcore::settings::DESIGN_BEAM)?,
        })
    }

    /// One search, and what is said of the route it finds.
    fn solved(
        &self,
        wanted: &route::router::Problem,
        problem: &RoutingProblem,
        boat: &BoatDimensions,
        profile: &RoutingProfile,
        timing: &RouteTiming<i64>,
        halted: &dyn Fn() -> Option<Halt>,
    ) -> Result<RouteAnswer, ChartQueryError> {
        let solved = match &problem.course {
            None => route::long::solve_long(wanted, self, &self.kept, halted)?,
            Some(course) => {
                // The larger of day and night, which the night is.
                let clearance = profile.night.course_mark;
                route::race::solve_course(wanted, course, clearance, self, &self.kept, halted)?
            }
        };
        Ok(match solved {
            route::router::Solved::NoRoute(why) => RouteAnswer::NoRoute(why),
            route::router::Solved::Route {
                points,
                length,
                legs,
                check,
                warnings,
                cut_short,
            } => {
                let mut checked = CheckedRoute {
                    water: vec![None; legs.len()],
                    profile: profile.clone(),
                    legs,
                    check,
                    warnings,
                };
                // What is said of a route is what a check of it says, tides and all (SPEC-0283).
                if sea::Sea::open(&self.data)?.is_some() {
                    let name = problem.profile.as_deref();
                    // The instant that the route was made for, so that "now" has not moved on.
                    let same =
                        (*timing).try_map(|_, at| Ok::<_, ChartQueryError>(When::Utc(at)))?;
                    let again = self.check_route(&points, Some(boat), name, &same)?;
                    let deeper = wanted.day.draft > boat.draft;
                    if deeper || again.water.iter().any(Option::is_some) {
                        checked = again;
                    }
                }
                RouteAnswer::Route(Box::new(PlannedRoute {
                    points,
                    length,
                    cut_short,
                    checked,
                }))
            }
        })
    }
}

fn told(error: ChartError) -> ChartQueryError {
    match error {
        ChartError::BadArea => ChartQueryError::BadRequest,
        ChartError::TooMany => ChartQueryError::TooMany,
        ChartError::Unreadable(why) => ChartQueryError::Unreadable(why),
        ChartError::Failed(why) => ChartQueryError::Failed(why),
        // Only an addition can meet it.
        ChartError::OtherAgency => ChartQueryError::Failed("the cell is another's".to_owned()),
    }
}

fn stored(found: &[Found]) -> Vec<Stored<'_>> {
    found
        .iter()
        .map(|one| Stored {
            cell: &one.cell,
            place: one.place,
            class: one.class,
            record: &one.record,
            pieces: &one.pieces,
        })
        .collect()
}

impl Source for Charts {
    fn revision(&self) -> Result<Revision, ChartQueryError> {
        self.store.revision().map_err(told)
    }

    fn near(
        &self,
        area: &Area,
        then: &mut dyn FnMut(&[Stored<'_>], &[Header]),
    ) -> Result<(), ChartQueryError> {
        let (found, cells) = self.store.read(area, None, &[], usize::MAX).map_err(told)?;
        then(&stored(&found), &cells);
        Ok(())
    }
}

/// The stream to draw of what the datasets say of a place: of the shallowest depth, and of those
/// the latest issued, with when that one was issued (SPEC-0277).
fn stream(samples: &[ForecastSample]) -> Option<(Arrow, i64)> {
    let currents = samples.iter().filter_map(|sample| {
        let Forecast::Water(water) = &sample.source else {
            return None;
        };
        let WaterProduct::Current { depth, .. } = water.product else {
            return None;
        };
        let arrow = sample.values.iter().find_map(|value| match value.amount {
            Some(Amount::Current { speed, towards }) => Some(Arrow { speed, towards }),
            _ => None,
        })?;
        Some((depth, water.issued, arrow))
    });
    currents
        .min_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)))
        .map(|(_, issued, arrow)| (arrow, issued))
}

impl ChartPictures for Charts {
    fn draw_chart(&self, request: &ChartPictureRequest) -> Result<ChartPicture, ChartPictureError> {
        let names: BTreeSet<&str> = request.cells.iter().map(String::as_str).collect();
        if !(1..=MAX_PICTURE_CELLS).contains(&names.len()) {
            return Err(ChartPictureError::Size);
        }
        // Before any chart is read: a time that names no instant refuses the whole request.
        let resolve = crate::local_time::resolver(&self.data);
        let time = |what, when: Option<&When>| {
            when.map(|when| resolve(what, when.clone()))
                .transpose()
                .map_err(ChartPictureError::Time)
        };
        let at = time("at", request.at.as_ref())?;
        let until = time("until", request.until.as_ref())?;
        let currents_at = time("currents", request.currents.as_ref().map(|c| &c.at))?;
        let failed = |error| ChartPictureError::Store(told(error));
        let installed = self.store.cells().map_err(failed)?;
        let mut cells = Vec::new();
        for name in names {
            let whole = self
                .store
                .whole_cell(name)
                .map_err(failed)?
                .ok_or_else(|| ChartPictureError::UnknownCell(name.to_owned()))?;
            let header = installed.iter().find(|cell| cell.name == name);
            let scale = header.and_then(|cell| match cell.scale {
                ChartValue::Given(scale) => Some(scale),
                _ => None,
            });
            cells.push((name, scale, whole));
        }
        let features: Vec<_> = cells
            .iter()
            .map(|(_, _, whole)| stored(&whole.features))
            .collect();
        let sheets: Vec<_> = cells
            .iter()
            .zip(&features)
            .map(|((cell, scale, whole), features)| Sheet {
                cell,
                scale: *scale,
                features,
                topology: &whole.topology,
            })
            .collect();
        // A picture with no time of its own is of now, and its day is the local one where the
        // chart is (SPEC-0297).
        let at = at.unwrap_or_else(crate::inputs::computer_clock);
        let (zones, _) = Zones::load(&self.data);
        let middle = middle(
            request.area.as_ref(),
            cells.iter().flat_map(|(_, _, whole)| &whole.features),
        );
        let clock = |time| local_millis(&zones.file(), middle, time);
        let local = Some(clock(at));
        let now = crate::inputs::computer_clock();
        let other_day = other_day(clock(at), until.map(clock), clock(now));
        // The portrayal has no zone rules: it is given the instants.
        let mut request = request.clone();
        // A range with no start of its own starts now.
        request.at = Some(When::Utc(at));
        request.until = until.map(When::Utc);
        let request = &request;
        let Some(time) = currents_at else {
            let mut picture = chart::portray::draw_cells(&sheets, request, local, None)?;
            picture.other_day = other_day;
            return Ok(picture);
        };
        let store = database::forecast::Forecasts::open(&self.data)
            .map_err(|error| ChartPictureError::Forecast(error.to_string()))?;
        let issued = RefCell::new(BTreeSet::new());
        let flow = |at: &[Position]| {
            let times: Vec<_> = at.iter().map(|&at| (at, time)).collect();
            let samples = store
                .sample(&times, crate::inputs::computer_clock())
                .map_err(|error| error.to_string())?;
            Ok(samples
                .iter()
                .map(|samples| {
                    let (arrow, run) = stream(samples)?;
                    issued.borrow_mut().insert(run);
                    Some(arrow)
                })
                .collect())
        };
        let mut picture = chart::portray::draw_cells(&sheets, request, local, Some(&flow))?;
        picture.issued = issued.into_inner().into_iter().collect();
        picture.other_day = other_day;
        Ok(picture)
    }
}

impl ChartMeshes for Charts {
    fn chart_mesh(&self, request: &ChartPictureRequest) -> Result<ChartMesh, ChartPictureError> {
        let [name] = request.cells.as_slice() else {
            return Err(ChartPictureError::Size);
        };
        let failed = |error| ChartPictureError::Store(told(error));
        let whole = self
            .store
            .whole_cell(name)
            .map_err(failed)?
            .ok_or_else(|| ChartPictureError::UnknownCell(name.clone()))?;
        let tiles = self.store.vector_tiles(name).map_err(failed)?;
        let at = match request.at.as_ref() {
            Some(when) => crate::local_time::resolver(&self.data)("at", when.clone())
                .map_err(ChartPictureError::Time)?,
            None => crate::inputs::computer_clock(),
        };
        let features = stored(&whole.features);
        let sheet = Sheet {
            cell: name,
            scale: None,
            features: &features,
            topology: &whole.topology,
        };
        chart::portray::mesh_cell(&sheet, &tiles, request, Some(at))
    }
}

impl ChartRead for Charts {
    fn chart_file(&self, cell: &str, name: &str) -> Result<Option<Vec<u8>>, ChartQueryError> {
        self.store.file(cell, name).map_err(told)
    }

    fn installed(&self) -> Result<Vec<ChartCell>, ChartQueryError> {
        self.store.cells().map_err(told)
    }

    fn catalogue(&self, area: Option<&Area>) -> Result<Option<ChartCatalogue>, ChartQueryError> {
        if area.is_some_and(|area| !chart::catalogue::is_area(area)) {
            return Err(ChartQueryError::BadRequest);
        }
        let unreadable = ChartQueryError::Unreadable;
        let Some(mut held) = crate::jobs::selection::held(&self.data).map_err(unreadable)? else {
            return Ok(None);
        };
        crate::jobs::selection::mark(&mut held, &self.installed()?);
        if let Some(area) = area {
            held.cells
                .retain(|cell| chart::catalogue::meets(&cell.coverage, area));
        }
        Ok(Some(held))
    }

    fn rasters(&self) -> Result<Vec<RasterChart>, ChartQueryError> {
        self.store.rasters().map_err(told)
    }

    fn raster_tile(
        &self,
        number: &str,
        zoom: u8,
        x: u32,
        y: u32,
    ) -> Result<Option<Vec<u8>>, ChartQueryError> {
        self.store.raster_tile(number, zoom, x, y).map_err(told)
    }

    fn features(
        &self,
        area: &Area,
        classes: Option<&[ChartClass]>,
    ) -> Result<ChartFeatures, ChartQueryError> {
        let (found, cells) = self
            .store
            .read(area, classes, &AREA_CLASSES, MAX_CHART_FEATURES)
            .map_err(told)?;
        Ok(area_answer(area, &stored(&found), &cells, classes))
    }

    fn depth(&self, position: Position, within: Distance) -> Result<DepthAnswer, ChartQueryError> {
        if !(0.0..=MAX_DEPTH_RADIUS_METRES).contains(&within.metres()) {
            return Err(ChartQueryError::BadRequest);
        }
        let area = search_box(position, within.metres());
        let (found, cells) = self
            .store
            .read(&area, Some(&DEPTH_CLASSES), &[], usize::MAX)
            .map_err(told)?;
        Ok(depth(position, within, &stored(&found), &cells))
    }

    fn plan_route(
        &self,
        problem: &RoutingProblem,
        stop: &Stop,
    ) -> Result<RouteAnswer, ChartQueryError> {
        let began = Instant::now();
        let profile = routing_profiles::resolve(&self.data, problem.profile.as_deref())
            .map_err(ChartQueryError::Profile)?;
        let boat = self.boat(problem.boat.as_ref())?;
        let timing = problem
            .timing
            .clone()
            .try_map(crate::local_time::resolver(&self.data))
            .map_err(ChartQueryError::Time)?;
        let wanted = route::router::Problem {
            channel_preference: profile.settings.channel_preference,
            start: problem.start,
            goal: problem.goal,
            day: route::profile::limits(&boat, &profile.settings),
            night: route::profile::limits(&boat, &profile.night),
            night_begins: profile.night_begins,
            minimum: profile.minimum,
            close: profile.close_quarters,
            timing,
        };
        // A value that is no time is one that the profile did not allow.
        let most = Duration::try_from_secs_f64(profile.solve_time_limit).unwrap_or(Duration::ZERO);
        let halted = || {
            if stop.stopped() {
                Some(Halt::Stopped)
            } else {
                (began.elapsed() >= most).then_some(Halt::OutOfTime)
            }
        };
        let solve = |wanted: &route::router::Problem| {
            self.solved(wanted, problem, &boat, &profile, &timing, &halted)
        };
        let first = solve(&wanted)?;
        // The search sees charted depths. Where the water found leaves the route too shallow,
        // it is searched again for a boat that much deeper (SPEC-0346).
        for deeper in low_water(&first) {
            let mut wanted = wanted;
            wanted.day.draft += deeper;
            wanted.night.draft += deeper;
            let again = solve(&wanted)?;
            if keeps_the_water(&again, &first) {
                return Ok(again);
            }
        }
        // None that keeps the water: the first stands, and says where it is too shallow.
        Ok(first)
    }

    fn check_route(
        &self,
        points: &[CheckPoint],
        boat: Option<&BoatDimensions>,
        profile: Option<&str>,
        timing: &RouteTiming<When>,
    ) -> Result<CheckedRoute, ChartQueryError> {
        let timing = timing
            .clone()
            .try_map(crate::local_time::resolver(&self.data))
            .map_err(ChartQueryError::Time)?;
        let profile =
            routing_profiles::resolve(&self.data, profile).map_err(ChartQueryError::Profile)?;
        let boat = self.boat(boat)?;
        let margins = route::sets::Margined {
            day: route::profile::limits(&boat, &profile.settings),
            night: route::profile::limits(&boat, &profile.night),
            night_begins: profile.night_begins,
            minimum: profile.minimum,
            close: profile.close_quarters,
        };
        let sea = sea::Sea::open(&self.data)?;
        let tides = sea.as_ref().map(|sea| sea as &dyn Tides);
        let judged = route::sets::judge_with_tides(points, &margins, &timing, self, tides)?;
        if let Some(sea) = &sea {
            sea.whole()?;
        }
        Ok(CheckedRoute {
            profile,
            legs: judged.legs,
            check: judged.check,
            warnings: judged.warnings,
            water: judged.water,
        })
    }

    fn simplify_checked(
        &self,
        saved: &Saved<Route>,
        request: &Simplify,
        boat: Option<&BoatDimensions>,
        profile: Option<&str>,
        stop: &Stop,
    ) -> Result<Simplified, CheckedSimplifyError> {
        let profile = profile.or(saved.data.profile.as_deref());
        let profile = routing_profiles::resolve(&self.data, profile)
            .map_err(|why| CheckedSimplifyError::Chart(ChartQueryError::Profile(why)))?;
        let boat = self.boat(boat).map_err(CheckedSimplifyError::Chart)?;
        let limits = route::profile::limits(&boat, &profile.night);
        let sea = sea::Sea::open(&self.data).map_err(CheckedSimplifyError::Chart)?;
        let tides = sea.as_ref().map(|sea| sea as &dyn Tides);
        let simplified = route::library::simplified_checked(saved, request, &mut |replaced| {
            if stop.stopped() {
                return Err(ChartQueryError::Stopped);
            }
            let points: Vec<CheckPoint> = replaced
                .iter()
                .map(|point| CheckPoint {
                    position: point.position,
                    method: point.leg.method,
                    set: None,
                })
                .collect();
            route::check::may_replace(&points, &limits, self, tides)
        })?;
        if let Some(sea) = &sea {
            sea.whole().map_err(CheckedSimplifyError::Chart)?;
        }
        Ok(simplified)
    }
}

impl ProfileRead for Charts {
    fn routing_profiles(&self) -> Result<Vec<ProfileEntry>, String> {
        routing_profiles::list(&self.data)
    }
}
