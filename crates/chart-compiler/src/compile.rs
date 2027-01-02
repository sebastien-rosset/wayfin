//! Compiling an exchange set into the chart store (SPEC-0187), of S-57 or S-100 (SPEC-0208).

mod protected;
#[cfg(test)]
mod tests;

use crate::s100::archive::{LIMITS, each_file};
use std::collections::BTreeMap;
use std::fs::File;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use chart::model::{Behind, Header, Staleness};
use database::chart::{Added, ChartError, Charts, MAX_FILE, Protection, Sources};
use engine_api::{ChartImported, ChartOutcome, ChartSigning};

use crate::certificate::INSTALLED;
use crate::s57::crc::crc32;
use crate::s57::{CatalogueEntry, Identity, MAX_BYTES, Read, Refusal, Update, Warning};
use crate::s63::Keys;
use crate::s100::catalogue::read_standalone;
use crate::s100::signature::{self, Certificate, Judged, Signers};
use crate::{s57, s100, s101};

/// Why a cell of the set was not taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// The reader refused it.
    Read(Refusal),
    /// Its base file is not there, or is not a file of the set.
    NoFile,
    /// The stored cell of its name is another agency's.
    OtherAgency,
    /// It is a product other than a chart of S-101.
    Product,
    /// It is encrypted.
    Protected,
    /// It is compressed and does not unpack.
    Compressed,
    /// It is not signed as it has to be (SPEC-0213, SPEC-0218).
    Signature,
    /// It is protected and there are no credentials (SPEC-0218).
    NoCredentials,
    /// It is protected and no permit for it is installed.
    NoPermit,
    /// It was issued after its permit expired.
    Expired,
    /// The keys of its permit do not open it.
    Decrypt,
    /// It is withdrawn without a day, so what is withdrawn cannot be told.
    Undated,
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
    /// The store holds a later cancellation of it, so it is not added.
    Withdrawn,
    /// It was refused.
    Refused {
        /// Why.
        why: Why,
        /// Whether the stored cell was marked behind.
        marked: bool,
    },
    /// The set has updates of it and no base cell, and they brought nothing to the stored one.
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
    /// The ZIP file of a set cannot be unpacked (SPEC-0269).
    Archive(s100::archive::Refused),
    /// A set could not be unpacked here; the file of it may be sound.
    Unpack(String),
    /// The folder has no catalogue that can be read.
    NoCatalogue,
    /// The catalogue is refused.
    Catalogue(Refusal),
    /// The store did not take a cell.
    Store(ChartError),
    /// The catalogue is not signed as it has to be (SPEC-0213).
    Signature,
    /// The installed certificate cannot be read (SPEC-0213).
    Certificate,
}

impl From<ChartError> for CompileError {
    fn from(error: ChartError) -> Self {
        Self::Store(error)
    }
}

const CATALOGUE: &str = "CATALOG.031";
const S100_CATALOGUE: &str = "CATALOG.XML";

/// The encoding of a set's cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Product {
    #[default]
    S57,
    S101,
}

