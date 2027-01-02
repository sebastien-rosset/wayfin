//! The forecast store of a data directory (SPEC-0220): datasets, their fields and the chunks of
//! values.

use std::collections::HashMap;
use std::path::Path;

use engine_api::{
    Area, CurrentDepth, DatasetId, DatasetSummary, ForecastError, ForecastSample, Imported,
    Measure, ModelRun, Position, Source, WaterProduct, WaterRun,
};
use envstore::chunk::{Chunk, TILE};
use envstore::grid::Grid;
use envstore::sample::{self, Component, Step, Values};
use rusqlite::{Connection, OptionalExtension, Row, params};

use crate::store::{self, Store, Unusable};

/// The store's file in the data directory.
pub const FILE: &str = "forecasts.sqlite";

pub use envstore::field::Field;

const STORE: Store = Store {
    file: FILE,
    backup: "forecasts.backup.sqlite",
    version: 4,
    shrinks: true,
    // It holds gigabytes, and is opened for each question.
    checked: false,
    // An import is one change however long it takes (SPEC-0220, criterion 9): 57 global fields
    // took about 10 s, and a full run has several times as many.
    waits: std::time::Duration::from_secs(300),
    schema: "
        CREATE TABLE meta (changes INTEGER NOT NULL);
        INSERT INTO meta VALUES (0);
        CREATE TABLE dataset (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            centre INTEGER NOT NULL,
            process INTEGER NOT NULL,
            run INTEGER NOT NULL,
            member INTEGER NOT NULL,
            -- 0 for a model; 1 currents and 2 water levels, which have no centre or process.
            product INTEGER NOT NULL,
            area TEXT NOT NULL,
            depth REAL NOT NULL,
            qualifier INTEGER NOT NULL,
            -- The earliest issue time of its files; run is a water run's first time step.
            issued INTEGER NOT NULL,
            UNIQUE (centre, process, run, member, product, area, depth, qualifier));
        CREATE TABLE field (
            id INTEGER PRIMARY KEY,
            dataset INTEGER NOT NULL REFERENCES dataset ON DELETE CASCADE,
            component INTEGER NOT NULL,
            valid INTEGER NOT NULL,
            interval_start INTEGER NOT NULL,
            south REAL NOT NULL,
            west REAL NOT NULL,
            latitude_step REAL NOT NULL,
            longitude_step REAL NOT NULL,
            grid_rows INTEGER NOT NULL,
            grid_columns INTEGER NOT NULL,
            UNIQUE (dataset, component, valid, interval_start, south, west,
                latitude_step, longitude_step, grid_rows, grid_columns));
        CREATE TABLE tile (
            field INTEGER NOT NULL REFERENCES field ON DELETE CASCADE,
            tile_row INTEGER NOT NULL,
            tile_column INTEGER NOT NULL,
            zero REAL NOT NULL,
            step REAL NOT NULL,
            codes BLOB NOT NULL,
            PRIMARY KEY (field, tile_row, tile_column));
        CREATE TABLE answer (
            asked TEXT NOT NULL,
            dataset INTEGER NOT NULL REFERENCES dataset ON DELETE CASCADE,
            PRIMARY KEY (asked, dataset));
    ",
};

