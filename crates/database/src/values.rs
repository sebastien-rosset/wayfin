//! The values kept with the track (SPEC-0167): one moment for each instant, with a value for each
//! path and source. A file of its own, with a size limit and no copy.

use std::borrow::Cow;
use std::path::{Path as File, PathBuf};

use engine_api::{
    Cursor, MAX_VALUES, Measured, Moment, Path, SourceId, Times, Value, ValuesError, ValuesPage,
    ValuesRequest,
};
use geodesy::Position;
use rusqlite::{Connection, OptionalExtension, params};

use crate::store::{self, Store, Unusable};

/// Its file in the data directory.
pub const FILE: &str = "values.db";

const STORE: Store = Store {
    file: FILE,
    // It has none; the name is only what `store` would look for.
    backup: "values.backup.db",
    version: 1,
    shrinks: true,
    checked: true,
    waits: store::BUSY,
    schema: "
        CREATE TABLE meta(changes INTEGER NOT NULL);
        INSERT INTO meta VALUES (0);
        CREATE TABLE series(
            id INTEGER PRIMARY KEY,
            path TEXT NOT NULL,
            source TEXT NOT NULL,
            UNIQUE (path, source));
        CREATE TABLE moment(id INTEGER PRIMARY KEY AUTOINCREMENT, time INTEGER NOT NULL);
        CREATE INDEX moment_time ON moment(time, id);
        CREATE TABLE value(
            moment INTEGER NOT NULL,
            series INTEGER NOT NULL,
            kind INTEGER NOT NULL,
            selected INTEGER NOT NULL,
            number REAL,
            other REAL,
            whole INTEGER,
            text TEXT,
            PRIMARY KEY (moment, series)) WITHOUT ROWID;",
};

/// How many values are read before the database is let go again.
const BATCH: usize = 2000;

const NUMBER: i64 = 0;
const POSITION: i64 = 1;
const CODE: i64 = 2;
const TIME: i64 = 3;

/// How large the log beside the file grows before it is moved into it, in pages and bytes.
const LOG_PAGES: i64 = 64;
const LOG_BYTES: i64 = 256 * 1024;
/// The least room that the limit keeps free for the log.
const LEAST_MARGIN: u64 = 512 * 1024;

fn failed(error: impl Into<Unusable>) -> ValuesError {
    match error.into() {
        Unusable::Unreadable(why) => ValuesError::Unreadable(why),
        Unusable::Busy(why) | Unusable::Failed(why) => ValuesError::Failed(why),
    }
}

fn damaged() -> ValuesError {
    ValuesError::Unreadable("a saved value is not valid".to_owned())
}

/// The values of one data directory.
#[derive(Debug)]
pub struct ValuesStore {
    connection: Connection,
    path: PathBuf,
}

impl ValuesStore {
    /// Opens the values, making an empty file when there is none.
    ///
    /// # Errors
    ///
    /// When it cannot be read; it is left as it is.
    pub fn open(data: &File) -> Result<Self, ValuesError> {
        let connection = store::open(data, &STORE).map_err(failed)?;
        connection
            .execute_batch(&format!(
                "PRAGMA wal_autocheckpoint = {LOG_PAGES}; PRAGMA journal_size_limit = {LOG_BYTES};"
            ))
            .map_err(failed)?;
        Ok(Self {
            connection,
            path: data.join(FILE),
        })
    }