impl Product {
    fn read_cell(
        self,
        bytes: &[u8],
        checksum: Option<u32>,
        updates: &[Update<'_>],
    ) -> Result<Read, Refusal> {
        match self {
            Self::S57 => s57::read_cell(bytes, checksum, updates),
            Self::S101 => s101::read_cell(bytes, checksum, updates),
        }
    }

    fn identity(self, bytes: &[u8], checksum: Option<u32>, name: &str) -> Option<Identity> {
        match self {
            Self::S57 => s57::identity(bytes, checksum),
            Self::S101 => s101::identity(bytes, checksum, name),
        }
    }
}

/// The folders of the set that have a catalogue: this one, or `ENC_ROOT` and `S100_ROOT` in it.
/// A combined set has both, and both are compiled.
fn roots_of(folder: &Path) -> Vec<(PathBuf, Product)> {
    [
        (Product::S57, "ENC_ROOT", CATALOGUE),
        (Product::S101, "S100_ROOT", S100_CATALOGUE),
    ]
    .into_iter()
    .filter_map(|(product, within, catalogue)| {
        [folder.to_owned(), folder.join(within)]
            .into_iter()
            .find(|root| root.join(catalogue).is_file())
            .map(|root| (root, product))
    })
    .collect()
}

/// The bytes of a file the catalogue lists, if it is a file inside the set. One byte more than
/// the reader takes is read of a larger one, so that it is refused and not held whole.
fn read(root: &Path, name: &str) -> Option<Vec<u8>> {
    read_most(root, name, MAX_BYTES)
}

/// As [`read`], reading at most one byte more than `most`.
fn read_most(root: &Path, name: &str, most: usize) -> Option<Vec<u8>> {
    let path = root.join(name).canonicalize().ok()?;
    if !path.starts_with(root.canonicalize().ok()?) || !path.metadata().ok()?.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    let most = u64::try_from(most).ok()? + 1;
    File::open(path)
        .ok()?
        .take(most)
        .read_to_end(&mut bytes)
        .ok()?;
    Some(bytes)
}

/// The most that the records of an archive add to its file: two names and two comments.
const ARCHIVE: usize = 1 << 18;

/// The signature of an S-100 catalogue, beside it.
const CATALOGUE_SIGNATURE: &str = "CATALOG.SIGN";

/// A file of a cell as the catalogue lists it.
struct Listed {
    /// Its name from the root of the set, with `/`.
    file: String,
    checksum: Option<u32>,
    /// Whether the file is a ZIP archive of it (S-100 Part 15).
    compressed: bool,
    /// What the file, unpacked, has to pass, and who signed it (SPEC-0213).
    judged: Judged,
    /// Set for a file of a protected cell (SPEC-0218).
    opened: Option<protected::Held>,
}

/// The bytes of a listed file, unpacked if it is compressed; as [`read_most`] says of one that is
/// not. An archive of more than `most` bytes does not unpack.
fn read_listed(root: &Path, listed: &Listed, most: usize) -> Option<Vec<u8>> {
    read_unchecked(root, listed, most).filter(|bytes| listed.judged.check.passes(bytes))
}

/// As [`read_listed`], whatever the file's signature says.
fn read_unchecked(root: &Path, listed: &Listed, most: usize) -> Option<Vec<u8>> {
    if let Some(held) = &listed.opened {
        return held.plain.clone();
    }
    if !listed.compressed {
        return read_most(root, &listed.file, most);
    }
    // What a stored file of the largest size takes, with the archive's records around it.
    let packed = read_most(root, &listed.file, most.saturating_add(ARCHIVE))?;
    s100::archive::unpack(&packed, most)
}

/// An update to apply, as read from a set: its number, its bytes if they could be, and the
/// checksum it is to have.
type FromSet = (u32, Option<Vec<u8>>, Option<u32>);

/// Reads the updates of a cell, which are all held at once, to no more than `most` bytes
/// together: a few kilobytes of an archive can unpack to very much. One that would take them over
/// is as one that is not there.
fn read_updates<'a>(
    root: &Path,
    updates: impl Iterator<Item = (u32, &'a Listed)>,
    most: usize,
) -> Vec<FromSet> {
    let mut left = most;
    updates
        .map(|(number, listed)| {
            let bytes = read_listed(root, listed, left).filter(|bytes| bytes.len() <= left);
            left -= bytes.as_ref().map_or(0, Vec::len);
            (number, bytes, listed.checksum)
        })
        .collect()
}

/// The files of one cell.
#[derive(Default)]
struct Files {
    product: Product,
    base: Option<Listed>,
    updates: BTreeMap<u32, Listed>,
    /// The day the producer withdrew the cell, as an S-100 catalogue says it without a file.
    withdrawn: Option<(u16, u8, u8)>,
    /// Why nothing of the cell can be read.
    barred: Option<Why>,
    /// What the set rests on is signed by a certificate that is past its date.
    expired: bool,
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
        let Some((name, number)) = numbered(leaf) else {
            continue;
        };
        let name = name.to_owned();
        let listed = Listed {
            file,
            checksum: entry.checksum,
            compressed: false,
            judged: Judged::default(),
            opened: None,
        };
        let cell = cells.entry(name).or_default();
        if number == 0 {
            cell.base = Some(listed);
        } else {
            cell.updates.insert(number, listed);
        }
    }
    protected::without_signature_files(&mut cells);
    cells
}

/// The name and number of a dataset file: its stem and its three digits.
fn numbered(leaf: &str) -> Option<(&str, u32)> {
    let (name, number) = leaf.rsplit_once('.')?;
    if number.len() != 3 || !number.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some((name, number.parse().ok()?))
}

/// The cells of an S-100 catalogue.
fn datasets(listed: Vec<s100::catalogue::Dataset>, signers: &Signers) -> BTreeMap<String, Files> {
    let mut cells: BTreeMap<String, Files> = BTreeMap::new();
    for dataset in listed {
        let leaf = dataset.file.rsplit('/').next().unwrap_or_default();
        let chart = dataset.product == "S-101" || dataset.product.starts_with("INT.IHO.S-101");
        let (name, number) = match numbered(leaf) {
            Some((name, number)) if chart => (name.to_owned(), Some(number)),
            _ => (leaf.to_owned(), None),
        };
        let cell = cells.entry(name).or_default();
        cell.product = Product::S101;
        let Some(number) = number else {
            cell.barred = Some(Why::Product);
            continue;
        };
        if dataset.cancellation {
            match dataset.issued {
                Some(on) => cell.withdrawn = cell.withdrawn.max(Some(on)),
                None => cell.barred = Some(Why::Undated),
            }
            continue;
        }
        let why = dataset.protected.then_some(Why::Protected);
        // An update that cannot be read is as one that is not there.
        let file = match why {
            Some(_) => String::new(),
            None => dataset.file,
        };
        let listed = Listed {
            file,
            checksum: None,
            compressed: dataset.compressed,
            judged: signers.judge(dataset.signature.as_ref()),
            opened: None,
        };
        if number == 0 {
            cell.barred = why.or(cell.barred);
            cell.base = Some(listed);
        } else {
            cell.updates.insert(number, listed);
        }
    }
    cells
}