/// The measures that are not wind; component `n + 2` of a row is the `n`th.
const SCALARS: [Measure; 16] = [
    Measure::Gust,
    Measure::Pressure,
    Measure::WaveHeight,
    Measure::PrimaryWaveDirection,
    Measure::MeanWaveDirection,
    Measure::PrimaryWavePeriod,
    Measure::MeanWavePeriod,
    Measure::PeakWavePeriod,
    Measure::WaterLevel,
    Measure::CloudCover,
    Measure::Precipitation,
    Measure::LowCloud,
    Measure::MiddleCloud,
    Measure::HighCloud,
    Measure::PrecipitationType,
    Measure::Visibility,
];
/// The codes of the current's components, clear of those [`SCALARS`] grows into.
const CURRENT_EAST: i64 = 100;
const CURRENT_NORTH: i64 = 101;
const PRECIPITATION_TOTAL: i64 = 102;
const RAIN_FLAG: i64 = 103;
const FREEZING_RAIN_FLAG: i64 = 104;
const ICE_PELLETS_FLAG: i64 = 105;
const SNOW_FLAG: i64 = 106;
/// What the store writes for a model's forecast, for currents and for water levels.
const MODEL_PRODUCT: i64 = 0;
const CURRENTS: i64 = 1;
const LEVELS: i64 = 2;
/// The kinds of depth, by their S-100 codes less one.
const DEPTHS: [CurrentDepth; 4] = [
    CurrentDepth::LayerAverage,
    CurrentDepth::BelowSurface,
    CurrentDepth::BelowDatum,
    CurrentDepth::AboveBottom,
];
/// What the store writes for a forecast of no ensemble and for a value at one time.
const NO_MEMBER: i64 = -1;
const NO_INTERVAL: i64 = i64::MIN;
/// The tiles kept while sampling: 32 MiB of them.
const CACHED: usize = 4096;

struct Failure(ForecastError);

impl From<rusqlite::Error> for Failure {
    fn from(error: rusqlite::Error) -> Self {
        Self::from(Unusable::from(error))
    }
}

impl From<Unusable> for Failure {
    fn from(error: Unusable) -> Self {
        Self(match error {
            Unusable::Unreadable(why) => ForecastError::Unreadable(why),
            Unusable::Busy(why) | Unusable::Failed(why) => ForecastError::Failed(why),
        })
    }
}

fn damaged(what: &str) -> Failure {
    Failure(ForecastError::Unreadable(format!("a damaged {what}")))
}

fn code(component: Component) -> Result<i64, Failure> {
    let found = match component {
        Component::WindEastward => Some(0),
        Component::WindNorthward => Some(1),
        Component::CurrentEastward => return Ok(CURRENT_EAST),
        Component::CurrentNorthward => return Ok(CURRENT_NORTH),
        Component::PrecipitationTotal => return Ok(PRECIPITATION_TOTAL),
        Component::RainFlag => return Ok(RAIN_FLAG),
        Component::FreezingRainFlag => return Ok(FREEZING_RAIN_FLAG),
        Component::IcePelletsFlag => return Ok(ICE_PELLETS_FLAG),
        Component::SnowFlag => return Ok(SNOW_FLAG),
        Component::Scalar(measure) => SCALARS.iter().position(|&m| m == measure).map(|n| n + 2),
    };
    found
        .and_then(|n| i64::try_from(n).ok())
        .ok_or_else(|| damaged("component"))
}

fn component(code: i64) -> Result<Component, Failure> {
    Ok(match code {
        0 => Component::WindEastward,
        1 => Component::WindNorthward,
        CURRENT_EAST => Component::CurrentEastward,
        CURRENT_NORTH => Component::CurrentNorthward,
        PRECIPITATION_TOTAL => Component::PrecipitationTotal,
        RAIN_FLAG => Component::RainFlag,
        FREEZING_RAIN_FLAG => Component::FreezingRainFlag,
        ICE_PELLETS_FLAG => Component::IcePelletsFlag,
        SNOW_FLAG => Component::SnowFlag,
        n => Component::Scalar(
            usize::try_from(n - 2)
                .ok()
                .and_then(|n| SCALARS.get(n).copied())
                .ok_or_else(|| damaged("component"))?,
        ),
    })
}

fn number(value: i64) -> Result<usize, Failure> {
    usize::try_from(value).map_err(|_| damaged("count"))
}

fn whole(value: usize) -> Result<i64, Failure> {
    i64::try_from(value).map_err(|_| damaged("count"))
}

/// The tiles of a field: where each is, and its values packed.
fn tiles(field: &Field) -> Vec<(usize, usize, Chunk)> {
    let Grid { rows, columns, .. } = field.grid;
    let mut tiles = Vec::new();
    for top in (0..rows).step_by(TILE) {
        for left in (0..columns).step_by(TILE) {
            let width = TILE.min(columns - left);
            let values: Vec<Option<f32>> = (top..rows.min(top + TILE))
                .flat_map(|row| {
                    let start = row * columns + left;
                    field.values[start..start + width].iter().copied()
                })
                .collect();
            tiles.push((top / TILE, left / TILE, Chunk::pack(&values)));
        }
    }
    tiles
}

