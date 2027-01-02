//! What every store does with its file: open it or refuse it, and keep a whole copy.
//!
//! A schema has a table `meta(changes)` that each change counts in, so that a copy is made only of
//! something new.

use std::fs::File;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use rusqlite::config::DbConfig;
use rusqlite::{Connection, ErrorCode, OpenFlags, Transaction, TransactionBehavior};

/// How long a writer of most stores waits for another one.
pub(crate) const BUSY: Duration = Duration::from_secs(5);

/// What a store is.
pub struct Store {
    /// Its file in the data directory.
    pub file: &'static str,
    /// Its whole copy.
    pub backup: &'static str,
    /// Its schema version.
    pub version: i64,
    /// Whether its file gives back the room of what is deleted.
    pub shrinks: bool,
    /// Whether all of it is read at each opening to find damage. A store that holds gigabytes is
    /// not: damage there is found by what reads it.
    pub checked: bool,
    /// How long a change waits for another one: at least [`BUSY`], and more where one change of
    /// the store can be long.
    pub waits: Duration,
    /// What makes an empty one.
    pub schema: &'static str,
}

/// Why a store is not used.
#[derive(Debug)]
pub enum Unusable {
    /// It is there and cannot be read; nothing was written to it.
    Unreadable(String),
    /// Another process or thread holds it just now.
    Busy(String),
    /// The database failed.
    Failed(String),
}

impl From<rusqlite::Error> for Unusable {
    fn from(error: rusqlite::Error) -> Self {
        match error.sqlite_error_code() {
            Some(ErrorCode::NotADatabase | ErrorCode::DatabaseCorrupt) => {
                Self::Unreadable(error.to_string())
            }
            Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked) => {
                Self::Busy(error.to_string())
            }
            _ => Self::Failed(error.to_string()),
        }
    }
}

fn number(connection: &Connection, sql: &str) -> Result<i64, rusqlite::Error> {
    connection.query_row(sql, [], |row| row.get(0))
}

/// Opens the store of `data`, making an empty one when there is neither a file nor a copy.
pub fn open(data: &Path, store: &Store) -> Result<Connection, Unusable> {
    // Some steps of an opening do not wait for another one by themselves.
    let started = Instant::now();
    loop {
        match open_once(data, store) {
            Err(Unusable::Busy(_)) if started.elapsed() < BUSY => {
                std::thread::sleep(Duration::from_millis(10));
            }
            done => return done,
        }
    }
}

fn open_once(data: &Path, store: &Store) -> Result<Connection, Unusable> {
    let path = data.join(store.file);
    // An empty file is what a lost one can look like, and it would be taken for a new one.
    let lost = std::fs::metadata(&path).map_or(true, |file| file.len() == 0);
    if lost && data.join(store.backup).exists() {
        return Err(Unusable::Unreadable(format!(
            "{} is missing or empty; its copy is {}",
            store.file, store.backup
        )));
    }
    let mut connection = Connection::open(&path)?;
    connection.busy_timeout(store.waits)?;
    // Closing a file that is refused must not move its log into it.
    connection.set_db_config(DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE, true)?;
    // Nothing is written before the file is known to be this store's, or empty.
    if number(&connection, "PRAGMA user_version")? != store.version {
        // It can only be chosen before the first table, outside a transaction.
        if store.shrinks && number(&connection, "SELECT count(*) FROM sqlite_schema")? == 0 {
            connection.execute_batch("PRAGMA auto_vacuum = INCREMENTAL")?;
        }
        let making = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let version = number(&making, "PRAGMA user_version")?;
        let empty = number(&making, "SELECT count(*) FROM sqlite_schema")? == 0;
        if version == 0 && empty {
            making.execute_batch(store.schema)?;
            making.pragma_update(None, "user_version", store.version)?;
            making.commit()?;
        } else if version != store.version {
            return Err(Unusable::Unreadable(format!(
                "schema version {version}, and this engine reads {}",
                store.version
            )));
        }
    }
    if store.checked {
        let check: String = connection.query_row("PRAGMA quick_check", [], |row| row.get(0))?;
        if check != "ok" {
            return Err(Unusable::Unreadable(check));
        }
    }
    connection.query_row("PRAGMA journal_mode = WAL", [], |_| Ok(()))?;
    connection.execute_batch("PRAGMA synchronous = FULL; PRAGMA foreign_keys = ON;")?;
    connection.set_db_config(DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE, false)?;
    Ok(connection)
}

/// Runs one change, all of it or none, and counts it.
pub fn change<T, E: From<rusqlite::Error>>(
    connection: &mut Connection,
    what: impl FnOnce(&Transaction<'_>) -> Result<T, E>,
) -> Result<T, E> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let done = what(&transaction)?;
    transaction.execute("UPDATE meta SET changes = changes + 1", [])?;
    transaction.commit()?;
    Ok(done)
}

const CHANGES: &str = "SELECT changes FROM meta";

/// How many changes the copy has, if there is one that can be read.
fn copied(path: &Path) -> Option<i64> {
    let copy = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).ok()?;
    number(&copy, CHANGES).ok()
}

/// Replaces the copy with the store as it is, if it has changes that the copy has not. The new copy
/// is made beside the old one and renamed over it, so that there is always a whole one.
pub fn copy(connection: &Connection, data: &Path, store: &Store) -> Result<(), Unusable> {
    let changes = number(connection, CHANGES)?;
    let path = data.join(store.backup);
    if changes == 0 || copied(&path) == Some(changes) {
        return Ok(());
    }
    remove_old_parts(data, store);
    static COPIES: AtomicU64 = AtomicU64::new(0);
    let part = data.join(format!(
        "{}.{}-{}.part",
        store.backup,
        std::process::id(),
        COPIES.fetch_add(1, Ordering::Relaxed)
    ));
    let failed = |error: std::io::Error| Unusable::Failed(format!("{}: {error}", store.backup));
    match std::fs::remove_file(&part) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(failed(error)),
        _ => {}
    }
    let target = part
        .to_str()
        .ok_or_else(|| Unusable::Failed("the data directory is not UTF-8".to_owned()))?;
    let made = connection
        .execute("VACUUM INTO ?1", [target])
        .map_err(Unusable::from)
        .and_then(|_| File::options().write(true).open(&part).map_err(failed))
        .and_then(|file| file.sync_all().map_err(failed))
        .and_then(|()| std::fs::rename(&part, &path).map_err(failed));
    if made.is_err() {
        let _ = std::fs::remove_file(&part);
    } else if let Ok(folder) = File::open(data) {
        // So that the rename itself is on the disk. Not every system allows it.
        let _ = folder.sync_all();
    }
    made
}

/// Removes what a copy that was killed left behind, once no running one can still be making it.
fn remove_old_parts(data: &Path, store: &Store) {
    let Ok(entries) = std::fs::read_dir(data) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let part = name
            .to_str()
            .is_some_and(|n| n.starts_with(store.backup) && n.ends_with(".part"));
        let old = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|at| at.elapsed().ok())
            .is_some_and(|age| age > Duration::from_secs(3600));
        if part && old {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}
