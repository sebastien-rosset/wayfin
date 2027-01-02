//! NOAA's catalogue of charts, and the jobs that fetch the charts of an area or by name
//! (SPEC-0285).

#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use chart::catalogue;
use engine_api::{
    Area, CatalogueCell, ChartCatalogue, ChartCell, ChartImportError, ChartOutcome, Installation,
    Stop,
};

use super::{CHART_SETS, FRESH, Files, Outcome};
use crate::download::{Failed, file};
use crate::inputs::computer_clock;

/// The catalogue's file in a data directory.
const CATALOGUE: &str = "chart-catalogue.xml";
/// Where the server has it.
const PUBLISHED: &str = "ENCProdCat.xml";
/// About the bytes of the catalogue.
pub(super) const CATALOGUE_BYTES: u64 = 11_000_000;
/// The most a cell's file may be; NOAA's largest had 1.8 million bytes on 2026-12-31.
const MOST_CELL: u64 = 64 << 20;

/// What of the catalogue a job is for.
#[derive(Debug, Clone, Copy)]
pub(super) enum Selection<'a> {
    Area(&'a Area),
    Named(&'a [String]),
}

impl Selection<'_> {
    /// The cells of the catalogue that are chosen, and the names it does not have.
    fn of<'c>(&self, catalogue: &'c ChartCatalogue) -> (Vec<&'c CatalogueCell>, Vec<String>) {
        match *self {
            Self::Area(area) => {
                let met = catalogue
                    .cells
                    .iter()
                    .filter(|cell| catalogue::meets(&cell.coverage, area));
                (met.collect(), Vec::new())
            }
            Self::Named(names) => {
                let wanted: BTreeSet<&str> = names.iter().map(String::as_str).collect();
                let (mut found, mut missing) = (Vec::new(), Vec::new());
                for name in wanted {
                    let at = catalogue
                        .cells
                        .binary_search_by(|cell| cell.name.as_str().cmp(name));
                    match at.ok().and_then(|at| catalogue.cells.get(at)) {
                        Some(cell) => found.push(cell),
                        None => missing.push(name.to_owned()),
                    }
                }
                (found, missing)
            }
        }
    }
}

/// NOAA's number as a producing agency (IHO S-62).
const NOAA: u16 = 550;

/// Says of each cell whether it is among the installed ones, and which installed cells of NOAA's
/// the catalogue does not have in force.
pub(crate) fn mark(catalogue: &mut ChartCatalogue, installed: &[ChartCell]) {
    let installed: BTreeMap<&str, &ChartCell> = installed
        .iter()
        .map(|cell| (cell.name.as_str(), cell))
        .collect();
    for cell in &mut catalogue.cells {
        cell.installed = match installed.get(cell.name.as_str()) {
            None => Installation::NotInstalled,
            Some(held)
                if held.behind.is_some()
                    || (held.edition, held.update) < (cell.edition, cell.update) =>
            {
                Installation::Older
            }
            Some(_) => Installation::Current,
        };
    }
    let published: BTreeSet<&str> = catalogue.cells.iter().map(|c| c.name.as_str()).collect();
    catalogue.withdrawn = installed
        .values()
        .filter(|held| held.agency == NOAA && !published.contains(held.name.as_str()))
        .map(|held| held.name.clone())
        .collect();
}

/// The catalogue a data directory holds; none before the first download.
///
/// # Errors
///
/// When the file cannot be read or is not a catalogue.
pub(crate) fn held(data: &Path) -> Result<Option<ChartCatalogue>, String> {
    let path = data.join(CATALOGUE);
    match std::fs::metadata(&path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        _ => read_catalogue(&path).map(Some),
    }
}

fn read_catalogue(path: &Path) -> Result<ChartCatalogue, String> {
    let unread = |error: std::io::Error| format!("{}: {error}", path.display());
    let length = std::fs::metadata(path).map_err(unread)?.len();
    if length > catalogue::MAX_CATALOGUE_BYTES as u64 {
        return Err(catalogue::CatalogueRefused::TooLarge.to_string());
    }
    let bytes = std::fs::read(path).map_err(unread)?;
    catalogue::read(&bytes).map_err(|error| error.to_string())
}

/// The cells of the chosen ones that are to be fetched.
fn due(chosen: Vec<&CatalogueCell>) -> Vec<&CatalogueCell> {
    chosen
        .into_iter()
        .filter(|cell| cell.installed != Installation::Current)
        .collect()
}

/// The cells of the chart store; none before a chart was added.
fn installed(data: &Path) -> Result<Vec<ChartCell>, String> {
    crate::charts::Charts::open(data)
        .and_then(|charts| engine_api::ChartRead::installed(&charts))
        .map_err(|error| error.to_string())
}

