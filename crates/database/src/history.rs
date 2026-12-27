//! The older tier of the history, so that it is there after a restart (SPEC-0166). Times are in
//! milliseconds since 1970 UTC. A row that cannot be understood is passed over.

use std::path::Path;

use engine_api::{
    Angle, Basis, Fix, Monotonic, Path as ValuePath, Quality, Sample, SourceId, Spread, TrackPoint,
    Tracked, Value,
};
use geodesy::Position;
use rusqlite::types::Value as Column;
use rusqlite::{Connection, Row, params};

use crate::store::{self, Store, Unusable};

/// Its file in the data directory.
pub const FILE: &str = "history.db";
/// The most rows of each table: what is older goes first.
pub const MAX_ROWS: i64 = 1_000_000;

const STORE: Store = Store {
    file: FILE,
    // History is not copied: it is not the user's own work.
    backup: "history.backup.db",
    version: 1,
    schema: "
        CREATE TABLE meta(changes INTEGER NOT NULL);
        INSERT INTO meta VALUES (0);
        CREATE TABLE point(
            mmsi INTEGER,
            at INTEGER NOT NULL,
            until INTEGER NOT NULL,
            latitude REAL NOT NULL,
            longitude REAL NOT NULL,
            speed REAL,
            course REAL,
            turn REAL,
            source TEXT NOT NULL,
            suspect INTEGER NOT NULL,
            computed INTEGER NOT NULL,
            fix INTEGER);
        CREATE INDEX point_at ON point(at);
        CREATE TABLE sample(
            path TEXT NOT NULL,
            at INTEGER NOT NULL,
            kind INTEGER NOT NULL,
            first,
            second REAL,
            source TEXT NOT NULL,
            suspect INTEGER NOT NULL,
            computed INTEGER NOT NULL,
            least REAL,
            greatest REAL,
            mean REAL);
        CREATE INDEX sample_at ON sample(at);
    ",
};

/// One saved point or sample. The times of the point and the sample themselves say nothing here:
/// `at` and `until` do.
#[derive(Debug, Clone, PartialEq)]
pub enum Record {
    /// A point of a track.
    Point {
        /// Whose.
        of: Tracked,
        /// When its report arrived.
        at: i64,
        /// Until when what it says holds.
        until: i64,
        /// The point.
        point: TrackPoint,
    },
    /// A sample of an own path.
    Sample {
        /// The path.
        path: ValuePath,
        /// When it arrived.
        at: i64,
        /// The sample.
        sample: Sample,
    },
}

impl Record {
    /// When it arrived.
    pub fn at(&self) -> i64 {
        match self {
            Self::Point { at, .. } | Self::Sample { at, .. } => *at,
        }
    }
}

const FIXES: [Fix; 4] = [Fix::Live, Fix::Manual, Fix::DeadReckoning, Fix::Inoperative];

fn fix_number(fix: Fix) -> Option<u8> {
    let number = FIXES.iter().position(|&held| held == fix)?;
    u8::try_from(number).ok()
}

/// The saved history of a data directory.
#[derive(Debug)]
pub struct History {
    connection: Connection,
}

fn why(error: Unusable) -> String {
    match error {
        Unusable::Unreadable(why) | Unusable::Busy(why) | Unusable::Failed(why) => {
            format!("{FILE}: {why}")
        }
    }
}

fn failed(error: rusqlite::Error) -> String {
    why(error.into())
}

impl History {
    /// Opens the history of `data`, making an empty one when there is none.
    ///
    /// # Errors
    ///
    /// The file cannot be read; nothing is written to it.
    pub fn open(data: &Path) -> Result<Self, String> {
        let connection = store::open(data, &STORE).map_err(why)?;
        Ok(Self { connection })
    }