/// The columns that make a dataset.
struct Key<'a> {
    centre: u16,
    process: u8,
    run: i64,
    member: i64,
    product: i64,
    area: &'a str,
    depth: f64,
    qualifier: i64,
}

impl<'a> Key<'a> {
    fn of(source: &'a Source) -> Self {
        match source {
            Source::Model(model) => Self {
                centre: model.centre,
                process: model.process,
                run: model.run,
                member: model.member.map_or(NO_MEMBER, i64::from),
                product: MODEL_PRODUCT,
                area: "",
                depth: 0.0,
                qualifier: 0,
            },
            Source::Water(water) => {
                let (product, depth, qualifier) = match water.product {
                    WaterProduct::Current { depth, kind } => {
                        let kind = match kind {
                            CurrentDepth::LayerAverage => 0,
                            CurrentDepth::BelowSurface => 1,
                            CurrentDepth::BelowDatum => 2,
                            CurrentDepth::AboveBottom => 3,
                        };
                        (CURRENTS, depth, kind)
                    }
                    // The datum's code, and whose code it is in the lowest bit.
                    WaterProduct::Level { datum, epsg } => {
                        (LEVELS, 0.0, i64::from(datum) * 2 + i64::from(epsg))
                    }
                };
                Self {
                    centre: 0,
                    process: 0,
                    run: water.start,
                    member: NO_MEMBER,
                    product,
                    area: &water.area,
                    depth,
                    qualifier,
                }
            }
        }
    }
}

/// The source a row of the dataset table stands for, from its second column on.
fn source(row: &Row<'_>) -> Result<Source, Failure> {
    let run = row.get(3)?;
    let qualifier: i64 = row.get(8)?;
    let product = match row.get::<_, i64>(5)? {
        MODEL_PRODUCT => {
            let member: i64 = row.get(4)?;
            return Ok(Source::Model(ModelRun {
                centre: row.get(1)?,
                process: row.get(2)?,
                run,
                member: u8::try_from(member).ok(),
            }));
        }
        CURRENTS => WaterProduct::Current {
            depth: Some(row.get::<_, f64>(7)?)
                .filter(|depth| depth.is_finite() && *depth >= 0.0)
                .ok_or_else(|| damaged("depth"))?,
            kind: usize::try_from(qualifier)
                .ok()
                .and_then(|n| DEPTHS.get(n).copied())
                .ok_or_else(|| damaged("depth"))?,
        },
        LEVELS => WaterProduct::Level {
            // Halved only when not negative: -1 would halve to a datum.
            datum: u64::try_from(qualifier)
                .ok()
                .and_then(|q| u16::try_from(q / 2).ok())
                .ok_or_else(|| damaged("datum"))?,
            epsg: qualifier % 2 == 1,
        },
        _ => return Err(damaged("product")),
    };
    Ok(Source::Water(WaterRun {
        product,
        area: row.get(6)?,
        start: run,
        issued: row.get(9)?,
    }))
}

/// The dataset of a source, made when it is not there.
fn dataset(connection: &Connection, source: &Source) -> Result<i64, Failure> {
    let of = Key::of(source);
    let key = params![
        of.centre,
        of.process,
        of.run,
        of.member,
        of.product,
        of.area,
        of.depth,
        of.qualifier
    ];
    let found = connection
        .query_row(
            "SELECT id FROM dataset
             WHERE centre = ?1 AND process = ?2 AND run = ?3 AND member = ?4
                 AND product = ?5 AND area = ?6 AND depth = ?7 AND qualifier = ?8",
            key,
            |row| row.get(0),
        )
        .optional()?;
    let issued = match source {
        Source::Water(water) => water.issued,
        Source::Model(model) => model.run,
    };
    if let Some(id) = found {
        connection.execute(
            "UPDATE dataset SET issued = ?2 WHERE id = ?1 AND issued > ?2",
            params![id, issued],
        )?;
        return Ok(id);
    }
    // Only now: an insert that is ignored would still use up an id.
    connection.execute(
        "INSERT INTO dataset (centre, process, run, member, product, area, depth, qualifier,
             issued)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            of.centre,
            of.process,
            of.run,
            of.member,
            of.product,
            of.area,
            of.depth,
            of.qualifier,
            issued
        ],
    )?;
    Ok(connection.last_insert_rowid())
}

