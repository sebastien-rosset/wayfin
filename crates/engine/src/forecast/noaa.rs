//! NOAA's current forecasts (SPEC-0281): of each model that may cover an area, what its latest
//! complete run has there, from NOAA's public bucket of S-111 files.

use std::time::Duration;

use engine_api::{
    Area, CurrentModelDownload, CurrentsDownloaded, ForecastError, utc_millis, utc_text,
};
use ingest::noaa_s111::{self, Tile};
use s100_grid::Grid;

use super::Forecasts;
use super::line::Line;
use super::nomads::{Source, area_problem, reaches};
use crate::download::{self, Failed};

#[cfg(test)]
mod tests;

/// A model whose currents NOAA publishes.
#[derive(Debug)]
pub(crate) struct Model {
    /// NOAA's short name, as in the addresses.
    pub name: &'static str,
    /// The box its points lie in.
    pub area: Area,
    /// It publishes no exchange catalogue: its one file of the whole model is fetched.
    pub whole: bool,
    /// About how many bytes a square degree of it is, and the most a run is.
    pub per_degree: u64,
    pub most: u64,
}

const MB: u64 = 1_000_000;
/// A square degree of the models of bays, coasts and lakes, and of the ocean models.
const FINE: u64 = 7 * MB;
const COARSE: u64 = 20_000;

const fn model(
    name: &'static str,
    [south, west, north, east]: [f64; 4],
    per_degree: u64,
    most: u64,
) -> Model {
    Model {
        name,
        area: Area {
            south,
            north,
            west,
            east,
        },
        whole: false,
        per_degree,
        most,
    }
}

/// The boxes of the tiles of the runs of 2026-12-31, rounded outwards by a little.
pub(crate) const MODELS: &[Model] = &[
    model("cbofs", [35.9, -77.5, 39.7, -74.6], FINE, 25 * MB),
    model("dbofs", [37.7, -75.7, 40.3, -73.7], FINE, 11 * MB),
    model("gomofs", [40.7, -72.1, 45.1, -66.8], FINE, 13 * MB),
    model("leofs", [41.3, -83.8, 43.0, -78.5], FINE, 40 * MB),
    Model {
        whole: true,
        ..model("lmhofs", [41.6, -88.1, 46.4, -79.7], FINE, 125 * MB)
    },
    model("loofs", [43.1, -79.3, 44.5, -75.8], FINE, 28 * MB),
    model("lsofs", [46.1, -92.2, 48.7, -84.2], FINE, 121 * MB),
    Model {
        whole: true,
        ..model("ngofs2", [21.8, -97.9, 30.8, -85.7], FINE, 35 * MB)
    },
    model("nyofs", [40.1, -74.5, 41.2, -73.7], FINE, 3 * MB),
    model("rtofs_east", [19.1, -100.9, 43.3, -62.3], COARSE, 6 * MB),
    model("rtofs_west", [14.3, -163.3, 76.9, -71.9], COARSE, 8 * MB),
    model("sfbofs", [37.1, -123.4, 38.5, -121.4], FINE, 8 * MB),
    model("tbofs", [26.9, -83.5, 28.3, -82.1], FINE, 6 * MB),
    model("wcofs", [28.7, -153.7, 57.7, -115.1], COARSE, 9 * MB),
];

/// The largest tile taken, and the largest file of a whole model, with the time it may take.
const MOST_TILE: u64 = 20 * MB;
const MOST_WHOLE: u64 = 256 << 20;
const WHOLE_WITHIN: Duration = Duration::from_secs(30 * 60);
/// The days whose runs are looked at, today and those before.
const DAYS: i64 = 3;
const DAY_MS: i64 = 24 * 3_600_000;

/// Why an area cannot be asked for.
pub(crate) fn checked(area: Area, models: &[Model]) -> Result<(), &'static str> {
    if let Some(why) = area_problem(area) {
        Err(why)
    } else if models.iter().any(|model| reaches(area, model.area)) {
        Ok(())
    } else {
        Err("no NOAA current model covers the area")
    }
}