/// The files of a set that are not cells, by the folder they are in and their name in lower case.
type Others = BTreeMap<(String, String), Listed>;

/// A path of the catalogue as its folder and its name in lower case.
fn split(file: &str) -> (String, String) {
    let (folder, leaf) = file.rsplit_once('/').unwrap_or(("", file));
    (folder.to_owned(), leaf.to_lowercase())
}

/// The files of the catalogue that a feature may name.
fn others(catalogue: &[CatalogueEntry]) -> Others {
    catalogue
        .iter()
        .map(|entry| {
            let file = entry.file.replace('\\', "/");
            let checksum = entry.checksum;
            let listed = Listed {
                file,
                checksum,
                compressed: false,
                judged: Judged::default(),
                opened: None,
            };
            (split(&listed.file), listed)
        })
        .collect()
}

/// Keeps the files that the cell's features name: the set's where it has one that is sound, else
/// the one kept before (SPEC-0200). `folder` is that of the cell's files in the set.
fn keep_files(
    charts: &mut Charts,
    root: &Path,
    cell: &str,
    folder: &str,
    others: &Others,
) -> Result<(), ChartError> {
    let names = charts.referred(cell)?;
    let new = names
        .iter()
        .filter_map(|name| {
            // S-100 may name a file by URI; its catalogue lists it by path.
            let key = match folder {
                "" => split(&s100::catalogue::path(name)).1,
                _ => name.to_lowercase(),
            };
            let listed = others.get(&(folder.to_owned(), key))?;
            let bytes = read_listed(root, listed, MAX_FILE)?;
            let sound =
                bytes.len() <= MAX_FILE && listed.checksum.is_none_or(|sum| sum == crc32(&bytes));
            sound.then(|| (name.clone(), bytes))
        })
        .collect();
    charts.keep_files(cell, &names, &new)
}

/// Marks the stored cell of the name as lacking the update after its last. `newest` is the
/// highest update known to exist, if one later than the stored cell's is. Whether there was a
/// cell to mark.
fn mark(
    charts: &mut Charts,
    name: &str,
    why: Staleness,
    newest: Option<u32>,
) -> Result<bool, ChartError> {
    let Some(stored) = charts.header(name)? else {
        return Ok(false);
    };
    let behind = Behind {
        next: stored.update.saturating_add(1),
        why,
    };
    charts.mark_behind(name, behind, newest.unwrap_or(stored.update))
}

/// The files to keep with a cell: its base and the updates it holds.
fn kept(base: Vec<u8>, updates: Vec<(u32, Option<Vec<u8>>)>, to: u32) -> Sources {
    let held = updates
        .into_iter()
        .filter(|&(number, _)| number <= to)
        .filter_map(|(number, bytes)| Some((number, bytes?)));
    std::iter::once((0, base)).chain(held).collect()
}

/// What applying the later updates of a set to a stored cell came to.
#[derive(Default)]
struct Applied {
    /// What became of the cell, if they brought it further than it was.
    outcome: Option<Outcome>,
    /// Why they stopped short of the last of them.
    why: Option<Staleness>,
    warnings: Vec<Warning>,
}