/// The bytes still to fetch for a selection, once the catalogue is held.
pub(super) fn size(catalogue: &ChartCatalogue, selection: Selection<'_>) -> u64 {
    total(&due(selection.of(catalogue).0))
}

fn total(cells: &[&CatalogueCell]) -> u64 {
    cells
        .iter()
        .fold(0, |sum, cell| sum.saturating_add(cell.size))
}

/// The held catalogue with what is installed marked.
pub(crate) fn marked(data: &Path) -> Result<Option<ChartCatalogue>, String> {
    let Some(mut catalogue) = held(data)? else {
        return Ok(None);
    };
    mark(&mut catalogue, &installed(data)?);
    Ok(Some(catalogue))
}

/// Whether what is at a path is older than a day, or not there.
fn stale(path: &Path) -> bool {
    std::fs::metadata(path)
        .and_then(|file| file.modified())
        .ok()
        .and_then(|written| now().duration_since(written).ok())
        .is_none_or(|age| age >= FRESH)
}

/// The computer's time.
fn now() -> SystemTime {
    UNIX_EPOCH + Duration::from_millis(u64::try_from(computer_clock()).unwrap_or(0))
}

/// Tells progress while a file comes: at each mebibyte, and while nothing is there yet.
fn throttled<'a>(mut told: impl FnMut() -> bool + 'a) -> impl FnMut(u64, u64) -> bool + 'a {
    let mut said = None;
    move |there, _| there > 0 && said.replace(there >> 20) == Some(there >> 20) || told()
}

