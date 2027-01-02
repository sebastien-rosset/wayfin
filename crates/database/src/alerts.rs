//! The saved alerts and their history (SPEC-0214): a file of its own, with no copy.

use std::path::Path;

use engine_api::{
    Alert, AlertHistoryError, AlertHistoryPage, AlertHistoryRequest, AlertRecord, Change,
    KEPT_ALERT_HISTORY, MAX_ALERT_HISTORY_PAGE, Monotonic,
};
use rusqlite::{Connection, OptionalExtension, params};

use crate::store::{self, Store, Unusable};

mod record;

pub use record::{decode, encode};

/// Its file in the data directory.
pub const FILE: &str = "alerts.db";

const STORE: Store = Store {
    file: FILE,
    // It has none; the name is only what `store` would look for.
    backup: "alerts.backup.db",
    version: 1,
    shrinks: false,
    checked: true,
    waits: store::BUSY,
    schema: "
        CREATE TABLE meta(changes INTEGER NOT NULL);
        INSERT INTO meta VALUES (0);
        CREATE TABLE state(
            one INTEGER PRIMARY KEY CHECK (one = 0),
            last_id INTEGER NOT NULL,
            clock INTEGER NOT NULL,
            time INTEGER NOT NULL);
        CREATE TABLE live(id INTEGER PRIMARY KEY, record TEXT NOT NULL);
        CREATE TABLE history(
            number INTEGER PRIMARY KEY AUTOINCREMENT,
            time INTEGER NOT NULL,
            kind TEXT NOT NULL,
            alert INTEGER NOT NULL,
            change INTEGER NOT NULL,
            record TEXT NOT NULL);
        CREATE INDEX history_time ON history(time);
        CREATE INDEX history_kind ON history(kind, number);
        CREATE INDEX history_alert ON history(alert, number);",
};

/// The alerts as they were last saved.
#[derive(Debug, Clone, PartialEq)]
pub struct Saved {
    /// The alerts on the list.
    pub alerts: Vec<Alert>,
    /// The last id that was given.
    pub last_id: u64,
    /// The engine's clock when they were saved.
    pub clock: Monotonic,
    /// The computer's clock then, in milliseconds since 1970.
    pub time: i64,
}

/// One transition to keep.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    /// The wall clock time of it, in milliseconds since 1970.
    pub time: i64,
    /// What happened.
    pub change: Change,
    /// The alert after it.
    pub alert: Alert,
}

fn failed(error: impl Into<Unusable>) -> AlertHistoryError {
    match error.into() {
        Unusable::Unreadable(why) => AlertHistoryError::Unreadable(why),
        Unusable::Busy(why) | Unusable::Failed(why) => AlertHistoryError::Failed(why),
    }
}

fn damaged() -> AlertHistoryError {
    AlertHistoryError::Unreadable("a saved alert is not valid".to_owned())
}

/// SQLite has no unsigned numbers; ids and times stay far below the limit.
fn signed(number: u64) -> i64 {
    i64::try_from(number).unwrap_or(i64::MAX)
}

fn unsigned(number: i64) -> u64 {
    u64::try_from(number).unwrap_or_default()
}

/// The alerts of one data directory.
#[derive(Debug)]
pub struct AlertStore {
    connection: Connection,
}

impl AlertStore {
    /// Opens the alerts, making an empty file when there is none.
    ///
    /// # Errors
    ///
    /// When it cannot be read; it is left as it is.
    pub fn open(data: &Path) -> Result<Self, AlertHistoryError> {
        let connection = store::open(data, &STORE).map_err(failed)?;
        Ok(Self { connection })
    }