    /// Saves the values of one instant and says which moment it is.
    ///
    /// # Errors
    ///
    /// When they cannot be written.
    pub fn add(&mut self, time: i64, values: &[Measured]) -> Result<i64, ValuesError> {
        store::change(&mut self.connection, |change| {
            change.execute("INSERT INTO moment (time) VALUES (?1)", [time])?;
            let moment = change.last_insert_rowid();
            let mut find =
                change.prepare("SELECT id FROM series WHERE path = ?1 AND source = ?2")?;
            let mut make = change.prepare("INSERT INTO series (path, source) VALUES (?1, ?2)")?;
            let mut put = change
                .prepare("INSERT OR REPLACE INTO value VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)")?;
            for value in values {
                let key = [value.path.as_str(), value.source.as_str()];
                let series = match find.query_row(key, |row| row.get(0)).optional()? {
                    Some(series) => series,
                    None => make.insert(key)?,
                };
                let (kind, number, other, whole, text) = match &value.value {
                    Value::Number(number) => (NUMBER, Some(*number), None, None, None),
                    Value::Position(position) => (
                        POSITION,
                        Some(position.latitude_degrees()),
                        Some(position.longitude_degrees()),
                        None,
                        None,
                    ),
                    Value::Code(code) => (CODE, None, None, None, Some(code.as_ref())),
                    Value::Time(millis) => (TIME, None, None, Some(*millis), None),
                };
                put.execute(params![
                    moment,
                    series,
                    kind,
                    value.selected,
                    number,
                    other,
                    whole,
                    text
                ])?;
            }
            Ok::<_, rusqlite::Error>(moment)
        })
        .map_err(failed)
    }

    /// The values of one moment, of these paths or of all.
    fn of(&self, moment: i64, paths: &[Path]) -> Result<Vec<Measured>, ValuesError> {
        let mut statement = self
            .connection
            .prepare(
                "SELECT path, source, kind, selected, number, other, whole, text
                 FROM value JOIN series ON series.id = value.series
                 WHERE moment = ?1 ORDER BY path, series.id",
            )
            .map_err(failed)?;
        let mut rows = statement.query([moment]).map_err(failed)?;
        let mut found = Vec::new();
        while let Some(row) = rows.next().map_err(failed)? {
            let path: String = row.get(0).map_err(failed)?;
            let path = Path::new(&path).map_err(|_| damaged())?;
            if !paths.is_empty() && !paths.contains(&path) {
                continue;
            }
            let number = || row.get::<_, f64>(4).map_err(failed);
            let value = match row.get::<_, i64>(2).map_err(failed)? {
                NUMBER => Value::Number(number()?),
                POSITION => Value::Position(
                    Position::from_degrees(number()?, row.get(5).map_err(failed)?)
                        .map_err(|_| damaged())?,
                ),
                CODE => Value::Code(Cow::Owned(row.get(7).map_err(failed)?)),
                TIME => Value::Time(row.get(6).map_err(failed)?),
                _ => return Err(damaged()),
            };
            found.push(Measured {
                path,
                source: SourceId::new(&row.get::<_, String>(1).map_err(failed)?),
                value,
                selected: row.get(3).map_err(failed)?,
            });
        }
        Ok(found)
    }

    /// Gives `take` each moment within the times, oldest first, after `after`, until it says to
    /// stop. A moment with none of the paths is passed over. Nothing is held on the database
    /// while `take` runs: an output that stalls would otherwise keep the log from being emptied,
    /// and the files would pass their limit.
    ///
    /// # Errors
    ///
    /// When they cannot be read, or what `take` says.
    pub fn each(
        &self,
        times: Times,
        paths: &[Path],
        after: Option<Cursor>,
        mut take: impl FnMut(Cursor, Moment) -> Result<bool, ValuesError>,
    ) -> Result<(), ValuesError> {
        let mut after = after;
        loop {
            let batch = self.batch(times, paths, after)?;
            let Some(&(last, _)) = batch.last() else {
                return Ok(());
            };
            for (cursor, moment) in batch {
                if !moment.values.is_empty() && !take(cursor, moment)? {
                    return Ok(());
                }
            }
            after = Some(last);
        }
    }