/// The fields kept of one step, on whatever grid.
fn kept(
    connection: &Connection,
    dataset: i64,
    component: i64,
    valid: i64,
    start: i64,
) -> Result<Vec<(i64, Grid)>, Failure> {
    let mut query = connection.prepare(
        "SELECT id FROM field
         WHERE dataset = ?1 AND component = ?2 AND valid = ?3 AND interval_start = ?4",
    )?;
    let ids = query
        .query_map(params![dataset, component, valid, start], |row| row.get(0))?
        .collect::<Result<Vec<i64>, _>>()?;
    ids.into_iter()
        .map(|id| Ok((id, stored_grid(connection, id)?)))
        .collect()
}

/// Whether the stored field has these tiles.
fn same(
    connection: &Connection,
    id: i64,
    tiles: &[(usize, usize, Chunk)],
) -> Result<bool, Failure> {
    let mut query = connection.prepare(
        "SELECT zero, step, codes FROM tile WHERE field = ?1 AND tile_row = ?2 AND tile_column = ?3",
    )?;
    for (row, column, chunk) in tiles {
        let kept = query
            .query_row(params![id, whole(*row)?, whole(*column)?], |found| {
                Ok(Chunk {
                    offset: found.get(0)?,
                    scale: found.get(1)?,
                    codes: found.get(2)?,
                })
            })
            .optional()?;
        if kept.as_ref() != Some(chunk) {
            return Ok(false);
        }
    }
    Ok(true)
}

/// The six columns of a grid, from `at` on.
fn grid_of(row: &Row<'_>, at: usize) -> Result<Grid, Failure> {
    Ok(Grid {
        south: row.get(at)?,
        west: row.get(at + 1)?,
        latitude_step: row.get(at + 2)?,
        longitude_step: row.get(at + 3)?,
        rows: number(row.get(at + 4)?)?,
        columns: number(row.get(at + 5)?)?,
    })
}

fn stored_grid(connection: &Connection, id: i64) -> Result<Grid, Failure> {
    let mut query = connection.prepare(
        "SELECT south, west, latitude_step, longitude_step, grid_rows, grid_columns
         FROM field WHERE id = ?1",
    )?;
    let mut rows = query.query([id])?;
    let row = rows.next()?.ok_or_else(|| damaged("field"))?;
    grid_of(row, 0)
}

enum Kept {
    Added,
    Replaced,
    Unchanged,
}

fn keep(connection: &Connection, dataset: i64, field: &Field) -> Result<Kept, Failure> {
    let Grid { rows, columns, .. } = field.grid;
    if rows.checked_mul(columns) != Some(field.values.len()) {
        return Err(Failure(ForecastError::Refused(
            "a field has another number of values than its grid".to_owned(),
        )));
    }
    let component = code(field.component)?;
    let start = field.interval_start.unwrap_or(NO_INTERVAL);
    let tiles = tiles(field);
    // Another area of the same step is kept beside it; a field on a grid that has all of an old
    // one takes its place.
    let mut replaced = false;
    for (id, grid) in kept(connection, dataset, component, field.valid, start)? {
        if grid == field.grid && same(connection, id, &tiles)? {
            return Ok(Kept::Unchanged);
        }
        if field.grid.covers(&grid) {
            connection.execute("DELETE FROM field WHERE id = ?1", [id])?;
            replaced = true;
        }
    }
    let grid = field.grid;
    connection.execute(
        "INSERT INTO field (dataset, component, valid, interval_start, south, west,
             latitude_step, longitude_step, grid_rows, grid_columns)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            dataset,
            component,
            field.valid,
            start,
            grid.south,
            grid.west,
            grid.latitude_step,
            grid.longitude_step,
            whole(rows)?,
            whole(columns)?
        ],
    )?;
    let id = connection.last_insert_rowid();
    let mut insert = connection.prepare(
        "INSERT INTO tile (field, tile_row, tile_column, zero, step, codes)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
    )?;
    for (row, column, chunk) in tiles {
        insert.execute(params![
            id,
            whole(row)?,
            whole(column)?,
            chunk.offset,
            chunk.scale,
            chunk.codes
        ])?;
    }
    Ok(if replaced {
        Kept::Replaced
    } else {
        Kept::Added
    })
}

