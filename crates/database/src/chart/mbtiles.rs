//! Adding the tiles of an MBTiles file to the chart store (SPEC-0238). Its tiles are Web Mercator
//! tiles already and are kept as they are (ADR-0049).

#[cfg(test)]
mod tests;

use std::f64::consts::PI;
use std::fmt;
use std::path::Path;

use engine_api::{Area, RasterChart};
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};

use super::{ChartError, Charts, delete_raster, insert_raster};
use crate::store;

/// The most tiles of a file.
const MAX_TILES: u64 = 2_000_000;
/// The most bytes of one tile.
const MAX_TILE: usize = 1 << 22;
/// The finest zoom a tile may be of.
const MAX_ZOOM: u8 = 22;
/// The most characters of a name.
const MAX_NAME: usize = 200;

/// Why an MBTiles file was not added. The store is as before.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MbtilesError {
    /// The file is not one that can be kept.
    Refused(String),
    /// The chart store cannot be used.
    Store(ChartError),
}

impl fmt::Display for MbtilesError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Refused(why) => f.write_str(why),
            Self::Store(why) => write!(f, "{why:?}"),
        }
    }
}

impl std::error::Error for MbtilesError {}

impl From<rusqlite::Error> for MbtilesError {
    fn from(error: rusqlite::Error) -> Self {
        Self::Store(error.into())
    }
}

/// A fault of the file that is read.
fn damaged(error: rusqlite::Error) -> MbtilesError {
    MbtilesError::Refused(format!("it cannot be read: {error}"))
}

fn refused(why: &str) -> MbtilesError {
    MbtilesError::Refused(why.to_owned())
}

fn is_picture(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\x89PNG\r\n\x1a\n")
        || bytes.starts_with(b"\xff\xd8\xff")
        || (bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP"))
}

fn metadata(source: &Connection, name: &str) -> Option<String> {
    // A file without the table or the row has no such value.
    source
        .query_row(
            "SELECT substr(value, 1, 1000) FROM metadata WHERE name = ?1",
            [name],
            |row| row.get(0),
        )
        .optional()
        .ok()
        .flatten()
}

/// `west,south,east,north`, when it is a part of the world.
fn bounds(text: &str) -> Option<Area> {
    let mut parts = text.split(',').map(|part| part.trim().parse::<f64>().ok());
    let mut next = || parts.next().flatten();
    let (west, south, east, north) = (next()?, next()?, next()?, next()?);
    let inside = -180.0 <= west && west < east && east <= 180.0;
    (inside && -90.0 <= south && south < north && north <= 90.0).then_some(Area {
        south,
        north,
        west,
        east,
    })
}

/// What the tiles of a zoom cover, from the first and last column and row from the north.
fn covered(zoom: u8, (west, east): (u32, u32), (north, south): (u32, u32)) -> Area {
    let across = f64::from(1_u32 << zoom);
    let longitude = |x: u32| f64::from(x) / across * 360.0 - 180.0;
    let latitude = |y: u32| {
        (PI * (1.0 - 2.0 * f64::from(y) / across))
            .sinh()
            .atan()
            .to_degrees()
    };
    Area {
        south: latitude(south + 1),
        north: latitude(north),
        west: longitude(west),
        east: longitude(east + 1),
    }
}

/// The zooms, and the columns and rows of the finest.
struct Spread {
    min_zoom: u8,
    max_zoom: u8,
    columns: (u32, u32),
    rows: (u32, u32),
}

impl Spread {
    fn add(spread: Option<Self>, zoom: u8, x: u32, y: u32) -> Self {
        let alone = Self {
            min_zoom: zoom,
            max_zoom: zoom,
            columns: (x, x),
            rows: (y, y),
        };
        let Some(old) = spread else {
            return alone;
        };
        let min_zoom = old.min_zoom.min(zoom);
        if zoom > old.max_zoom {
            Self { min_zoom, ..alone }
        } else if zoom < old.max_zoom {
            Self { min_zoom, ..old }
        } else {
            Self {
                min_zoom,
                max_zoom: zoom,
                columns: (old.columns.0.min(x), old.columns.1.max(x)),
                rows: (old.rows.0.min(y), old.rows.1.max(y)),
            }
        }
    }
}

impl Charts {
    /// Keeps the map of the MBTiles file in place of the raster chart of its number, which is the
    /// file's name without its ending.
    ///
    /// # Errors
    ///
    /// The file is refused or the store failed. Nothing is changed.
    pub fn add_mbtiles(&mut self, file: &Path) -> Result<RasterChart, MbtilesError> {
        let number: String = file
            .file_stem()
            .and_then(|stem| stem.to_str())
            .ok_or_else(|| refused("its name cannot be read"))?
            .chars()
            .take(MAX_NAME)
            .collect();
        let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let source = Connection::open_with_flags(file, flags).map_err(damaged)?;
        // The file's views and triggers are not to be trusted with functions of the program.
        source
            .execute_batch("PRAGMA trusted_schema = OFF")
            .map_err(damaged)?;
        let name = metadata(&source, "name")
            .map(|name| name.chars().take(MAX_NAME).collect::<String>())
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| number.clone());
        let given = metadata(&source, "bounds").and_then(|text| bounds(&text));

        let chart = store::change(&mut self.connection, |change| {
            delete_raster(change, &number).map_err(MbtilesError::Store)?;
            let mut insert = change.prepare("INSERT INTO tile VALUES (?1, ?2, ?3, ?4, ?5)")?;
            let mut read = source
                .prepare(
                    "SELECT zoom_level, tile_column, tile_row, \
                     CASE WHEN length(tile_data) <= ?1 THEN tile_data END FROM tiles",
                )
                .map_err(damaged)?;
            let mut rows = read.query([MAX_TILE as i64]).map_err(damaged)?;
            let mut spread = None;
            let mut count = 0_u64;
            while let Some(row) = rows.next().map_err(damaged)? {
                count += 1;
                if count > MAX_TILES {
                    return Err(refused("it has too many tiles"));
                }
                let zoom: u8 = row.get(0).map_err(damaged)?;
                let x: u32 = row.get(1).map_err(damaged)?;
                let from_south: u32 = row.get(2).map_err(damaged)?;
                if zoom > MAX_ZOOM || x >= 1 << zoom || from_south >= 1 << zoom {
                    return Err(refused("a tile is outside its zoom"));
                }
                let y = (1 << zoom) - 1 - from_south;
                let picture: Option<Vec<u8>> = row.get(3).map_err(damaged)?;
                let picture = picture.ok_or_else(|| refused("a tile is empty or too large"))?;
                if !is_picture(&picture) {
                    return Err(refused("a tile is not a PNG, JPEG or WebP picture"));
                }
                insert
                    .execute(params![number, zoom, x, y, picture])
                    .map_err(|_| refused("a tile is there twice"))?;
                spread = Some(Spread::add(spread, zoom, x, y));
            }
            let spread = spread.ok_or_else(|| refused("it has no tiles"))?;
            let chart = RasterChart {
                number: number.clone(),
                name: name.clone(),
                scale: None,
                bounds: given
                    .unwrap_or_else(|| covered(spread.max_zoom, spread.columns, spread.rows)),
                min_zoom: spread.min_zoom,
                max_zoom: spread.max_zoom,
            };
            insert_raster(change, &chart)?;
            Ok::<_, MbtilesError>(chart)
        })?;
        self.shrink();
        Ok(chart)
    }
}