    /// What was last saved, if anything ever was.
    ///
    /// # Errors
    ///
    /// When it cannot be read.
    pub fn load(&self) -> Result<Option<Saved>, AlertHistoryError> {
        let state = self
            .connection
            .query_row("SELECT last_id, clock, time FROM state", [], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?))
            })
            .optional()
            .map_err(failed)?;
        let Some((last_id, clock, time)) = state else {
            return Ok(None);
        };
        let mut query = self
            .connection
            .prepare("SELECT record FROM live ORDER BY id")
            .map_err(failed)?;
        let records = query
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(failed)?;
        let mut alerts = Vec::new();
        for record in records {
            alerts.push(decode(&record.map_err(failed)?).ok_or_else(damaged)?);
        }
        Ok(Some(Saved {
            alerts,
            last_id: unsigned(last_id),
            clock: Monotonic::from_nanos(unsigned(clock)),
            time,
        }))
    }

    /// Replaces the saved alerts and adds to the history, all of it or none. The newest
    /// [`KEPT_ALERT_HISTORY`] transitions stay.
    ///
    /// # Errors
    ///
    /// When it cannot be written.
    pub fn save(&mut self, saved: &Saved, history: &[Entry]) -> Result<(), AlertHistoryError> {
        store::change(&mut self.connection, |change| {
            change.execute("DELETE FROM live", [])?;
            let mut put = change.prepare("INSERT INTO live (id, record) VALUES (?1, ?2)")?;
            for alert in &saved.alerts {
                put.execute(params![signed(alert.id.0), encode(alert)])?;
            }
            change.execute(
                "INSERT OR REPLACE INTO state (one, last_id, clock, time) VALUES (0, ?1, ?2, ?3)",
                params![
                    signed(saved.last_id),
                    signed(saved.clock.as_nanos()),
                    saved.time
                ],
            )?;
            let mut add = change.prepare(
                "INSERT INTO history (time, kind, alert, change, record)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
            )?;
            for entry in history {
                add.execute(params![
                    entry.time,
                    &*entry.alert.identity.kind,
                    signed(entry.alert.id.0),
                    record::number_of(entry.change),
                    encode(&entry.alert)
                ])?;
            }
            change.execute(
                "DELETE FROM history WHERE number <= (SELECT max(number) FROM history) - ?1",
                [signed(KEPT_ALERT_HISTORY as u64)],
            )?;
            Ok::<(), rusqlite::Error>(())
        })
        .map_err(failed)
    }

    /// The transitions that the request asks for, newest first.
    ///
    /// # Errors
    ///
    /// When they cannot be read.
    pub fn history(
        &self,
        request: &AlertHistoryRequest,
    ) -> Result<AlertHistoryPage, AlertHistoryError> {
        let limit = request
            .limit
            .unwrap_or(MAX_ALERT_HISTORY_PAGE)
            .clamp(1, MAX_ALERT_HISTORY_PAGE);
        // Only the filters that are given, so that each query uses its index.
        let mut filters = Vec::new();
        let mut values: Vec<Box<dyn rusqlite::ToSql + '_>> = Vec::new();
        let mut filter = |test: &str, value: Box<dyn rusqlite::ToSql>| {
            values.push(value);
            filters.push(format!("{test} ?{}", values.len()));
        };
        if let Some(from) = request.from {
            filter("time >=", Box::new(from));
        }
        if let Some(to) = request.to {
            filter("time <=", Box::new(to));
        }
        if let Some(kind) = &request.kind {
            filter("kind =", Box::new(kind.clone()));
        }
        if let Some(id) = request.id {
            filter("alert =", Box::new(signed(id.0)));
        }
        if let Some(before) = request.before {
            filter("number <", Box::new(signed(before)));
        }
        let wanted = if filters.is_empty() {
            String::new()
        } else {
            format!("WHERE {}", filters.join(" AND "))
        };
        let mut query = self
            .connection
            .prepare(&format!(
                "SELECT number, time, change, record FROM history {wanted}
                 ORDER BY number DESC LIMIT {}",
                limit + 1
            ))
            .map_err(failed)?;
        let values = rusqlite::params_from_iter(values.iter().map(AsRef::as_ref));
        let rows = query
            .query_map(values, |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, String>(3)?,
                ))
            })
            .map_err(failed)?;
        let mut page = AlertHistoryPage::default();
        for row in rows {
            let (number, time, change, record) = row.map_err(failed)?;
            if page.records.len() >= limit {
                page.next = page.records.last().map(|last| last.number);
                break;
            }
            page.records.push(AlertRecord {
                number: unsigned(number),
                time,
                change: record::change_of(change).ok_or_else(damaged)?,
                alert: decode(&record).ok_or_else(damaged)?,
            });
        }
        Ok(page)
    }
}