/// A dataset and the steps of its fields.
struct Loaded {
    id: i64,
    source: Source,
    steps: Vec<Step>,
}

fn load(connection: &Connection) -> Result<Vec<Loaded>, Failure> {
    let mut datasets = Vec::new();
    let mut query = connection.prepare(
        "SELECT id, centre, process, run, member, product, area, depth, qualifier, issued
         FROM dataset ORDER BY id",
    )?;
    let mut rows = query.query([])?;
    while let Some(row) = rows.next()? {
        datasets.push(Loaded {
            id: row.get(0)?,
            source: source(row)?,
            steps: Vec::new(),
        });
    }
    let mut query = connection.prepare(
        "SELECT id, component, valid, interval_start, south, west, latitude_step,
             longitude_step, grid_rows, grid_columns
         FROM field WHERE dataset = ?1 ORDER BY id",
    )?;
    for loaded in &mut datasets {
        let mut rows = query.query([loaded.id])?;
        while let Some(row) = rows.next()? {
            let id: i64 = row.get(0)?;
            let start: i64 = row.get(3)?;
            loaded.steps.push(Step {
                field: u64::try_from(id).map_err(|_| damaged("field"))?,
                component: component(row.get(1)?)?,
                valid: row.get(2)?,
                interval_start: (start != NO_INTERVAL).then_some(start),
                grid: grid_of(row, 4)?,
            });
        }
    }
    Ok(datasets)
}

/// The values of the store, with the tiles last read at hand.
struct Cache<'a> {
    connection: &'a Connection,
    columns: HashMap<u64, usize>,
    tiles: HashMap<(u64, usize, usize), Chunk>,
}

impl Values for Cache<'_> {
    type Error = Failure;

    fn value(&mut self, field: u64, row: usize, column: usize) -> Result<Option<f64>, Failure> {
        let columns = *self.columns.get(&field).ok_or_else(|| damaged("field"))?;
        let (top, left) = (row / TILE, column / TILE);
        if !self.tiles.contains_key(&(field, top, left)) {
            let chunk = self
                .connection
                .prepare(
                    "SELECT zero, step, codes FROM tile
                     WHERE field = ?1 AND tile_row = ?2 AND tile_column = ?3",
                )?
                .query_row(
                    params![
                        i64::try_from(field).map_err(|_| damaged("field"))?,
                        whole(top)?,
                        whole(left)?
                    ],
                    |found| {
                        Ok(Chunk {
                            offset: found.get(0)?,
                            scale: found.get(1)?,
                            codes: found.get(2)?,
                        })
                    },
                )
                .optional()?
                .ok_or_else(|| damaged("tile"))?;
            if self.tiles.len() >= CACHED {
                self.tiles.clear();
            }
            self.tiles.insert((field, top, left), chunk);
        }
        let chunk = &self.tiles[&(field, top, left)];
        let width = TILE.min(columns.saturating_sub(left * TILE));
        let index = (row % TILE) * width + column % TILE;
        if index * 2 >= chunk.codes.len() {
            return Err(damaged("tile"));
        }
        Ok(chunk.value(index))
    }
}