/// About how many bytes the currents of an area are (SPEC-0280).
pub(crate) fn estimate(area: Area) -> u64 {
    // An area across 180 degrees is two.
    let parts = if area.west > area.east {
        [(area.west, 180.0), (-180.0, area.east)]
    } else {
        [(area.west, area.east), (0.0, 0.0)]
    };
    let shared = |low: f64, high: f64, from: f64, to: f64| (high.min(to) - low.max(from)).max(0.0);
    MODELS
        .iter()
        .filter(|model| reaches(area, model.area))
        .map(|model| {
            if model.whole {
                return model.most;
            }
            let of = model.area;
            let degrees: f64 = parts
                .iter()
                .map(|&(west, east)| {
                    shared(area.south, area.north, of.south, of.north)
                        * shared(west, east, of.west, of.east)
                })
                .sum();
            // Not more than the globe in square degrees, so the cast is safe.
            #[allow(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                clippy::cast_precision_loss
            )]
            let bytes = (degrees.clamp(0.0, 65_000.0) * model.per_degree as f64) as u64;
            bytes.min(model.most)
        })
        .sum()
}

/// Whether an area has a part in common with a file's grid.
pub(super) fn reaches_grid(area: Area, grid: Grid) -> bool {
    // A grid has far fewer points along a side than 2^32.
    #[allow(clippy::cast_precision_loss)]
    let (height, width) = (
        grid.latitude_step * grid.rows.saturating_sub(1) as f64,
        grid.longitude_step * grid.columns.saturating_sub(1) as f64,
    );
    reaches(
        area,
        Area {
            south: grid.south,
            north: grid.south + height,
            west: grid.west,
            east: grid.west + width,
        },
    )
}

/// A run that is all there.
enum Run {
    Tiles(String, Vec<Tile>),
    /// The address of the whole model's file, and it, unless what it gives is kept.
    Whole(String, Option<Vec<u8>>),
}

pub(super) fn download(
    forecasts: &mut Forecasts,
    source: &Source,
    area: Area,
    progress: &mut dyn FnMut(usize, usize) -> bool,
) -> Result<CurrentsDownloaded, ForecastError> {
    checked(area, source.current_models)
        .map_err(|why| ForecastError::BadRequest(why.to_owned()))?;
    let models: Vec<&Model> = source
        .current_models
        .iter()
        .filter(|model| reaches(area, model.area))
        .collect();
    let mut line = Line::new(
        download::agent(source.https_only),
        source.pause,
        models.len(),
        progress,
    );
    let mut report = Vec::new();
    for model in models {
        if line.stopped {
            break;
        }
        let mut got = CurrentModelDownload {
            model: model.name.to_owned(),
            run: None,
            files: 0,
            held: 0,
            bytes: 0,
            failed: None,
        };
        line.answer_begins();
        match latest(forecasts, source, &mut line, model, area) {
            Ok(Some((time, run))) => {
                got.run = Some(time);
                fetch(forecasts, &mut line, &mut got, run, area);
            }
            Ok(None) => got.failed = Some(format!("no run in the last {DAYS} days")),
            Err(Failed::Stopped) => {}
            Err(why) => got.failed = Some(why.to_string()),
        }
        report.push(got);
        if !line.stopped {
            line.told(1);
        }
    }
    Ok(CurrentsDownloaded {
        models: report,
        stopped: line.stopped,
    })
}

/// Where the answer for an area from a whole model's file is remembered.
fn asked_of_whole(address: &str, area: Area) -> String {
    format!(
        "{address} {} {} {} {}",
        area.south, area.west, area.north, area.east
    )
}