/// Applies the set's later updates to the files kept of a stored cell.
fn applied(
    charts: &mut Charts,
    root: &Path,
    stored: &Header,
    product: Product,
    later: &[(u32, &Listed)],
    keys: Option<&Keys>,
) -> Result<Applied, ChartError> {
    let mut sources = match charts.sources(&stored.name) {
        Ok(sources) => sources,
        // Damaged files of one cell must not stop the set; the cell is marked instead.
        Err(ChartError::Unreadable(_)) => Sources::new(),
        Err(error) => return Err(error),
    };
    let damaged = Applied {
        why: Some(Staleness::Damaged),
        ..Applied::default()
    };
    let Some(base) = sources.remove(&0) else {
        return Ok(damaged);
    };
    let mut new = read_updates(root, later.iter().copied(), MAX_BYTES);
    // The files kept of a protected cell are as they were received.
    let mut protection = charts.protection(&stored.name)?;
    if protection.is_none() {
        // What was received encrypted cannot be kept beside plain files, nor be written plain.
        for ((_, bytes, _), (_, listed)) in new.iter_mut().zip(later) {
            if listed.opened.is_some() {
                *bytes = None;
            }
        }
    }
    let (base_plain, plain) = match &protection {
        Some(_) => {
            let keys = keys.as_ref();
            let Some(base_plain) = keys.and_then(|keys| keys.kept(&stored.name, &base)) else {
                return Ok(damaged);
            };
            let plain: Sources = sources
                .iter()
                .filter_map(|(&number, bytes)| Some((number, keys?.kept(&stored.name, bytes)?)))
                .collect();
            (base_plain, plain)
        }
        None => (base.clone(), sources.clone()),
    };
    let held = plain
        .range(..=stored.update)
        .map(|(&number, bytes)| Update {
            number,
            bytes: Some(bytes),
            checksum: None,
        });
    let updates: Vec<Update<'_>> = held
        .chain(new.iter().map(|(number, bytes, checksum)| Update {
            number: *number,
            bytes: bytes.as_deref(),
            checksum: *checksum,
        }))
        .collect();
    // A base that no longer reads cannot take updates.
    let Ok(Read { mut cell, warnings }) = product.read_cell(&base_plain, None, &updates) else {
        return Ok(damaged);
    };
    let why = cell.header().behind.map(|behind| behind.why);
    let to = cell.header().update;
    if to <= stored.update {
        return Ok(Applied {
            outcome: None,
            why,
            warnings,
        });
    }
    // What the stored cell was built from still counts.
    cell.set_signing(
        later
            .iter()
            .filter(|(number, _)| *number <= to)
            .map(|(_, listed)| signing_of(product, listed))
            .fold(stored.signing, together),
    );
    for (number, bytes, _) in new {
        let listed = later.iter().find(|(one, _)| *one == number);
        let held = listed.and_then(|(_, listed)| listed.opened.as_ref());
        if let Some(held) = held.filter(|_| bytes.is_some()) {
            protection = protected::later_of(protection, held.permit.clone());
        }
        if let Some(bytes) = protected::kept_as(held, bytes) {
            sources.insert(number, bytes);
        }
    }
    sources.retain(|&number, _| number <= to);
    sources.insert(0, base);
    let added = match &protection {
        Some(permit) => charts.add_protected(&cell, &sources, permit)?,
        None => charts.add(&cell, &sources)?,
    };
    let outcome = match added {
        Added::Replaced => Outcome::Replaced,
        Added::New => Outcome::Added,
        Added::Older { marked } => Outcome::Older { marked },
        Added::Cancelled => Outcome::Withdrawn,
    };
    Ok(Applied {
        outcome: Some(outcome),
        why,
        warnings,
    })
}

/// What the updates of a cell without its base do to the stored one: they are applied to it, they
/// withdraw it, or they show that it is old.
fn updates_only(
    charts: &mut Charts,
    root: &Path,
    name: String,
    files: &Files,
    keys: Option<&Keys>,
) -> Result<Entry, ChartError> {
    let identities: Vec<(u32, Option<Identity>)> = files
        .updates
        .iter()
        .map(|(&number, listed)| {
            let identity = read_listed(root, listed, MAX_BYTES)
                .and_then(|b| files.product.identity(&b, listed.checksum, &name));
            (number, identity)
        })
        .collect();
    let stored = charts.header(&name)?;
    // Another producer's cell of the same name cannot be cancelled by this one.
    let cancelled = identities
        .iter()
        .filter_map(|(_, identity)| identity.as_ref())
        .find(|identity| {
            identity.edition == 0 && stored.as_ref().is_none_or(|s| s.agency == identity.agency)
        });
    if let Some(cancelled) = cancelled
        && charts.cancel(&name, cancelled.agency, cancelled.issued)?
    {
        return Ok(entry(name, Outcome::Removed));
    }
    let Some(stored) = stored else {
        return Ok(entry(name, Outcome::UpdatesOnly { marked: false }));
    };
    let (mut new_edition, mut later) = (false, Vec::new());
    for ((number, identity), listed) in identities.iter().zip(files.updates.values()) {
        match identity {
            Some(identity) if identity.agency != stored.agency || identity.edition == 0 => {}
            Some(identity) if identity.edition > stored.edition => new_edition = true,
            Some(identity) if identity.edition < stored.edition => {}
            // Of this edition, or not to be read, which may be of this edition.
            _ if *number > stored.update => later.push((*number, listed)),
            _ => {}
        }
    }
    // Before the updates are applied, so that the cell is never without the mark in between.
    let mut marked = new_edition && mark(charts, &name, Staleness::NewEdition, None)?;
    let newest = later.last().map(|&(number, _)| number);
    let done = if later.is_empty() {
        Applied::default()
    } else {
        applied(charts, root, &stored, files.product, &later, keys)?
    };
    // What the cell still lacks of this set.
    let reached = charts.header(&name)?.map_or(0, |header| header.update);
    if !new_edition && newest.is_some_and(|newest| newest > reached) {
        let why = done.why.unwrap_or(Staleness::Missing);
        marked = mark(charts, &name, why, newest)?;
    }
    let behind = match done.outcome {
        Some(_) => charts.reported(&name)?.and_then(|header| header.behind),
        None => None,
    };
    Ok(Entry {
        outcome: done.outcome.unwrap_or(Outcome::UpdatesOnly { marked }),
        name,
        behind,
        warnings: done.warnings,
    })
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
    // A file that was issued too late says nothing against the stored cell.
    let marked = why != Why::Expired && mark(charts, &name, Staleness::Damaged, None)?;
    Ok(entry(name, Outcome::Refused { why, marked }))
}