/// The part of the world the grids span.
// A grid has far fewer points along a side than 2^52.
#[allow(clippy::cast_precision_loss)]
fn area(steps: &[Step]) -> Area {
    let (mut south, mut north) = (90.0_f64, -90.0_f64);
    // Longitudes are measured from the first grid's western column.
    let origin = steps.first().map_or(0.0, |step| step.grid.west);
    let (mut west, mut east) = (f64::INFINITY, f64::NEG_INFINITY);
    let mut global = false;
    for step in steps {
        let grid = step.grid;
        south = south.min(grid.south);
        north = north.max(grid.south + grid.rows.saturating_sub(1) as f64 * grid.latitude_step);
        let from = (grid.west - origin + 180.0).rem_euclid(360.0) - 180.0;
        west = west.min(from);
        east = east.max(from + grid.columns.saturating_sub(1) as f64 * grid.longitude_step);
        global |= grid.is_global();
    }
    let wrap = |longitude: f64| (longitude + 180.0).rem_euclid(360.0) - 180.0;
    let (west, east) = if global || east - west >= 360.0 {
        (-180.0, 180.0)
    } else {
        (wrap(origin + west), wrap(origin + east))
    };
    Area {
        south,
        north,
        west,
        east,
    }
}

fn summaries(connection: &Connection) -> Result<Vec<DatasetSummary>, Failure> {
    let mut bytes = connection.prepare(
        "SELECT COALESCE(SUM(length(codes)), 0) FROM tile JOIN field ON field.id = tile.field
         WHERE field.dataset = ?1",
    )?;
    load(connection)?
        .into_iter()
        .map(|loaded| {
            let mut measures: Vec<Measure> = loaded
                .steps
                .iter()
                .map(|step| match step.component {
                    Component::WindEastward | Component::WindNorthward => Measure::Wind,
                    Component::CurrentEastward | Component::CurrentNorthward => Measure::Current,
                    Component::PrecipitationTotal => Measure::Precipitation,
                    Component::RainFlag
                    | Component::FreezingRainFlag
                    | Component::IcePelletsFlag
                    | Component::SnowFlag => Measure::PrecipitationType,
                    Component::Scalar(measure) => measure,
                })
                .collect();
            measures.sort_unstable();
            measures.dedup();
            let valid = loaded.steps.iter().map(|step| step.valid);
            let size: i64 = bytes.query_row([loaded.id], |row| row.get(0))?;
            Ok(DatasetSummary {
                id: DatasetId(u64::try_from(loaded.id).map_err(|_| damaged("dataset"))?),
                source: loaded.source,
                measures,
                area: area(&loaded.steps),
                first: valid.clone().min().ok_or_else(|| damaged("dataset"))?,
                last: valid.max().ok_or_else(|| damaged("dataset"))?,
                bytes: u64::try_from(size).map_err(|_| damaged("size"))?,
            })
        })
        .collect()
}

/// An open forecast store.
#[derive(Debug)]
pub struct Forecasts {
    connection: Connection,
}

impl Forecasts {
    /// Opens the store of a data directory, making an empty one when there is none.
    ///
    /// # Errors
    ///
    /// When it cannot be read; it is left as it is.
    pub fn open(data: &Path) -> Result<Self, ForecastError> {
        store::open(data, &STORE)
            .map(|connection| Self { connection })
            .map_err(|error| Failure::from(error).0)
    }

    /// Keeps every field, or none when one of them is an error. `skipped` is left at 0.
    ///
    /// # Errors
    ///
    /// The first error of the fields, or when the store fails.
    pub fn add(
        &mut self,
        fields: impl Iterator<Item = Result<Field, ForecastError>>,
    ) -> Result<Imported, ForecastError> {
        self.add_answer(None, fields)
    }

    /// Whether what a download `asked` for is kept (SPEC-0265).
    ///
    /// # Errors
    ///
    /// When the store fails.
    pub fn has_answer(&self, asked: &str) -> Result<bool, ForecastError> {
        self.connection
            .query_row(
                "SELECT EXISTS (SELECT 1 FROM answer WHERE asked = ?1)",
                [asked],
                |row| row.get(0),
            )
            .map_err(|error| Failure::from(error).0)
    }

