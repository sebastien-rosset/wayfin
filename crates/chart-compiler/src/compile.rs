//! Compiling an exchange set into the chart store (SPEC-0187).

#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::fs::File;
use std::io::Read as _;
use std::path::{Path, PathBuf};

use chart::model::{Behind, Staleness};
use database::chart::{Added, ChartError, Charts};

use crate::s57::{
    CatalogueEntry, MAX_BYTES, Read, Refusal, Update, Warning, read_catalogue, read_cell,
};

/// Why a cell of the set was not taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// The reader refused it.
    Read(Refusal),
    /// Its base file is not there, or is not a file of the set.
    NoFile,
    /// The stored cell of its name is another agency's.
    OtherAgency,
}

/// What became of one cell of the set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// It is new to the store.
    Added,
    /// It took the place of the stored one.
    Replaced,
    /// The stored cell is newer.
    Older {
        /// Whether that one was marked behind for what this one says.
        marked: bool,
    },
    /// It is cancelled, and the stored cell was removed.
    Removed,
    /// It is cancelled, and there was nothing to remove: no cell, or one of a later edition.
    Cancelled,
    /// It was refused.
    Refused {
        /// Why.
        why: Why,
        /// Whether the stored cell was marked behind.
        marked: bool,
    },
    /// The set has updates of it and no base cell, so they cannot be applied.
    UpdatesOnly {
        /// Whether the stored cell was marked behind, as they are newer than it.
        marked: bool,
    },
}

/// One cell of the set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Its name.
    pub name: String,
    /// What became of it.
    pub outcome: Outcome,
    /// Set when what was read lacks an update.
    pub behind: Option<Behind>,
    /// What the reader warned of.
    pub warnings: Vec<Warning>,
}

/// What became of a set, one entry for each cell in the order of their names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    /// The cells.
    pub cells: Vec<Entry>,
}

impl Report {
    /// Whether any cell was refused or left behind.
    #[must_use]
    pub fn failed(&self) -> bool {
        self.cells.iter().any(|entry| {
            entry.behind.is_some()
                || matches!(
                    entry.outcome,
                    Outcome::Refused { .. }
                        | Outcome::Older { marked: true }
                        | Outcome::UpdatesOnly { marked: true }
                )
        })
    }
}

/// Why nothing, or not all, of a set was compiled.
#[derive(Debug)]
pub enum CompileError {
    /// The folder has no catalogue that can be read.
    NoCatalogue,
    /// The catalogue is refused.
    Catalogue(Refusal),
    /// The store did not take a cell.
    Store(ChartError),
}

impl From<ChartError> for CompileError {
    fn from(error: ChartError) -> Self {
        Self::Store(error)
    }
}

const CATALOGUE: &str = "CATALOG.031";

/// The folder of the set that has its catalogue: this one, or `ENC_ROOT` in it.
fn root_of(folder: &Path) -> Option<PathBuf> {
    [folder.to_owned(), folder.join("ENC_ROOT")]
        .into_iter()
        .find(|root| root.join(CATALOGUE).is_file())
}

/// The bytes of a file the catalogue lists, if it is a file inside the set. One byte more than
/// the reader takes is read of a larger one, so that it is refused and not held whole.
fn read(root: &Path, name: &str) -> Option<Vec<u8>> {
    let path = root.join(name).canonicalize().ok()?;
    if !path.starts_with(root.canonicalize().ok()?) || !path.metadata().ok()?.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    let most = u64::try_from(MAX_BYTES).ok()? + 1;
    File::open(path)
        .ok()?
        .take(most)
        .read_to_end(&mut bytes)
        .ok()?;
    Some(bytes)
}

/// A file of a cell as the catalogue lists it.
struct Listed {
    /// Its name from the root of the set, with `/`.
    file: String,
    checksum: Option<u32>,
}

/// The files of one cell.
#[derive(Default)]
struct Files {
    base: Option<Listed>,
    updates: BTreeMap<u32, Listed>,
}

/// The cells of a catalogue: files with the same name and a number of three digits.
fn cells(catalogue: Vec<CatalogueEntry>) -> BTreeMap<String, Files> {
    let mut cells: BTreeMap<String, Files> = BTreeMap::new();
    for entry in catalogue {
        let file = entry.file.replace('\\', "/");
        let leaf = file.rsplit('/').next().unwrap_or_default();
        // It lists itself, and its name looks like that of an update.
        if leaf.eq_ignore_ascii_case(CATALOGUE) {
            continue;
        }
        let Some((name, number)) = leaf.rsplit_once('.') else {
            continue;
        };
        if number.len() != 3 || !number.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let (Ok(number), name) = (number.parse::<u32>(), name.to_owned()) else {
            continue;
        };
        let listed = Listed {
            file,
            checksum: entry.checksum,
        };
        let cell = cells.entry(name).or_default();
        if number == 0 {
            cell.base = Some(listed);
        } else {
            cell.updates.insert(number, listed);
        }
    }
    cells
}