fn compile_cell(
    charts: &mut Charts,
    root: &Path,
    name: String,
    files: &Files,
    keys: Option<&Keys>,
) -> Result<Entry, ChartError> {
    if files.product == Product::S57 && named_as_s101(&name) {
        return Ok(entry(name, NOT_THIS_PRODUCT));
    }
    // A withdrawal holds whatever else the set says of the cell.
    let removed = match files.withdrawn {
        Some(on) => charts.cancel(&name, 0, on)?,
        None => false,
    };
    let listed = files.base.is_some() || !files.updates.is_empty() || files.barred.is_some();
    if files.withdrawn.is_some() && !listed {
        let outcome = if removed {
            Outcome::Removed
        } else {
            Outcome::Cancelled
        };
        return Ok(entry(name, outcome));
    }
    let mut done = compile_listed(charts, root, name, files, keys)?;
    if matches!(done.outcome, Outcome::Added | Outcome::Replaced) {
        done.warnings.extend(signed(files));
        // Updates that are verified do not make the cell they were applied to so.
        let unverified = charts
            .header(&done.name)?
            .is_some_and(|header| header.signing == ChartSigning::Unverified);
        if unverified && !done.warnings.contains(&Warning::Unverified) {
            done.warnings.push(Warning::Unverified);
        }
    }
    // The removal is not passed over in silence when nothing took the cell's place.
    Ok(
        if removed && !matches!(done.outcome, Outcome::Added | Outcome::Replaced) {
            entry(done.name, Outcome::Removed)
        } else {
            done
        },
    )
}

/// The refusal of an S-57 cell that is named as an S-101 one. The stored cell is not marked: the
/// file says nothing of it.
const NOT_THIS_PRODUCT: Outcome = Outcome::Refused {
    why: Why::Product,
    marked: false,
};

/// Whether the name is that of an S-101 dataset: `101` and the producer's two letters. An S-57
/// cell's begins with the letters. An S-57 set is not signed, so it must not take such a name.
fn named_as_s101(name: &str) -> bool {
    name.starts_with("101")
}

/// What is to be said of who signed a cell's files.
fn signed(files: &Files) -> impl Iterator<Item = Warning> {
    let any = |holds: fn(&Judged) -> bool| {
        let mut listed = files.base.iter().chain(files.updates.values());
        listed.any(|one| holds(&one.judged))
    };
    let unverified = any(|judged| judged.unverified).then_some(Warning::Unverified);
    let expired =
        (files.expired || any(|judged| judged.expired)).then_some(Warning::CertificateExpired);
    unverified.into_iter().chain(expired)
}

/// The certificate that the user installed in the data directory, if one is there.
fn anchor(data: &Path) -> Result<Option<Certificate>, CompileError> {
    match std::fs::read(data.join(INSTALLED)) {
        Ok(bytes) => signature::installed(&bytes)
            .map(Some)
            .ok_or(CompileError::Certificate),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        // One that cannot be read is not one that was never installed.
        Err(_) => Err(CompileError::Certificate),
    }
}

/// The certificates of an S-100 set, once its catalogue has passed (SPEC-0213).
fn signers(
    root: &Path,
    catalogue: &[u8],
    listed: &s100::catalogue::Catalogue,
    data: &Path,
) -> Result<(Signers, bool), CompileError> {
    let installed = anchor(data)?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    let standalone = read(root, CATALOGUE_SIGNATURE).and_then(|bytes| read_standalone(&bytes).ok());
    let own = match &standalone {
        Some(found) => {
            Signers::new(installed.as_ref(), &found.certificates, now).judge(Some(&found.signature))
        }
        None => Signers::new(installed.as_ref(), &[], now).judge(None),
    };
    if !own.check.passes(catalogue) {
        return Err(CompileError::Signature);
    }
    let signers = Signers::new(installed.as_ref(), &listed.certificates, now);
    // What the whole set rests on: its catalogue, and the files that any of its cells may name.
    let expired = own.expired
        || listed
            .support
            .iter()
            .any(|file| signers.judge(file.signature.as_ref()).expired);
    Ok((signers, expired))
}