/// The newest run of a model that is all there, with its time.
fn latest(
    forecasts: &Forecasts,
    source: &Source,
    line: &mut Line<'_>,
    model: &Model,
    area: Area,
) -> Result<Option<(i64, Run)>, Failed> {
    let now = (source.now)();
    let base = &source.currents;
    for back in 0..DAYS {
        // The day, as `2026-12-31`.
        let date: String = utc_text(now - back * DAY_MS).chars().take(10).collect();
        let day = format!(
            "ed1.0.1/model_forecast_guidance/{}/{}/",
            model.name,
            date.replace('-', "/")
        );
        let listing = line.get(
            &format!("{base}/?list-type=2&delimiter=/&prefix={day}"),
            noaa_s111::MOST_BYTES as u64,
        )?;
        let hours = noaa_s111::hours(&listing)
            .map_err(|why| Failed::Unusable(format!("the listing of the runs: {why:?}")))?;
        for hour in hours.into_iter().rev() {
            let Some(time) = utc_millis(&format!("{date}T{hour:02}:00:00Z")) else {
                continue;
            };
            let folder = format!("{base}/{day}{hour:02}/dcf2");
            let found = if model.whole {
                let address = format!(
                    "{folder}/regional/111US00_{}_{}T{hour:02}Z.h5",
                    model.name.to_uppercase(),
                    date.replace('-', "")
                );
                if forecasts.holds(&asked_of_whole(&address, area)) {
                    Ok(Run::Whole(address, None))
                } else {
                    line.get_large(&address, MOST_WHOLE, WHOLE_WITHIN)
                        .map(|file| Run::Whole(address, Some(file)))
                }
            } else {
                let address = format!("{folder}/tiles/CATALOG.XML");
                let catalogue = line.get(&address, noaa_s111::MOST_BYTES as u64);
                match catalogue {
                    Ok(bytes) => noaa_s111::catalogue(&bytes)
                        .map(|tiles| Run::Tiles(format!("{folder}/tiles"), tiles))
                        .map_err(|why| {
                            Failed::Unusable(format!("the exchange catalogue: {why:?}"))
                        }),
                    Err(why) => Err(why),
                }
            };
            match found {
                Ok(run) => return Ok(Some((time, run))),
                // Still being published: the one before.
                Err(Failed::Status(404)) => {}
                Err(why) => return Err(why),
            }
        }
    }
    Ok(None)
}

/// Fetches and imports what a run has for the area.
fn fetch(
    forecasts: &mut Forecasts,
    line: &mut Line<'_>,
    got: &mut CurrentModelDownload,
    run: Run,
    area: Area,
) {
    match run {
        Run::Whole(_, None) => got.held += 1,
        Run::Whole(address, Some(file)) => {
            got.bytes += file.len() as u64;
            let asked = asked_of_whole(&address, area);
            match forecasts.keep_currents(&file, Some(area), &asked) {
                Ok(()) => got.files += 1,
                Err(why) => got.failed = Some(why.to_string()),
            }
        }
        Run::Tiles(folder, tiles) => {
            let touching: Vec<Tile> = tiles
                .into_iter()
                .filter(|tile| {
                    reaches(
                        area,
                        Area {
                            south: tile.south,
                            north: tile.north,
                            west: tile.west,
                            east: tile.east,
                        },
                    )
                })
                .collect();
            line.total += touching.len();
            for tile in touching {
                let address = format!("{folder}/{}", tile.name);
                if forecasts.holds(&address) {
                    got.held += 1;
                } else {
                    line.answer_begins();
                    let kept = match line.get(&address, MOST_TILE) {
                        Ok(file) => {
                            got.bytes += file.len() as u64;
                            forecasts.keep_currents(&file, None, &address)
                        }
                        Err(Failed::Stopped) => return,
                        Err(why) => Err(ForecastError::Failed(why.to_string())),
                    };
                    match kept {
                        Ok(()) => got.files += 1,
                        Err(why) => {
                            got.failed
                                .get_or_insert_with(|| format!("{}: {why}", tile.name));
                        }
                    }
                }
                line.told(1);
                if line.stopped {
                    return;
                }
            }
        }
    }
}