/// Marks the stored cell of the name as lacking the update after its last, unless it is already
/// known to have a new edition. Whether there was one to mark.
fn mark(charts: &mut Charts, name: &str, why: Staleness) -> Result<bool, ChartError> {
    let Some(stored) = charts.header(name)? else {
        return Ok(false);
    };
    if stored
        .behind
        .is_some_and(|b| b.why == Staleness::NewEdition)
    {
        return Ok(true);
    }
    let behind = Behind {
        next: stored.update.saturating_add(1),
        why,
    };
    charts.mark_behind(name, behind)
}

fn entry(name: String, outcome: Outcome) -> Entry {
    Entry {
        name,
        outcome,
        behind: None,
        warnings: Vec::new(),
    }
}

fn refused(charts: &mut Charts, name: String, why: Why) -> Result<Entry, ChartError> {
    let marked = mark(charts, &name, Staleness::Damaged)?;
    Ok(entry(name, Outcome::Refused { why, marked }))
}

fn compile_cell(
    charts: &mut Charts,
    root: &Path,
    name: String,
    files: &Files,
) -> Result<Entry, ChartError> {
    let Some(base) = &files.base else {
        let newest = files.updates.keys().next_back().copied();
        let older = charts
            .header(&name)?
            .is_some_and(|stored| newest.is_some_and(|newest| newest > stored.update));
        let marked = older && mark(charts, &name, Staleness::Missing)?;
        return Ok(entry(name, Outcome::UpdatesOnly { marked }));
    };
    let Some(bytes) = read(root, &base.file) else {
        return refused(charts, name, Why::NoFile);
    };
    let held: Vec<(u32, Option<Vec<u8>>, Option<u32>)> = files
        .updates
        .iter()
        .map(|(&number, listed)| (number, read(root, &listed.file), listed.checksum))
        .collect();
    let updates: Vec<Update<'_>> = held
        .iter()
        .map(|(number, bytes, checksum)| Update {
            number: *number,
            bytes: bytes.as_deref(),
            checksum: *checksum,
        })
        .collect();
    match read_cell(&bytes, base.checksum, &updates) {
        Ok(Read { cell, warnings }) => {
            let header = cell.header();
            let (name, behind) = (header.name.clone(), header.behind);
            let outcome = match charts.add(&cell) {
                Ok(Added::New) => Outcome::Added,
                Ok(Added::Replaced) => Outcome::Replaced,
                Ok(Added::Older { marked }) => Outcome::Older { marked },
                // Another agency's cell is not marked for what this one says.
                Err(ChartError::OtherAgency) => Outcome::Refused {
                    why: Why::OtherAgency,
                    marked: false,
                },
                Err(error) => return Err(error),
            };
            Ok(Entry {
                name,
                outcome,
                behind,
                warnings,
            })
        }
        Err(Refusal::Cancelled) => {
            // The base beside the cancellation says which edition is withdrawn.
            let withdrawn = read_cell(&bytes, base.checksum, &[])
                .ok()
                .map(|read| read.cell.header().edition);
            let stored = charts.header(&name)?.map(|header| header.edition);
            let later = stored.zip(withdrawn).is_some_and(|(s, w)| s > w);
            let removed = !later && charts.remove(&name)?;
            let outcome = if removed {
                Outcome::Removed
            } else {
                Outcome::Cancelled
            };
            Ok(entry(name, outcome))
        }
        Err(why) => refused(charts, name, Why::Read(why)),
    }
}

/// Compiles the exchange set in `folder` into the chart store of the data directory `data`, one
/// cell at a time, each in one change of the store.
///
/// # Errors
///
/// There is no catalogue to read, or the store cannot be used. What was stored before an error
/// stays.
pub fn compile(folder: &Path, data: &Path) -> Result<Report, CompileError> {
    let root = root_of(folder).ok_or(CompileError::NoCatalogue)?;
    let catalogue = read(&root, CATALOGUE).ok_or(CompileError::NoCatalogue)?;
    let catalogue = read_catalogue(&catalogue).map_err(CompileError::Catalogue)?;
    let mut charts = Charts::open(data)?;
    let cells = cells(catalogue)
        .into_iter()
        .map(|(name, files)| compile_cell(&mut charts, &root, name, &files))
        .collect::<Result<_, _>>()?;
    Ok(Report { cells })
}