    /// The next moments, about [`BATCH`] values of them, seen at one instant of the database.
    fn batch(
        &self,
        times: Times,
        paths: &[Path],
        after: Option<Cursor>,
    ) -> Result<Vec<(Cursor, Moment)>, ValuesError> {
        let _read = self.connection.unchecked_transaction().map_err(failed)?;
        let mut statement = self
            .connection
            .prepare(
                "SELECT id, time FROM moment
                 WHERE time >= ?1 AND time <= ?2 AND (time, id) > (?3, ?4) ORDER BY time, id",
            )
            .map_err(failed)?;
        let after = after.map_or((i64::MIN, i64::MIN), |c| (c.time, c.moment));
        let mut rows = statement
            .query(params![
                times.from.unwrap_or(i64::MIN),
                times.to.unwrap_or(i64::MAX),
                after.0,
                after.1
            ])
            .map_err(failed)?;
        let (mut batch, mut count) = (Vec::new(), 0);
        while count < BATCH
            && let Some(row) = rows.next().map_err(failed)?
        {
            let cursor = Cursor {
                moment: row.get(0).map_err(failed)?,
                time: row.get(1).map_err(failed)?,
            };
            let values = self.of(cursor.moment, paths)?;
            count += values.len().max(1);
            let moment = Moment {
                time: cursor.time,
                values,
            };
            batch.push((cursor, moment));
        }
        Ok(batch)
    }

    /// A part of the values, as `engine-api` gives it.
    ///
    /// # Errors
    ///
    /// When they cannot be read.
    pub fn page(&self, request: &ValuesRequest) -> Result<ValuesPage, ValuesError> {
        let mut page = ValuesPage::default();
        let (mut count, mut last) = (0, None);
        self.each(
            request.times,
            &request.paths,
            request.after,
            |cursor, moment| {
                count += moment.values.len();
                if count > MAX_VALUES && !page.moments.is_empty() {
                    page.next = last;
                    return Ok(false);
                }
                last = Some(cursor);
                page.moments.push(moment);
                Ok(true)
            },
        )?;
        Ok(page)
    }

    /// Moves the time of the moments from `first` to `last`, both included, by `shift`.
    ///
    /// # Errors
    ///
    /// When they cannot be written.
    pub fn retime(&mut self, first: i64, last: i64, shift: i64) -> Result<(), ValuesError> {
        store::change(&mut self.connection, |change| {
            change.execute(
                "UPDATE moment SET time = time + ?3 WHERE id BETWEEN ?1 AND ?2",
                [first, last, shift],
            )
        })
        .map(drop)
        .map_err(failed)
    }

    fn number(&self, sql: &str) -> Result<u64, ValuesError> {
        let number: i64 = self
            .connection
            .query_row(sql, [], |row| row.get(0))
            .map_err(failed)?;
        Ok(u64::try_from(number).unwrap_or_default())
    }

    /// Deletes the oldest moments until the file and its log fit within `limit` bytes, and gives
    /// the room back to the disk.
    ///
    /// # Errors
    ///
    /// When it cannot be written.
    pub fn trim(&mut self, limit: u64) -> Result<(), ValuesError> {
        let budget = limit.saturating_sub((limit / 10).max(LEAST_MARGIN));
        let page = self.number("PRAGMA page_size")?;
        let pages = self.number("PRAGMA page_count")?;
        if pages.saturating_mul(page) <= budget {
            return Ok(());
        }
        loop {
            let used = self
                .number("PRAGMA page_count")?
                .saturating_sub(self.number("PRAGMA freelist_count")?)
                .saturating_mul(page);
            let moments = self.number("SELECT count(*) FROM moment")?;
            if used <= budget || moments == 0 {
                break;
            }
            // In the order they were written, which no wrong clock changes. About a
            // hundredth at a time.
            let oldest = (moments / 100).max(1);
            store::change(&mut self.connection, |change| {
                let through: i64 = change.query_row(
                    "SELECT id FROM moment ORDER BY id LIMIT 1 OFFSET ?1",
                    [i64::try_from(oldest - 1).unwrap_or(i64::MAX)],
                    |row| row.get(0),
                )?;
                change.execute("DELETE FROM value WHERE moment <= ?1", [through])?;
                change.execute("DELETE FROM moment WHERE id <= ?1", [through])
            })
            .map_err(failed)?;
        }
        for sql in [
            "PRAGMA incremental_vacuum",
            "PRAGMA wal_checkpoint(TRUNCATE)",
        ] {
            let mut statement = self.connection.prepare(sql).map_err(failed)?;
            let mut rows = statement.query([]).map_err(failed)?;
            while rows.next().map_err(failed)?.is_some() {}
        }
        Ok(())
    }

    /// Where the file is.
    #[must_use]
    pub fn path(&self) -> &File {
        &self.path
    }
}