/// What one listed file says of who signed its cell: an S-101 file and one of a protected cell
/// (S-63) are signed, an S-57 file is not.
fn signing_of(product: Product, listed: &Listed) -> ChartSigning {
    if product == Product::S57 && listed.opened.is_none() {
        ChartSigning::NotSigned
    } else if listed.judged.unverified {
        ChartSigning::Unverified
    } else {
        ChartSigning::Verified
    }
}

/// That of a cell built from files of both: only files that agree keep what they say.
fn together(one: ChartSigning, other: ChartSigning) -> ChartSigning {
    if one == other {
        one
    } else {
        ChartSigning::Unverified
    }
}

/// What becomes of a cell from the files the set has of it.
fn compile_listed(
    charts: &mut Charts,
    root: &Path,
    name: String,
    files: &Files,
    keys: Option<&Keys>,
) -> Result<Entry, ChartError> {
    if let Some(why) = files.barred {
        return refused(charts, name, why);
    }
    let Some(base) = &files.base else {
        return updates_only(charts, root, name, files, keys);
    };
    let Some(bytes) = read_listed(root, base, MAX_BYTES) else {
        let why = match read_unchecked(root, base, MAX_BYTES) {
            // Over the size, of which only the start was read.
            Some(bytes) if bytes.len() > MAX_BYTES => Why::Read(Refusal::TooLarge),
            Some(_) => Why::Signature,
            None if base.compressed && read(root, &base.file).is_some() => Why::Compressed,
            None => Why::NoFile,
        };
        return refused(charts, name, why);
    };
    let held = read_updates(
        root,
        files
            .updates
            .iter()
            .map(|(&number, listed)| (number, listed)),
        MAX_BYTES,
    );
    let updates: Vec<Update<'_>> = held
        .iter()
        .map(|(number, bytes, checksum)| Update {
            number: *number,
            bytes: bytes.as_deref(),
            checksum: *checksum,
        })
        .collect();
    match files.product.read_cell(&bytes, base.checksum, &updates) {
        Ok(Read { mut cell, warnings }) => {
            let reached = cell.header().update;
            cell.set_signing(
                files
                    .updates
                    .range(..=reached)
                    .map(|(_, listed)| signing_of(files.product, listed))
                    .fold(signing_of(files.product, base), together),
            );
            let header = cell.header();
            let (name, mut behind) = (header.name.clone(), header.behind);
            if files.product == Product::S57 && named_as_s101(&name) {
                return Ok(entry(name, NOT_THIS_PRODUCT));
            }
            let update = header.update;
            let held: Vec<(u32, Option<Vec<u8>>)> = held
                .into_iter()
                .map(|(number, bytes, _)| {
                    let as_held = files.updates.get(&number).and_then(|l| l.opened.as_ref());
                    (number, protected::kept_as(as_held, bytes))
                })
                .collect();
            let as_held = base.opened.as_ref();
            let bytes = protected::kept_as(as_held, Some(bytes)).unwrap_or_default();
            let sources = kept(bytes, held, update);
            let added = match as_held.and_then(|held| held.permit.as_ref()) {
                Some(permit) => charts.add_protected(&cell, &sources, permit),
                None => charts.add(&cell, &sources),
            };
            let outcome = match added {
                Ok(Added::New) => Outcome::Added,
                Ok(Added::Replaced) => Outcome::Replaced,
                Ok(Added::Older { marked }) => Outcome::Older { marked },
                Ok(Added::Cancelled) => Outcome::Withdrawn,
                // Another agency's cell is not marked for what this one says.
                Err(ChartError::OtherAgency) => Outcome::Refused {
                    why: Why::OtherAgency,
                    marked: false,
                },
                Err(error) => return Err(error),
            };
            // The store may know of an update that this set does not.
            if matches!(outcome, Outcome::Added | Outcome::Replaced) {
                behind = charts.reported(&name)?.and_then(|stored| stored.behind);
            }
            Ok(Entry {
                name,
                outcome,
                behind,
                warnings,
            })
        }
        Err(Refusal::Cancelled) => {
            // The base beside the cancellation says whose edition is withdrawn.
            let header = files
                .product
                .read_cell(&bytes, base.checksum, &[])
                .ok()
                .map(|read| read.cell.header().clone());
            let issued = header.as_ref().map(|h| (h.agency, h.issued));
            let withdrawn = header.map(|h| (h.agency, h.edition));
            let stored = charts
                .header(&name)?
                .map(|header| (header.agency, header.edition));
            if let (Some((theirs, edition)), Some((ours, stored))) = (withdrawn, stored) {
                if theirs != ours {
                    let why = Why::OtherAgency;
                    return Ok(entry(name, Outcome::Refused { why, marked: false }));
                }
                if stored > edition {
                    return Ok(entry(name, Outcome::Cancelled));
                }
            }
            // The day of the cancelling file, else of the base that it withdraws.
            let cancelled = files.updates.values().find_map(|listed| {
                read_listed(root, listed, MAX_BYTES)
                    .and_then(|b| files.product.identity(&b, listed.checksum, &name))
                    .filter(|identity| identity.edition == 0)
            });
            let on = cancelled.map(|c| (c.agency, c.issued)).or(issued);
            let removed = match on {
                Some((agency, on)) => charts.cancel(&name, agency, on)?,
                None => charts.remove(&name)?,
            };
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
    let mut report = Report { cells: Vec::new() };
    compile_each(folder, data, &mut |entry| report.cells.push(entry))?;
    Ok(report)
}

/// As [`compile`], but hands over each cell's entry as soon as the cell is done.
///
/// # Errors
///
/// As [`compile`].
pub fn compile_each(
    folder: &Path,
    data: &Path,
    then: &mut dyn FnMut(Entry),
) -> Result<(), CompileError> {
    // A set as its publisher gives it, in one file (SPEC-0269).
    let unpacked;
    let folder = if folder.is_file() {
        unpacked = Unpacked::of(folder, data)?;
        unpacked.folder.as_path()
    } else {
        folder
    };
    let roots = roots_of(folder);
    if roots.is_empty() {
        return Err(CompileError::NoCatalogue);
    }
    // Every catalogue is read before any cell is stored.
    let sets = roots
        .into_iter()
        .map(|(root, product)| Set::open(root, product, data))
        .collect::<Result<Vec<_>, _>>()?;
    let mut charts = Charts::open(data)?;
    let mut listings = vec![folder.to_owned()];
    for set in &sets {
        listings.push(set.root.clone());
        if set.root.ends_with("ENC_ROOT") {
            listings.extend(set.root.parent().map(Path::to_owned));
        }
    }
    for set in sets {
        set.compile(&mut charts, data, then)?;
    }
    listings.sort();
    listings.dedup();
    for root in listings {
        mark_listed(&mut charts, &root)?;
    }
    Ok(())
}

/// Marks the stored protected cells that the product listing of the set says are out of date
/// (SPEC-0218). The listing is not signed: it only ever adds a warning.
fn mark_listed(charts: &mut Charts, root: &Path) -> Result<(), ChartError> {
    use crate::s63::products;
    let Some(bytes) = read_most(root, "INFO/PRODUCTS.TXT", products::LONGEST_LISTING) else {
        return Ok(());
    };
    for listed in products::read(&bytes) {
        if charts.protection(&listed.cell)?.is_none() {
            continue;
        }
        let Some(stored) = charts.header(&listed.cell)? else {
            continue;
        };
        let cancelled = listed.edition == 0;
        let newer_edition = listed.edition > stored.edition;
        let newer_update = listed.edition == stored.edition && listed.update > stored.update;
        if cancelled || newer_edition || newer_update {
            let newest = newer_update.then_some(listed.update);
            mark(charts, &listed.cell, Staleness::Listed, newest)?;
        }
    }
    Ok(())
}

/// What the folders that sets are unpacked into begin with.
const UNPACKING: &str = "unpacking-";

/// A set unpacked beside the store, and removed when the compiler is done with it. A lock beside
/// the folder is held meanwhile, so that what a compiler that was killed left is told apart.
struct Unpacked {
    folder: PathBuf,
    _held: std::fs::File,
}

impl Unpacked {
    fn of(archive: &Path, data: &Path) -> Result<Self, CompileError> {
        let unwritten = |error: std::io::Error| CompileError::Unpack(error.to_string());
        sweep(data);
        let mut file = std::fs::File::open(archive).map_err(unwritten)?;
        let name = format!("{UNPACKING}{}", std::process::id());
        let lock = std::fs::File::create(data.join(format!("{name}.lock"))).map_err(unwritten)?;
        lock.lock().map_err(unwritten)?;
        let unpacked = Self {
            folder: data.join(name),
            _held: lock,
        };
        let folder = &unpacked.folder;
        std::fs::create_dir_all(folder).map_err(unwritten)?;
        let mut failed = None;
        let read = each_file(&mut file, LIMITS, &mut |name, bytes| {
            let path = folder.join(name);
            path.parent()
                .map_or(Ok(()), std::fs::create_dir_all)
                .and_then(|()| std::fs::write(&path, bytes))
                .inspect_err(|error| failed = Some(error.to_string()))
        });
        match (read, failed) {
            (_, Some(why)) => Err(CompileError::Unpack(why)),
            (Err(refused), None) => Err(CompileError::Archive(refused)),
            (Ok(()), None) => Ok(unpacked),
        }
    }
}

impl Drop for Unpacked {
    fn drop(&mut self) {
        // What cannot be removed stays, and is removed another time.
        let _ = std::fs::remove_dir_all(&self.folder);
        let _ = std::fs::remove_file(self.folder.with_extension("lock"));
    }
}

/// Removes what compilers that were killed left unpacked.
fn sweep(data: &Path) {
    let Ok(entries) = std::fs::read_dir(data) else {
        return;
    };
    for entry in entries.flatten() {
        let folder = entry.path();
        let ours = entry.file_name().to_string_lossy().starts_with(UNPACKING);
        if !(ours && folder.is_dir()) {
            continue;
        }
        let lock = folder.with_extension("lock");
        if std::fs::File::create(&lock).is_ok_and(|file| file.try_lock().is_ok()) {
            let _ = std::fs::remove_dir_all(&folder);
            let _ = std::fs::remove_file(&lock);
        }
    }
}

/// One exchange set as its catalogue lists it.
struct Set {
    root: PathBuf,
    product: Product,
    cells: BTreeMap<String, Files>,
    others: Others,
}

impl Set {
    fn open(root: PathBuf, product: Product, data: &Path) -> Result<Self, CompileError> {
        // The files that are not cells are found beside a cell's in S-57, and anywhere in S-100.
        let (cells, others) = match product {
            Product::S57 => {
                let catalogue = read(&root, CATALOGUE).ok_or(CompileError::NoCatalogue)?;
                let catalogue = s57::read_catalogue(&catalogue).map_err(CompileError::Catalogue)?;
                let others = others(&catalogue);
                (cells(catalogue), others)
            }
            Product::S101 => {
                let bytes = read(&root, S100_CATALOGUE).ok_or(CompileError::NoCatalogue)?;
                let catalogue =
                    s100::catalogue::read_catalogue(&bytes).map_err(CompileError::Catalogue)?;
                let (signers, expired) = signers(&root, &bytes, &catalogue, data)?;
                let others = catalogue
                    .support
                    .into_iter()
                    .map(|support| {
                        let (_, name) = split(&support.file);
                        let listed = Listed {
                            file: support.file,
                            checksum: None,
                            compressed: support.compressed,
                            judged: signers.judge(support.signature.as_ref()),
                            opened: None,
                        };
                        ((String::new(), name), listed)
                    })
                    .collect();
                let mut cells = datasets(catalogue.datasets, &signers);
                for files in cells.values_mut() {
                    files.expired = expired;
                }
                (cells, others)
            }
        };
        Ok(Self {
            root,
            product,
            cells,
            others,
        })
    }

    fn compile(
        self,
        charts: &mut Charts,
        data: &Path,
        then: &mut dyn FnMut(Entry),
    ) -> Result<(), CompileError> {
        // Read when the first protected cell is met.
        let mut keys: Option<Keys> = None;
        for (name, mut files) in self.cells {
            let folder = files
                .base
                .iter()
                .chain(files.updates.values())
                .filter(|_| self.product == Product::S57)
                .map(|listed| split(&listed.file).0)
                .next()
                .unwrap_or_default();
            let protected = files.product == Product::S57
                && protected::is_protected(charts, &self.root, &name, &files)?;
            let refusal = if protected {
                let keys = keys.get_or_insert_with(|| Keys::read(data));
                protected::open(&self.root, &name, &mut files, keys)
            } else {
                None
            };
            match refusal {
                // The updates that were issued in time still apply to the stored cell.
                Some(Why::Expired)
                    if !files.updates.is_empty() && charts.header(&name)?.is_some() =>
                {
                    files.base = None;
                }
                Some(why) => files.barred = Some(why),
                None => {}
            }
            let was_protected = !protected && charts.protection(&name)?.is_some();
            let mut entry = compile_cell(charts, &self.root, name, &files, keys.as_ref())?;
            if was_protected && entry.outcome == Outcome::Replaced {
                entry.warnings.push(Warning::ReplacedProtected);
            }
            if matches!(entry.outcome, Outcome::Added | Outcome::Replaced) {
                keep_files(charts, &self.root, &entry.name, &folder, &self.others)?;
            }
            then(entry);
        }
        Ok(())
    }
}

/// The entry as `engine-api` gives it.
#[must_use]
pub fn imported(entry: &Entry) -> ChartImported {
    let outcome = match entry.outcome {
        Outcome::Added => ChartOutcome::Added,
        Outcome::Replaced => ChartOutcome::Replaced,
        Outcome::Older { marked } => ChartOutcome::Older { marked },
        Outcome::Removed => ChartOutcome::Removed,
        Outcome::Cancelled => ChartOutcome::Cancelled,
        Outcome::Withdrawn => ChartOutcome::Withdrawn,
        Outcome::Refused { why, marked } => ChartOutcome::Refused {
            marked,
            why: format!("{why:?}"),
        },
        Outcome::UpdatesOnly { marked } => ChartOutcome::UpdatesOnly { marked },
    };
    ChartImported {
        name: entry.name.clone(),
        outcome,
        behind: entry.behind,
        warnings: entry.warnings.iter().map(|w| format!("{w:?}")).collect(),
    }
}