    /// [`Forecasts::add`], remembering in the same change that the fields answer what was `asked`.
    ///
    /// # Errors
    ///
    /// As [`Forecasts::add`].
    pub fn add_answer(
        &mut self,
        asked: Option<&str>,
        fields: impl Iterator<Item = Result<Field, ForecastError>>,
    ) -> Result<Imported, ForecastError> {
        store::change(&mut self.connection, |transaction| {
            let mut done = Imported::default();
            for field in fields {
                let field = field.map_err(Failure)?;
                let dataset = dataset(transaction, &field.source)?;
                let id = DatasetId(u64::try_from(dataset).map_err(|_| damaged("dataset"))?);
                if !done.datasets.contains(&id) {
                    done.datasets.push(id);
                }
                match keep(transaction, dataset, &field)? {
                    Kept::Added => done.added += 1,
                    Kept::Replaced => done.replaced += 1,
                    Kept::Unchanged => done.unchanged += 1,
                }
                if let Some(asked) = asked {
                    transaction.execute(
                        "INSERT OR IGNORE INTO answer VALUES (?1, ?2)",
                        params![asked, dataset],
                    )?;
                }
            }
            Ok(done)
        })
        .map_err(|failure: Failure| failure.0)
    }

    /// The datasets, in the order they were added.
    ///
    /// # Errors
    ///
    /// When the store fails.
    pub fn datasets(&self) -> Result<Vec<DatasetSummary>, ForecastError> {
        // One view of the store, whatever another process changes meanwhile.
        self.connection
            .unchecked_transaction()
            .map_err(Failure::from)
            .and_then(|view| summaries(&view))
            .map_err(|failure| failure.0)
    }

    /// What each dataset that covers the place says of each place and time, with the age at `now`.
    ///
    /// # Errors
    ///
    /// When the store fails.
    pub fn sample(
        &self,
        at: &[(Position, i64)],
        now: i64,
    ) -> Result<Vec<Vec<ForecastSample>>, ForecastError> {
        self.connection
            .unchecked_transaction()
            .map_err(Failure::from)
            .and_then(|view| sampled(&view, at, now))
            .map_err(|failure| failure.0)
    }

    /// Deletes a dataset and gives back its room.
    ///
    /// # Errors
    ///
    /// When there is none with this id, or the store fails.
    pub fn delete(&mut self, id: DatasetId) -> Result<(), ForecastError> {
        let key = i64::try_from(id.0).map_err(|_| ForecastError::NotFound(id))?;
        store::change(&mut self.connection, |transaction| {
            // An answer that had this dataset is no longer all kept, whatever else it had.
            transaction.execute(
                "DELETE FROM answer WHERE asked IN (SELECT asked FROM answer WHERE dataset = ?1)",
                [key],
            )?;
            match transaction.execute("DELETE FROM dataset WHERE id = ?1", [key])? {
                0 => Err(Failure(ForecastError::NotFound(id))),
                _ => Ok(()),
            }
        })
        .map_err(|failure: Failure| failure.0)?;
        // The dataset is gone; giving back its room can wait for the next deletion if it fails.
        let _ = self.vacuum();
        Ok(())
    }

    fn vacuum(&self) -> Result<(), rusqlite::Error> {
        // Each step of the statement frees one page.
        let mut vacuum = self.connection.prepare("PRAGMA incremental_vacuum")?;
        let mut pages = vacuum.query([])?;
        while pages.next()?.is_some() {}
        Ok(())
    }
}

fn sampled(
    connection: &Connection,
    at: &[(Position, i64)],
    now: i64,
) -> Result<Vec<Vec<ForecastSample>>, Failure> {
    let datasets = load(connection)?;
    let mut cache = Cache {
        connection,
        columns: datasets
            .iter()
            .flat_map(|loaded| &loaded.steps)
            .map(|step| (step.field, step.grid.columns))
            .collect(),
        tiles: HashMap::new(),
    };
    at.iter()
        .map(|&(position, time)| {
            let mut samples = Vec::new();
            for loaded in &datasets {
                let values = sample::sample(&loaded.steps, &mut cache, position, time)?;
                if !values.is_empty() {
                    samples.push(ForecastSample {
                        dataset: DatasetId(
                            u64::try_from(loaded.id).map_err(|_| damaged("dataset"))?,
                        ),
                        source: loaded.source.clone(),
                        age: now.saturating_sub(loaded.source.run()),
                        values,
                    });
                }
            }
            Ok(samples)
        })
        .collect()
}