impl Files<'_> {
    /// Where charts are fetched from, and whether only over HTTPS.
    fn server(&self) -> (String, bool) {
        #[cfg(test)]
        if let Some(from) = &self.from {
            return (from.clone(), false);
        }
        (CHART_SETS.to_owned(), true)
    }

    /// Fetches the catalogue, unless the server's is the one held.
    pub(super) fn chart_catalogue(
        &self,
        progress: &mut dyn FnMut(usize, usize) -> bool,
    ) -> Outcome {
        let (from, https) = self.server();
        self.replace_whole(
            &format!("{from}/{PUBLISHED}"),
            https,
            &self.data.join(CATALOGUE),
            catalogue::MAX_CATALOGUE_BYTES as u64,
            &|new| read_catalogue(new).map(|_| true),
            progress,
        )
    }

    /// Fetches the file at an address in place of the held one, unless the server's is the one
    /// held. The held one is replaced only by a file that `check` reads and wants.
    pub(super) fn replace_whole(
        &self,
        address: &str,
        https: bool,
        held: &Path,
        most: u64,
        check: &dyn Fn(&Path) -> Result<bool, String>,
        progress: &mut dyn FnMut(usize, usize) -> bool,
    ) -> Outcome {
        let into = file::beside(held, ".new");
        let (held_tag, new_tag) = (file::beside(held, ".tag"), file::beside(&into, ".tag"));
        let known = held
            .exists()
            .then(|| std::fs::read_to_string(&held_tag).ok())
            .flatten();
        let got = file::get_file(
            &crate::download::agent(https),
            address,
            &into,
            known.as_deref(),
            most,
            &mut throttled(|| progress(0, 1)),
        );
        match got {
            Ok(file::Got::Unchanged) => {
                // What cannot be written here is asked about again, which costs little.
                let _ = File::options()
                    .write(true)
                    .open(held)
                    .and_then(|file| file.set_modified(now()));
            }
            Ok(file::Got::File(_)) => {
                let wanted = check(&into);
                if wanted == Ok(true)
                    && let Err(error) = std::fs::rename(&into, held)
                {
                    return Outcome::Short(format!("{}: {error}", held.display()));
                }
                match wanted {
                    // Without its tag the next run fetches it again, which only costs the data.
                    Ok(true) => {
                        if std::fs::rename(&new_tag, &held_tag).is_err() {
                            let _ = std::fs::remove_file(&held_tag);
                        }
                    }
                    unwanted => {
                        let _ = std::fs::remove_file(&into);
                        let _ = std::fs::remove_file(&new_tag);
                        if let Err(why) = unwanted {
                            return Outcome::Short(why);
                        }
                    }
                }
            }
            Err(Failed::Stopped) => return Outcome::Stopped,
            Err(why) => return Outcome::Short(why.to_string()),
        }
        progress(1, 1);
        Outcome::Complete
    }

    /// Fetches and compiles the cells of a selection that are not current.
    pub(super) fn cells(
        &self,
        selection: Selection<'_>,
        budget: Option<u64>,
        progress: &mut dyn FnMut(usize, usize) -> bool,
    ) -> Outcome {
        // Why what is held may be out of date.
        let mut old = None;
        if stale(&self.data.join(CATALOGUE)) {
            let fetched = if budget.is_some_and(|budget| budget < CATALOGUE_BYTES) {
                Outcome::Short("the catalogue is over the budget of this connection".to_owned())
            } else {
                self.chart_catalogue(&mut |_, _| progress(0, 0))
            };
            match fetched {
                Outcome::Stopped => return Outcome::Stopped,
                // One that is held serves for what it says is due.
                Outcome::Short(why) if self.data.join(CATALOGUE).exists() => old = Some(why),
                Outcome::Short(why) | Outcome::Refused(why) => return Outcome::Short(why),
                // Only an email job waits like that.
                Outcome::Complete | Outcome::Later(_) => {}
            }
        }
        let catalogue = match marked(&self.data) {
            Ok(Some(catalogue)) => catalogue,
            Ok(None) => return Outcome::Short("no chart catalogue is held".to_owned()),
            Err(why) => return Outcome::Short(why),
        };
        let (chosen, missing) = selection.of(&catalogue);
        let due = due(chosen);
        let bytes = total(&due);
        if budget.is_some_and(|budget| bytes > budget) {
            return Outcome::Short(format!(
                "the charts are {} MB, over the budget of this connection",
                bytes.div_ceil(1_000_000)
            ));
        }
        let folder = self.data.join("charts-incoming");
        if let Err(error) = std::fs::create_dir_all(&folder) {
            return Outcome::Short(format!("{}: {error}", folder.display()));
        }
        let mut refused = None;
        for (at, cell) in due.iter().enumerate() {
            if !progress(at, due.len()) {
                return Outcome::Stopped;
            }
            match self.cell(&folder, &cell.name, &mut || progress(at, due.len())) {
                Ok(()) => {}
                Err(Fetched::Cell(why)) => {
                    refused.get_or_insert(format!("{}: {why}", cell.name));
                }
                Err(Fetched::Run(outcome)) => return outcome,
            }
        }
        progress(due.len(), due.len());
        // Done against an old catalogue is not known to be done.
        match refused.or(old) {
            Some(why) => Outcome::Short(why),
            None if missing.is_empty() => Outcome::Complete,
            None => Outcome::Refused(format!("NOAA does not publish: {}", missing.join(", "))),
        }
    }

    /// Fetches one cell and compiles it.
    fn cell(
        &self,
        folder: &Path,
        name: &str,
        go_on: &mut dyn FnMut() -> bool,
    ) -> Result<(), Fetched> {
        let (from, https) = self.server();
        let into = folder.join(format!("{name}.zip"));
        let got = file::get_file(
            &crate::download::agent(https),
            &format!("{from}/{name}.zip"),
            &into,
            None,
            MOST_CELL,
            &mut throttled(&mut *go_on),
        );
        match got {
            Ok(_) => {}
            Err(Failed::Stopped) => return Err(Fetched::Run(Outcome::Stopped)),
            Err(why @ Failed::Status(404)) => return Err(Fetched::Cell(why.to_string())),
            Err(why) => return Err(Fetched::Run(Outcome::Short(why.to_string()))),
        }
        let stop = Stop::default();
        let mut library =
            crate::charts::library::Library::new(&self.data, self.compiler().as_deref());
        let added = library.add_set_watched(
            &into,
            &mut |_| {
                if !go_on() {
                    stop.stop();
                }
            },
            &stop,
        );
        let ended = match added {
            Ok(cells) => cells
                .into_iter()
                .find_map(|cell| match cell.outcome {
                    ChartOutcome::Refused { why, .. } => Some(Fetched::Cell(why)),
                    _ => None,
                })
                .map_or(Ok(()), Err),
            Err(ChartImportError::Cancelled { .. }) => Err(Fetched::Run(Outcome::Stopped)),
            Err(error @ ChartImportError::NotAnExchangeSet(_)) => {
                Err(Fetched::Cell(error.to_string()))
            }
            Err(error) => Err(Fetched::Run(Outcome::Short(error.to_string()))),
        };
        // A file that stays is fetched over another time.
        let _ = std::fs::remove_file(&into);
        let _ = std::fs::remove_file(file::beside(&into, ".tag"));
        ended
    }

    /// The compiler the tests give; the one beside the program otherwise.
    pub(super) fn compiler(&self) -> Option<PathBuf> {
        #[cfg(test)]
        return self.compiler.clone();
        #[cfg(not(test))]
        None
    }
}

/// What kept a cell from being added: something of the cell, so the others go on, or something
/// that ends the run.
enum Fetched {
    Cell(String),
    Run(Outcome),
}
