//! The download jobs of a data directory (SPEC-0263). What a job asks is kept as the engine writes
//! it.

use std::path::Path;

use rusqlite::{Connection, OptionalExtension, Row, Transaction, params};

use crate::store::{self, Store};

pub use crate::store::Unusable;

/// The store's file in the data directory.
pub const FILE: &str = "jobs.sqlite";

const STORE: Store = Store {
    file: FILE,
    backup: "jobs.backup.sqlite",
    version: 5,
    shrinks: false,
    checked: true,
    waits: store::BUSY,
    schema: "
        CREATE TABLE meta (changes INTEGER NOT NULL);
        INSERT INTO meta VALUES (0);
        CREATE TABLE job (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            request TEXT NOT NULL,
            priority INTEGER NOT NULL,
            state INTEGER NOT NULL,
            not_before INTEGER,
            every INTEGER,
            attempts INTEGER NOT NULL,
            done INTEGER NOT NULL,
            total INTEGER NOT NULL,
            problem TEXT,
            turn INTEGER NOT NULL,
            regardless INTEGER NOT NULL,
            mail TEXT,
            local TEXT);
        CREATE TABLE received (
            day INTEGER NOT NULL,
            class INTEGER NOT NULL,
            bytes INTEGER NOT NULL,
            PRIMARY KEY (day, class));
        CREATE TABLE policy (id INTEGER PRIMARY KEY CHECK (id = 0), policy TEXT NOT NULL);
    ",
};

/// The states, as a row holds them.
pub const WAITING: i64 = 0;
/// Being run.
pub const RUNNING: i64 = 1;
/// Not run until resumed.
pub const PAUSED: i64 = 2;
/// Done.
pub const DONE: i64 = 3;
/// Cannot be run.
pub const FAILED: i64 = 4;

/// One job.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stored {
    /// Its id.
    pub id: i64,
    /// What it asks.
    pub request: String,
    /// The higher starts first.
    pub priority: i64,
    /// One of the states.
    pub state: i64,
    /// It does not start before this time.
    pub not_before: Option<i64>,
    /// How often it repeats.
    pub every: Option<i64>,
    /// Runs in a row that did not get everything.
    pub attempts: i64,
    /// Answers received.
    pub done: i64,
    /// Answers asked for.
    pub total: i64,
    /// Why the last run did not get everything.
    pub problem: Option<String>,
    /// Counts the times it was started, so that a run that lost its job can tell.
    pub turn: i64,
    /// Whether it runs whatever the policy says.
    pub regardless: bool,
    /// What the engine remembers of an email job it has started on, as it writes it.
    pub mail: Option<String>,
    /// The local time it repeats at, as the engine writes it.
    pub local: Option<String>,
}

const COLUMNS: &str = "id, request, priority, state, not_before, every, attempts, done, total, problem, turn, regardless, mail, local";

fn stored(row: &Row<'_>) -> rusqlite::Result<Stored> {
    Ok(Stored {
        id: row.get(0)?,
        request: row.get(1)?,
        priority: row.get(2)?,
        state: row.get(3)?,
        not_before: row.get(4)?,
        every: row.get(5)?,
        attempts: row.get(6)?,
        done: row.get(7)?,
        total: row.get(8)?,
        problem: row.get(9)?,
        turn: row.get(10)?,
        regardless: row.get(11)?,
        mail: row.get(12)?,
        local: row.get(13)?,
    })
}

fn one(connection: &Connection, id: i64) -> Result<Option<Stored>, Unusable> {
    let sql = format!("SELECT {COLUMNS} FROM job WHERE id = ?1");
    Ok(connection.query_row(&sql, [id], stored).optional()?)
}

fn write(change: &Transaction<'_>, job: &Stored) -> rusqlite::Result<usize> {
    change.execute(
        "UPDATE job SET state = ?2, not_before = ?3, attempts = ?4, done = ?5, total = ?6,
             problem = ?7, turn = ?8, mail = ?9 WHERE id = ?1",
        params![
            job.id,
            job.state,
            job.not_before,
            job.attempts,
            job.done,
            job.total,
            job.problem,
            job.turn,
            job.mail
        ],
    )
}

