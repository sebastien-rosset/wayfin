//! The tide stations of a data directory (SPEC-0256): each with its constants.

use std::path::Path;

use engine_api::{Position, TideError, TideKind, TideStation};
use rusqlite::{Connection, OptionalExtension, Row, params};

use crate::store::{self, Store, Unusable};

/// The store's file in the data directory.
pub const FILE: &str = "tides.sqlite";

/// A station as it is kept.
#[derive(Debug, Clone, PartialEq)]
pub struct Kept {
    /// What is said of it.
    pub station: TideStation,
    /// The mean level or flow, m or m/s.
    pub mean: f64,
    /// Each constituent: its name, amplitude in m or m/s and Greenwich phase in radians.
    pub constituents: Vec<(String, f64, f64)>,
}

const STORE: Store = Store {
    file: FILE,
    backup: "tides.backup.sqlite",
    version: 1,
    shrinks: false,
    checked: true,
    // `flood` is null for a tide station.
    schema: "
        CREATE TABLE meta (changes INTEGER NOT NULL);
        INSERT INTO meta VALUES (0);
        CREATE TABLE station (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            latitude REAL NOT NULL,
            longitude REAL NOT NULL,
            mean REAL NOT NULL,
            flood REAL,
            depth REAL);
        CREATE TABLE constituent (
            station TEXT NOT NULL REFERENCES station ON DELETE CASCADE,
            name TEXT NOT NULL,
            amplitude REAL NOT NULL,
            phase REAL NOT NULL,
            PRIMARY KEY (station, name));
    ",
};

#[cfg(test)]
mod tests;

const COLUMNS: &str = "id, name, latitude, longitude, mean, flood, depth";

/// The tide store.
#[derive(Debug)]
pub struct Tides {
    connection: Connection,
}

struct Failure(TideError);

impl From<rusqlite::Error> for Failure {
    fn from(error: rusqlite::Error) -> Self {
        Self::from(Unusable::from(error))
    }
}

impl From<Unusable> for Failure {
    fn from(error: Unusable) -> Self {
        Self(match error {
            Unusable::Unreadable(why) => TideError::Unreadable(why),
            Unusable::Busy(why) | Unusable::Failed(why) => TideError::Failed(why),
        })
    }
}

/// A station and its mean, from a row of [`COLUMNS`]; `None` where the place is not one.
fn row(row: &Row<'_>) -> rusqlite::Result<Option<(TideStation, f64)>> {
    let flood: Option<f64> = row.get(5)?;
    let depth: Option<f64> = row.get(6)?;
    let Ok(position) = Position::from_degrees(row.get(2)?, row.get(3)?) else {
        return Ok(None);
    };
    let station = TideStation {
        id: row.get(0)?,
        name: row.get(1)?,
        position,
        kind: flood.map_or(TideKind::Height, |flood| TideKind::Stream { flood, depth }),
    };
    Ok(Some((station, row.get(4)?)))
}

fn damaged() -> Failure {
    Failure(TideError::Unreadable("a damaged station".to_owned()))
}

impl Tides {
    /// Opens the store of a data directory, making an empty one when there is none.
    ///
    /// # Errors
    ///
    /// When it cannot be read; it is left as it is.
    pub fn open(data: &Path) -> Result<Self, TideError> {
        store::open(data, &STORE)
            .map(|connection| Self { connection })
            .map_err(|error| Failure::from(error).0)
    }

    /// Keeps a station, in place of what was kept under its id.
    ///
    /// # Errors
    ///
    /// When the store fails.
    pub fn put(&mut self, kept: &Kept) -> Result<(), TideError> {
        store::change(&mut self.connection, |transaction| {
            let Kept {
                station,
                mean,
                constituents,
            } = kept;
            let (flood, depth) = match station.kind {
                TideKind::Height => (None, None),
                TideKind::Stream { flood, depth } => (Some(flood), depth),
            };
            transaction.execute("DELETE FROM station WHERE id = ?1", [&station.id])?;
            transaction.execute(
                &format!("INSERT INTO station ({COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)"),
                params![
                    station.id,
                    station.name,
                    station.position.latitude_degrees(),
                    station.position.longitude_degrees(),
                    mean,
                    flood,
                    depth
                ],
            )?;
            for (name, amplitude, phase) in constituents {
                transaction.execute(
                    "INSERT INTO constituent VALUES (?1, ?2, ?3, ?4)",
                    params![station.id, name, amplitude, phase],
                )?;
            }
            Ok::<_, Failure>(())
        })
        .map_err(|error| error.0)
    }

    /// Every station, by id.
    ///
    /// # Errors
    ///
    /// When the store fails.
    pub fn stations(&self) -> Result<Vec<TideStation>, TideError> {
        let read = || -> Result<Vec<TideStation>, Failure> {
            let mut query = self
                .connection
                .prepare(&format!("SELECT {COLUMNS} FROM station ORDER BY id"))?;
            query
                .query_map([], row)?
                .map(|found| found?.map(|(station, _)| station).ok_or_else(damaged))
                .collect()
        };
        read().map_err(|error| error.0)
    }

    /// The station of an id and its constants.
    ///
    /// # Errors
    ///
    /// When the store fails.
    pub fn station(&self, id: &str) -> Result<Option<Kept>, TideError> {
        let read = || -> Result<Option<Kept>, Failure> {
            let found = self
                .connection
                .query_row(
                    &format!("SELECT {COLUMNS} FROM station WHERE id = ?1"),
                    [id],
                    row,
                )
                .optional()?;
            let Some(found) = found else {
                return Ok(None);
            };
            let (station, mean) = found.ok_or_else(damaged)?;
            let mut query = self.connection.prepare(
                "SELECT name, amplitude, phase FROM constituent WHERE station = ?1 ORDER BY name",
            )?;
            let constituents = query
                .query_map([id], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
                .collect::<Result<_, _>>()?;
            Ok(Some(Kept {
                station,
                mean,
                constituents,
            }))
        };
        read().map_err(|error| error.0)
    }
}