    /// Adds `records` and drops what arrived before `from`, all of it or none.
    ///
    /// # Errors
    ///
    /// The database failed.
    pub fn save(&mut self, records: &[Record], from: i64) -> Result<(), String> {
        store::change(&mut self.connection, |transaction| {
            let mut points = transaction.prepare(
                "INSERT INTO point VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            )?;
            let mut samples = transaction.prepare(
                "INSERT INTO sample VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            )?;
            for record in records {
                match record {
                    Record::Point {
                        of,
                        at,
                        until,
                        point,
                    } => {
                        let mmsi = match of {
                            Tracked::OwnVessel => None,
                            Tracked::Target(mmsi) => Some(*mmsi),
                        };
                        points.execute(params![
                            mmsi,
                            at,
                            until,
                            point.position.latitude_degrees(),
                            point.position.longitude_degrees(),
                            point.speed,
                            point.course.map(|course| course.radians()),
                            point.turn,
                            point.source.as_str(),
                            point.quality == Quality::Suspect,
                            point.basis == Basis::Computed,
                            point.fix.and_then(fix_number),
                        ])?;
                    }
                    Record::Sample { path, at, sample } => {
                        let (kind, first, second) = match &sample.value {
                            Value::Number(number) => (0, Column::Real(*number), None),
                            Value::Position(position) => (
                                1,
                                Column::Real(position.latitude_degrees()),
                                Some(position.longitude_degrees()),
                            ),
                            Value::Code(code) => (2, Column::Text(code.to_string()), None),
                            Value::Time(millis) => (3, Column::Integer(*millis), None),
                        };
                        samples.execute(params![
                            path.as_str(),
                            at,
                            kind,
                            first,
                            second,
                            sample.source.as_str(),
                            sample.quality == Quality::Suspect,
                            sample.basis == Basis::Computed,
                            sample.spread.map(|spread| spread.min),
                            sample.spread.map(|spread| spread.max),
                            sample.spread.map(|spread| spread.mean),
                        ])?;
                    }
                }
            }
            for table in ["point", "sample"] {
                transaction.execute(&format!("DELETE FROM {table} WHERE at < ?1"), [from])?;
                transaction.execute(
                    &format!(
                        "DELETE FROM {table} WHERE rowid IN
                         (SELECT rowid FROM {table} ORDER BY at DESC LIMIT -1 OFFSET ?1)"
                    ),
                    [MAX_ROWS],
                )?;
            }
            Ok::<_, rusqlite::Error>(())
        })
        .map_err(failed)
    }

    /// Everything that was saved, oldest first.
    ///
    /// # Errors
    ///
    /// The database failed.
    pub fn load(&self) -> Result<Vec<Record>, String> {
        let mut records = Vec::new();
        let mut rows = |sql: &str, read: fn(&Row<'_>) -> Option<Record>| {
            let mut statement = self.connection.prepare(sql)?;
            let mut found = statement.query([])?;
            while let Some(row) = found.next()? {
                records.extend(read(row));
            }
            Ok::<_, rusqlite::Error>(())
        };
        rows("SELECT * FROM point", point).map_err(failed)?;
        rows("SELECT * FROM sample", sample).map_err(failed)?;
        records.sort_by_key(Record::at);
        Ok(records)
    }
}

fn quality(suspect: bool) -> Quality {
    if suspect {
        Quality::Suspect
    } else {
        Quality::Good
    }
}

fn basis(computed: bool) -> Basis {
    if computed {
        Basis::Computed
    } else {
        Basis::Measured
    }
}

fn point(row: &Row<'_>) -> Option<Record> {
    let of = match row.get::<_, Option<u32>>(0).ok()? {
        None => Tracked::OwnVessel,
        Some(mmsi) => Tracked::Target(mmsi),
    };
    let position = Position::from_degrees(row.get(3).ok()?, row.get(4).ok()?).ok()?;
    let number = |column| row.get::<_, Option<f64>>(column).ok().flatten();
    Some(Record::Point {
        of,
        at: row.get(1).ok()?,
        until: row.get(2).ok()?,
        point: TrackPoint {
            at: Monotonic::ZERO,
            position,
            speed: number(5),
            course: number(6).map(Angle::from_radians),
            turn: number(7),
            source: SourceId::new(&row.get::<_, String>(8).ok()?),
            quality: quality(row.get(9).ok()?),
            basis: basis(row.get(10).ok()?),
            fix: row
                .get::<_, Option<u8>>(11)
                .ok()?
                .and_then(|fix| FIXES.get(usize::from(fix)).copied()),
        },
    })
}

fn sample(row: &Row<'_>) -> Option<Record> {
    let value = match row.get::<_, i64>(2).ok()? {
        0 => Value::Number(row.get(3).ok()?),
        1 => Value::Position(Position::from_degrees(row.get(3).ok()?, row.get(4).ok()?).ok()?),
        2 => Value::Code(row.get::<_, String>(3).ok()?.into()),
        3 => Value::Time(row.get(3).ok()?),
        _ => return None,
    };
    let spread = match (row.get(8).ok()?, row.get(9).ok()?, row.get(10).ok()?) {
        (Some(min), Some(max), Some(mean)) => Some(Spread { min, max, mean }),
        _ => None,
    };
    Some(Record::Sample {
        path: ValuePath::new(&row.get::<_, String>(0).ok()?).ok()?,
        at: row.get(1).ok()?,
        sample: Sample {
            at: Monotonic::ZERO,
            value,
            source: SourceId::new(&row.get::<_, String>(5).ok()?),
            quality: quality(row.get(6).ok()?),
            basis: basis(row.get(7).ok()?),
            spread,
        },
    })
}

#[cfg(test)]
mod tests;