fn insert(change: &Transaction<'_>, new: &New<'_>) -> rusqlite::Result<i64> {
    change.execute(
        "INSERT INTO job (request, priority, state, not_before, every, attempts, done, total,
             turn, regardless, local) VALUES (?1, ?2, ?3, ?4, ?5, 0, 0, 0, 0, ?6, ?7)",
        params![
            new.request,
            new.priority,
            WAITING,
            new.not_before,
            new.every,
            new.regardless,
            new.local
        ],
    )?;
    Ok(change.last_insert_rowid())
}

/// A job to be kept.
#[derive(Debug, Clone, Copy)]
pub struct New<'a> {
    /// What it asks.
    pub request: &'a str,
    /// The higher starts first.
    pub priority: i64,
    /// It does not start before this time.
    pub not_before: Option<i64>,
    /// How often it repeats.
    pub every: Option<i64>,
    /// Whether it runs whatever the policy says.
    pub regardless: bool,
    /// The local time it repeats at.
    pub local: Option<&'a str>,
}

/// The open store.
#[derive(Debug)]
pub struct Jobs {
    connection: Connection,
}

impl Jobs {
    /// Opens the jobs of `data`, making an empty file when there is none.
    ///
    /// # Errors
    ///
    /// When it cannot be read; it is left as it is.
    pub fn open(data: &Path) -> Result<Self, Unusable> {
        store::open(data, &STORE).map(|connection| Self { connection })
    }

    /// Every job, the oldest first.
    ///
    /// # Errors
    ///
    /// When they cannot be read.
    pub fn all(&self) -> Result<Vec<Stored>, Unusable> {
        let sql = format!("SELECT {COLUMNS} FROM job ORDER BY id");
        let mut statement = self.connection.prepare(&sql)?;
        let found = statement.query_map([], stored)?.collect::<Result<_, _>>()?;
        Ok(found)
    }

    /// Adds a waiting job and says its id.
    ///
    /// # Errors
    ///
    /// When it cannot be written.
    pub fn add(&mut self, new: &New<'_>) -> Result<i64, Unusable> {
        store::change(&mut self.connection, |change| Ok(insert(change, new)?))
    }

    /// Adds a job that its caller is running already, and that runs whatever the policy says.
    /// `hold` is given its id before any other process can see it.
    ///
    /// # Errors
    ///
    /// When it cannot be written.
    pub fn add_running(&mut self, request: &str, hold: impl FnOnce(i64)) -> Result<i64, Unusable> {
        store::change(&mut self.connection, |change| {
            let new = New {
                request,
                priority: 0,
                not_before: None,
                every: None,
                regardless: true,
                local: None,
            };
            let id = insert(change, &new)?;
            change.execute("UPDATE job SET state = ?1 WHERE id = ?2", [RUNNING, id])?;
            hold(id);
            Ok(id)
        })
    }

    /// [`Jobs::add`] in the place of a job, in one change; `None`, and nothing changed, when
    /// there is no such job.
    ///
    /// # Errors
    ///
    /// When it cannot be written.
    pub fn replace(&mut self, id: i64, new: &New<'_>) -> Result<Option<i64>, Unusable> {
        store::change(&mut self.connection, |change| {
            if change.execute("DELETE FROM job WHERE id = ?1", [id])? == 0 {
                return Ok(None);
            }
            Ok(Some(insert(change, new)?))
        })
    }

    /// Counts bytes received on a day on a class of connection, and forgets the days long past.
    ///
    /// # Errors
    ///
    /// When it cannot be written.
    pub fn add_received(&mut self, day: i64, class: i64, bytes: i64) -> Result<(), Unusable> {
        store::change(&mut self.connection, |change| {
            change.execute(
                "INSERT INTO received (day, class, bytes) VALUES (?1, ?2, ?3)
                     ON CONFLICT (day, class) DO UPDATE SET bytes = bytes + excluded.bytes",
                [day, class, bytes],
            )?;
            change.execute(
                "DELETE FROM received WHERE day < ?1",
                [day.saturating_sub(62)],
            )?;
            Ok(())
        })
    }

    /// The bytes counted on a class of connection from one day to another, both included.
    ///
    /// # Errors
    ///
    /// When it cannot be read.
    pub fn received(&self, from: i64, to: i64, class: i64) -> Result<i64, Unusable> {
        Ok(self.connection.query_row(
            "SELECT COALESCE(SUM(bytes), 0) FROM received
                 WHERE day BETWEEN ?1 AND ?2 AND class = ?3",
            [from, to, class],
            |row| row.get(0),
        )?)
    }

    /// Removes a job; whether there was one.
    ///
    /// # Errors
    ///
    /// When it cannot be written.
    pub fn remove(&mut self, id: i64) -> Result<bool, Unusable> {
        store::change(&mut self.connection, |change| {
            Ok(change.execute("DELETE FROM job WHERE id = ?1", [id])? > 0)
        })
    }

    /// Changes one job as `what` says, in one change; the job as it then is, or `None` when there
    /// is none. Its request, priority and interval are not changed.
    ///
    /// # Errors
    ///
    /// When it cannot be written.
    pub fn update(
        &mut self,
        id: i64,
        what: impl FnOnce(&mut Stored),
    ) -> Result<Option<Stored>, Unusable> {
        store::change(&mut self.connection, |change| {
            let Some(mut job) = one(change, id)? else {
                return Ok(None);
            };
            what(&mut job);
            write(change, &job)?;
            Ok(Some(job))
        })
    }

    /// The policy as it was set, if it was.
    ///
    /// # Errors
    ///
    /// When it cannot be read.
    pub fn policy(&self) -> Result<Option<String>, Unusable> {
        Ok(self
            .connection
            .query_row("SELECT policy FROM policy", [], |row| row.get(0))
            .optional()?)
    }

    /// Sets the policy.
    ///
    /// # Errors
    ///
    /// When it cannot be written.
    pub fn set_policy(&mut self, policy: &str) -> Result<(), Unusable> {
        store::change(&mut self.connection, |change| {
            change.execute("INSERT OR REPLACE INTO policy VALUES (0, ?1)", [policy])?;
            Ok(())
        })
    }

    /// Takes, of the waiting jobs that are due at `now` and that `may` run, the one that comes
    /// first, as running. `may` is also given the policy as it is set at that moment: one read
    /// before could be older than what made a job wait.
    ///
    /// # Errors
    ///
    /// When it cannot be written.
    pub fn claim(
        &mut self,
        now: i64,
        may: impl Fn(&Stored, Option<&str>) -> bool,
    ) -> Result<Option<Stored>, Unusable> {
        store::change(&mut self.connection, |change| {
            let policy: Option<String> = change
                .query_row("SELECT policy FROM policy", [], |row| row.get(0))
                .optional()?;
            let sql = format!(
                "SELECT {COLUMNS} FROM job
                     WHERE state = ?1 AND (not_before IS NULL OR not_before <= ?2)
                     ORDER BY priority DESC, id"
            );
            let mut statement = change.prepare(&sql)?;
            let mut due = statement.query_map([WAITING, now], stored)?;
            let found =
                due.find(|job| job.as_ref().map_or(true, |job| may(job, policy.as_deref())));
            let Some(mut job) = found.transpose()? else {
                return Ok(None);
            };
            job.state = RUNNING;
            job.turn += 1;
            job.done = 0;
            job.total = 0;
            write(change, &job)?;
            Ok(Some(job))
        })
    }

    /// Makes every running job that nobody `holds` wait: for a runner that has just taken the
    /// directory.
    ///
    /// # Errors
    ///
    /// When it cannot be written.
    pub fn recover(&mut self, holds: impl Fn(i64) -> bool) -> Result<(), Unusable> {
        store::change(&mut self.connection, |change| {
            let mut statement = change.prepare("SELECT id FROM job WHERE state = ?1")?;
            let running = statement
                .query_map([RUNNING], |row| row.get::<_, i64>(0))?
                .collect::<Result<Vec<_>, _>>()?;
            for id in running.into_iter().filter(|&id| !holds(id)) {
                change.execute("UPDATE job SET state = ?1 WHERE id = ?2", [WAITING, id])?;
            }
            Ok(())
        })
    }
}
