//! The chart store (SPEC-0187): the cells that `chart-compiler` writes, with the pieces of their
//! features under an R*-tree.

pub mod mbtiles;
#[cfg(test)]
mod tests;

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read as _, Write as _};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use chart::model::{Behind, Cell, Class, Code, Header, Signing, Staleness, Value};
use chart::pieces::{
    Piece, Shape, Topology, decode, decode_runs, edge_line, edge_quality, encode, encode_runs,
    pieces, qualities, runs,
};
use chart::record::{self, Record};
use chart::tiles::{self, Address, Tile};
use engine_api::{Area, RasterChart};
use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use route::extent::{check_area, spans};
use rusqlite::{Connection, OptionalExtension, Row, params};

use crate::store::{self, Store, Unusable};

/// The store's file in the data directory.
pub const FILE: &str = "charts.db";

const STORE: Store = Store {
    file: FILE,
    // None is made: the store can be compiled again from the cells.
    backup: "charts.db.backup",
    // 2: piles, marine farms, oil barriers and log ponds have classes of their own.
    // 3: cancellations are kept.
    // 4: the files of each cell are kept.
    // 5: so are the text and picture files that its features name.
    // 6: a dredged area with no charted depth has the depth taken for it.
    // 7: a feature has its S-101 names, and what its S-57 cell wrote.
    // 8: each dredged area has the shallowest depth area beside it.
    // 9: a protected cell has its data server and its permit's last day.
    // 10: a cell says whether who signed it was established.
    // 11: raster charts and their tiles.
    // 12: the shared edges of each cell are kept.
    // 15: the vector tiles of each cell are kept.
    version: 15,
    shrinks: true,
    checked: true,
    waits: store::BUSY,
    schema: "
        CREATE TABLE meta(changes INTEGER NOT NULL);
        INSERT INTO meta VALUES (0);
        -- A value of three states is NULL when absent and -1 when unknown.
        CREATE TABLE cell(
            id INTEGER PRIMARY KEY,
            name TEXT NOT NULL UNIQUE,
            agency INTEGER NOT NULL,
            edition INTEGER NOT NULL,
            updated INTEGER NOT NULL,
            year INTEGER NOT NULL,
            month INTEGER NOT NULL,
            day INTEGER NOT NULL,
            behind_next INTEGER,
            behind_why TEXT,
            usage INTEGER,
            scale INTEGER,
            vertical_datum INTEGER,
            sounding_datum INTEGER,
            -- The highest update of the edition that is known to exist.
            newest INTEGER NOT NULL,
            -- Who signed it: 0 nobody, 1 verified, 2 not established.
            signing INTEGER NOT NULL,
            -- Of a protected cell (SPEC-0218), whose kept files are as they were received: the
            -- data server of its permit and the permit's last day.
            permit_server TEXT,
            permit_year INTEGER,
            permit_month INTEGER,
            permit_day INTEGER);
        -- The latest day on which a producer is known to have withdrawn a cell.
        CREATE TABLE cancelled(
            name TEXT NOT NULL,
            agency INTEGER NOT NULL,
            year INTEGER NOT NULL,
            month INTEGER NOT NULL,
            day INTEGER NOT NULL,
            PRIMARY KEY (name, agency)) WITHOUT ROWID;
        -- The files the cell was read from, compressed: 0 is the base, then its updates.
        CREATE TABLE source(
            cell INTEGER NOT NULL REFERENCES cell(id),
            number INTEGER NOT NULL,
            bytes BLOB NOT NULL,
            PRIMARY KEY (cell, number)) WITHOUT ROWID;
        -- The text and picture files that the cell's features name (SPEC-0200), compressed. Kept
        -- by the cell's name, so that replacing the cell keeps them.
        CREATE TABLE file(
            cell TEXT NOT NULL,
            name TEXT NOT NULL COLLATE NOCASE,
            bytes BLOB NOT NULL,
            PRIMARY KEY (cell, name)) WITHOUT ROWID;
        CREATE TABLE feature(
            cell INTEGER NOT NULL REFERENCES cell(id),
            place INTEGER NOT NULL,
            class TEXT NOT NULL,
            record BLOB NOT NULL,
            PRIMARY KEY (cell, place)) WITHOUT ROWID;
        CREATE TABLE piece(
            id INTEGER PRIMARY KEY,
            cell INTEGER NOT NULL,
            place INTEGER NOT NULL,
            shape BLOB NOT NULL,
            quality BLOB NOT NULL);
        CREATE INDEX piece_feature ON piece(cell, place);
        -- The edges that lines and areas run along, each once, and who runs along them
        -- (SPEC-0272).
        CREATE TABLE edge(
            cell INTEGER NOT NULL,
            number INTEGER NOT NULL,
            shape BLOB NOT NULL,
            -- How good its positions are (QUAPOS), where the cell says (SPEC-0296).
            position INTEGER,
            PRIMARY KEY (cell, number)) WITHOUT ROWID;
        CREATE TABLE boundary(
            cell INTEGER NOT NULL,
            place INTEGER NOT NULL,
            runs BLOB NOT NULL,
            PRIMARY KEY (cell, place)) WITHOUT ROWID;
        CREATE VIRTUAL TABLE box USING rtree_i32(id, west, east, south, north);
        -- The vector display tiles of each cell (ADR-0006, SPEC-0322), compressed.
        CREATE TABLE vtile(
            cell INTEGER NOT NULL,
            zoom INTEGER NOT NULL,
            x INTEGER NOT NULL,
            y INTEGER NOT NULL,
            bytes BLOB NOT NULL,
            PRIMARY KEY (cell, zoom, x, y)) WITHOUT ROWID;
        CREATE TABLE raster(
            number TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            scale INTEGER,
            south REAL NOT NULL,
            north REAL NOT NULL,
            west REAL NOT NULL,
            east REAL NOT NULL,
            min_zoom INTEGER NOT NULL,
            max_zoom INTEGER NOT NULL) WITHOUT ROWID;
        CREATE TABLE tile(
            number TEXT NOT NULL,
            zoom INTEGER NOT NULL,
            x INTEGER NOT NULL,
            y INTEGER NOT NULL,
            picture BLOB NOT NULL,
            PRIMARY KEY (number, zoom, x, y));",
};

/// The most one stored vector tile may unpack to.
const MAX_TILE: u64 = 1 << 26;

/// The vector tiles of a cell (SPEC-0322).
pub type CellTiles = BTreeMap<Address, Tile>;

/// The tiles of a raster chart, by zoom, x and y.
pub type Tiles = BTreeMap<(u8, u32, u32), Vec<u8>>;

/// The files a cell was read from: 0 is the base file, the others its updates.
pub type Sources = BTreeMap<u32, Vec<u8>>;

/// The most one kept file may unpack to, so that a damaged store cannot take all the memory.
const MAX_SOURCE: u64 = 1 << 28;

/// The most bytes of a text or picture file that is kept (SPEC-0200).
pub const MAX_FILE: usize = 1 << 22;

/// The S-101 attributes whose value names a file, wherever they are nested.
const NAMES_A_FILE: [&str; 2] = ["fileReference", "pictorialRepresentation"];

/// Whether the value of the attribute of the code names a file.
fn names_a_file(code: &Code) -> bool {
    let Code::Name(path) = code else {
        return false;
    };
    let last = path.rsplit('.').next().unwrap_or(path);
    let plain = last.split('[').next().unwrap_or(last);
    NAMES_A_FILE.contains(&plain)
}

/// The text and picture files of a cell, by name.
pub type Files = BTreeMap<String, Vec<u8>>;

fn pack(bytes: &[u8]) -> Result<Vec<u8>, ChartError> {
    let mut packer = GzEncoder::new(Vec::new(), Compression::default());
    packer
        .write_all(bytes)
        .and_then(|()| packer.finish())
        .map_err(|_| damaged("source"))
}

fn unpack(packed: &[u8], most: u64) -> Result<Vec<u8>, ChartError> {
    let mut bytes = Vec::new();
    GzDecoder::new(packed)
        .take(most + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| damaged("source"))?;
    if bytes.len() as u64 > most {
        return Err(damaged("source"));
    }
    Ok(bytes)
}

/// Why the chart store did not do what was asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChartError {
    /// The file, or a value in it, cannot be read. Nothing is written to such a file.
    Unreadable(String),
    /// The database failed.
    Failed(String),
    /// The stored cell of that name is another agency's.
    OtherAgency,
    /// The area asked for is not one.
    BadArea,
    /// The area holds more features than were allowed for.
    TooMany,
}

/// What [`Charts::add`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Added {
    /// There was no cell of that name.
    New,
    /// It took the place of the stored one.
    Replaced,
    /// The stored cell is newer and stays.
    Older {
        /// Whether it was marked behind for what the older one says.
        marked: bool,
    },
    /// Its producer has since withdrawn the cell, and it is not added.
    Cancelled,
}

/// A feature from the store.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    /// The name of its cell.
    pub cell: String,
    /// Where it is among the features of its cell, from 0.
    pub place: usize,
    /// What it is.
    pub class: Class,
    /// All but its geometry.
    pub record: Record,
    /// Its pieces: those asked for, in the order of the feature.
    pub pieces: Vec<Piece>,
}

/// All of one cell.
#[derive(Debug, Clone, PartialEq)]
pub struct WholeCell {
    /// Its features with their pieces.
    pub features: Vec<Found>,
    /// The edges they share.
    pub topology: Topology,
}

/// The permit that a protected cell was last opened by (SPEC-0218).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Protection {
    /// The data server that issued it, or empty.
    pub server: String,
    /// Its last day.
    pub expires: (u16, u8, u8),
}

/// The chart store of one data directory.
#[derive(Debug)]
pub struct Charts {
    connection: Connection,
}

impl From<rusqlite::Error> for ChartError {
    fn from(error: rusqlite::Error) -> Self {
        match error {
            // A stored value that is not of the kind or size the store writes.
            rusqlite::Error::InvalidColumnType(..)
            | rusqlite::Error::IntegralValueOutOfRange(..)
            | rusqlite::Error::FromSqlConversionFailure(..) => Self::Unreadable(error.to_string()),
            other => Unusable::from(other).into(),
        }
    }
}

impl From<Unusable> for ChartError {
    fn from(unusable: Unusable) -> Self {
        match unusable {
            Unusable::Unreadable(why) => Self::Unreadable(why),
            Unusable::Busy(why) | Unusable::Failed(why) => Self::Failed(why),
        }
    }
}

/// A saved value that is not what the store writes.
fn damaged(what: &str) -> ChartError {
    ChartError::Unreadable(format!("a saved {what} is not valid"))
}

/// The names the reasons to be behind are stored by.
const WHY: [(Staleness, &str); 8] = [
    (Staleness::Missing, "missing"),
    (Staleness::Sequence, "sequence"),
    (Staleness::Checksum, "checksum"),
    (Staleness::Damaged, "damaged"),
    (Staleness::OtherCell, "other cell"),
    (Staleness::NewEdition, "new edition"),
    // Never written: it is said of a cell as it is read.
    (Staleness::PermitExpired, "permit expired"),
    (Staleness::Listed, "listed"),
];

fn why_name(why: Staleness) -> &'static str {
    WHY.iter()
        .find(|(one, _)| *one == why)
        .map_or("damaged", |(_, name)| name)
}

fn stored<T: Copy + Into<i64>>(value: &Value<T>) -> Option<i64> {
    match value {
        Value::Absent => None,
        Value::Unknown => Some(-1),
        Value::Given(given) => Some((*given).into()),
    }
}

fn loaded<T: TryFrom<i64>>(stored: Option<i64>) -> Result<Value<T>, ChartError> {
    match stored {
        None => Ok(Value::Absent),
        Some(-1) => Ok(Value::Unknown),
        Some(given) => T::try_from(given)
            .map(Value::Given)
            .map_err(|_| damaged("header")),
    }
}

/// The kinds of signing, each stored as its place here.
const SIGNING: [Signing; 3] = [Signing::NotSigned, Signing::Verified, Signing::Unverified];

const CELLS: &str = "SELECT name, agency, edition, updated, year, month, day, behind_next, \
                     behind_why, usage, scale, vertical_datum, sounding_datum, permit_year, permit_month, \
                     permit_day, signing FROM cell";

fn header_of(row: &Row<'_>) -> Result<Header, ChartError> {
    let behind = match (
        row.get::<_, Option<u32>>(7)?,
        row.get::<_, Option<String>>(8)?,
    ) {
        (None, None) => None,
        (Some(next), Some(why)) => Some(Behind {
            next,
            why: WHY
                .iter()
                .find(|(_, name)| *name == why)
                .ok_or_else(|| damaged("header"))?
                .0,
        }),
        _ => return Err(damaged("header")),
    };
    Ok(Header {
        name: row.get(0)?,
        agency: row.get(1)?,
        edition: row.get(2)?,
        update: row.get(3)?,
        issued: (row.get(4)?, row.get(5)?, row.get(6)?),
        behind,
        usage: loaded(row.get(9)?)?,
        scale: loaded(row.get(10)?)?,
        vertical_datum: loaded(row.get(11)?)?,
        sounding_datum: loaded(row.get(12)?)?,
        signing: SIGNING
            .iter()
            .copied()
            .nth(row.get::<_, u8>(16)?.into())
            .ok_or_else(|| damaged("header"))?,
    })
}

/// The header as a client is told it (SPEC-0218): a protected cell whose permit has expired is
/// reported as behind, unless something else already says that it is.
fn seen(row: &Row<'_>, today: (u16, u8, u8)) -> Result<Header, ChartError> {
    let mut header = header_of(row)?;
    let year: Option<u16> = row.get(13)?;
    let expired = match year {
        Some(year) => (year, row.get(14)?, row.get(15)?) < today,
        None => false,
    };
    if expired && header.behind.is_none() {
        header.behind = Some(Behind {
            next: header.update.saturating_add(1),
            why: Staleness::PermitExpired,
        });
    }
    Ok(header)
}

/// The day that many days from now, by the system's clock, as year, month and day.
#[must_use]
pub fn day_after(days: u64) -> (u16, u8, u8) {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    civil(seconds / 86_400 + days)
}

/// The date of the day that many days after 1970-01-01 (Howard Hinnant's `civil_from_days`).
#[must_use]
pub fn civil(days: u64) -> (u16, u8, u8) {
    let z = days + 719_468;
    let era = z / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + u64::from(month <= 2);
    (
        u16::try_from(year).unwrap_or(u16::MAX),
        u8::try_from(month).unwrap_or(1),
        u8::try_from(day).unwrap_or(1),
    )
}

fn seen_in(
    connection: &Connection,
    name: &str,
    today: (u16, u8, u8),
) -> Result<Option<Header>, ChartError> {
    let mut statement = connection.prepare(&format!("{CELLS} WHERE name = ?1"))?;
    let mut rows = statement.query([name])?;
    rows.next()?.map(|row| seen(row, today)).transpose()
}

fn header_in(connection: &Connection, name: &str) -> Result<Option<Header>, ChartError> {
    let mut statement = connection.prepare(&format!("{CELLS} WHERE name = ?1"))?;
    let mut rows = statement.query([name])?;
    rows.next()?.map(header_of).transpose()
}

/// Marks the stored cell, unless it is known to have a new edition and this says something else,
/// and notes the highest update known to exist.
fn set_behind(
    connection: &Connection,
    name: &str,
    behind: Behind,
    known: u32,
) -> Result<bool, ChartError> {
    Ok(connection.execute(
        "UPDATE cell SET newest = max(newest, ?4), \
         behind_next = iif(behind_why IS ?5 AND ?3 IS NOT ?5, behind_next, ?2), \
         behind_why = iif(behind_why IS ?5 AND ?3 IS NOT ?5, behind_why, ?3) \
         WHERE name = ?1",
        params![
            name,
            behind.next,
            why_name(behind.why),
            known,
            why_name(Staleness::NewEdition)
        ],
    )? > 0)
}

/// The highest update that a header says exists.
fn known_to(header: &Header) -> u32 {
    match header.behind {
        Some(behind) if behind.why != Staleness::NewEdition => header.update.max(behind.next),
        _ => header.update,
    }
}

/// Writes the permit of a protected cell.
fn protect(
    connection: &Connection,
    name: &str,
    permit: Option<&Protection>,
) -> Result<(), ChartError> {
    if let Some(permit) = permit {
        connection.execute(
            "UPDATE cell SET permit_server = ?2, permit_year = ?3, permit_month = ?4, \
             permit_day = ?5 WHERE name = ?1",
            params![
                name,
                permit.server,
                permit.expires.0,
                permit.expires.1,
                permit.expires.2
            ],
        )?;
    }
    Ok(())
}

fn delete_files(connection: &Connection, cell: &str) -> Result<(), ChartError> {
    connection.execute("DELETE FROM file WHERE cell = ?1", [cell])?;
    Ok(())
}

fn delete(connection: &Connection, name: &str) -> Result<bool, ChartError> {
    let id: Option<i64> = connection
        .query_row("SELECT id FROM cell WHERE name = ?1", [name], |row| {
            row.get(0)
        })
        .optional()?;
    let Some(id) = id else {
        return Ok(false);
    };
    for sql in [
        "DELETE FROM box WHERE id IN (SELECT id FROM piece WHERE cell = ?1)",
        "DELETE FROM piece WHERE cell = ?1",
        "DELETE FROM edge WHERE cell = ?1",
        "DELETE FROM boundary WHERE cell = ?1",
        "DELETE FROM vtile WHERE cell = ?1",
        "DELETE FROM feature WHERE cell = ?1",
        "DELETE FROM source WHERE cell = ?1",
        "DELETE FROM cell WHERE id = ?1",
    ] {
        connection.execute(sql, [id])?;
    }
    Ok(true)
}

/// Whether the producer withdrew the cell on or after the day it was issued. A later issue is the
/// producer's newer word and ends the cancellation.
fn withdrawn(connection: &Connection, header: &Header) -> Result<bool, ChartError> {
    let on: Option<(u16, u8, u8)> = connection
        .query_row(
            "SELECT year, month, day FROM cancelled WHERE name = ?1 AND agency = ?2",
            params![header.name, header.agency],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?;
    match on {
        Some(on) if header.issued <= on => Ok(true),
        Some(_) => {
            connection.execute(
                "DELETE FROM cancelled WHERE name = ?1 AND agency = ?2",
                params![header.name, header.agency],
            )?;
            Ok(false)
        }
        None => Ok(false),
    }
}

fn insert(
    connection: &Connection,
    cell: &Cell,
    header: &Header,
    newest: u32,
    sources: &Sources,
) -> Result<(), ChartError> {
    connection.execute(
        "INSERT INTO cell(name, agency, edition, updated, year, month, day, behind_next, \
         behind_why, usage, scale, vertical_datum, sounding_datum, newest, signing) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
        params![
            header.name,
            header.agency,
            header.edition,
            header.update,
            header.issued.0,
            header.issued.1,
            header.issued.2,
            header.behind.map(|b| b.next),
            header.behind.map(|b| why_name(b.why)),
            stored(&header.usage),
            stored(&header.scale),
            stored(&header.vertical_datum),
            stored(&header.sounding_datum),
            newest,
            SIGNING
                .iter()
                .zip(0_u8..)
                .find(|(one, _)| **one == header.signing)
                .map(|(_, number)| number),
        ],
    )?;
    let id = connection.last_insert_rowid();
    let mut source_row =
        connection.prepare("INSERT INTO source(cell, number, bytes) VALUES (?1, ?2, ?3)")?;
    for (number, bytes) in sources {
        source_row.execute(params![id, number, pack(bytes)?])?;
    }
    let mut feature_row = connection
        .prepare("INSERT INTO feature(cell, place, class, record) VALUES (?1,?2,?3,?4)")?;
    let mut piece_row = connection
        .prepare("INSERT INTO piece(cell, place, shape, quality) VALUES (?1,?2,?3,?4)")?;
    let mut box_row = connection
        .prepare("INSERT INTO box(id, west, east, south, north) VALUES (?1,?2,?3,?4,?5)")?;
    let mut boundary_row =
        connection.prepare("INSERT INTO boundary(cell, place, runs) VALUES (?1,?2,?3)")?;
    let mut edge_row = connection.prepare(
        "INSERT OR IGNORE INTO edge(cell, number, shape, position) VALUES (?1,?2,?3,?4)",
    )?;
    let mut edges = BTreeSet::new();
    for (place, feature) in cell.features().iter().enumerate() {
        let Some(runs) = runs(feature) else {
            continue;
        };
        let at = i64::try_from(place).map_err(|_| damaged("place"))?;
        boundary_row.execute(params![id, at, encode_runs(&runs)])?;
        edges.extend(runs.iter().flatten().map(|used| used.edge));
    }
    for edge in edges {
        let shape = encode(&Shape::Line(edge_line(cell, edge)));
        edge_row.execute(params![id, edge, shape, edge_quality(cell, edge)])?;
    }
    let taken = cell.depths_taken();
    let beside = cell.water_beside();
    for (place, feature) in cell.features().iter().enumerate() {
        let mut values = feature.values.clone();
        if let Some(Some(depth)) = taken.get(place) {
            values.depth_taken = Value::Given(*depth);
        }
        if let Some(Some(depth)) = beside.get(place) {
            values.depth_beside = Value::Given(*depth);
        }
        let place = i64::try_from(place).map_err(|_| damaged("place"))?;
        let record = Record {
            id: feature.id,
            source: feature.source.clone(),
            name: feature.name.clone(),
            values,
            attributes: feature.attributes.clone(),
            written: feature.written.clone(),
            links: feature.links.clone(),
            qualities: qualities(cell, feature),
        };
        feature_row.execute(params![
            id,
            place,
            feature.class.name(),
            record::encode(&record)
        ])?;
        for piece in pieces(cell, feature) {
            let Some(bounds) = piece.shape.bounds() else {
                continue;
            };
            piece_row.execute(params![
                id,
                place,
                encode(&piece.shape),
                record::encode_quality(&piece.quality)
            ])?;
            box_row.execute(params![
                connection.last_insert_rowid(),
                bounds.west,
                bounds.east,
                bounds.south,
                bounds.north
            ])?;
        }
    }
    Ok(())
}

fn insert_tiles(connection: &Connection, name: &str, tiles: &CellTiles) -> Result<(), ChartError> {
    let mut row = connection.prepare(
        "INSERT INTO vtile(cell, zoom, x, y, bytes) \
         VALUES ((SELECT id FROM cell WHERE name = ?1), ?2, ?3, ?4, ?5)",
    )?;
    for (at, tile) in tiles {
        row.execute(params![
            name,
            at.zoom,
            at.x,
            at.y,
            pack(&tiles::encode(tile))?
        ])?;
    }
    Ok(())
}

fn piece_of(shape: &[u8], quality: &[u8]) -> Result<Piece, ChartError> {
    Ok(Piece {
        shape: decode(shape).ok_or_else(|| damaged("shape"))?,
        quality: record::decode_quality(quality).ok_or_else(|| damaged("quality"))?,
    })
}

fn class_of(name: Option<&str>) -> Result<Class, ChartError> {
    name.and_then(Class::from_name)
        .ok_or_else(|| damaged("class"))
}

/// A feature without its pieces, from the values of its row.
fn found(
    cell: &str,
    place: usize,
    class: Option<&str>,
    record: Option<&[u8]>,
) -> Result<Found, ChartError> {
    Ok(Found {
        cell: cell.to_owned(),
        place,
        class: class_of(class)?,
        record: record
            .and_then(record::decode)
            .ok_or_else(|| damaged("feature"))?,
        pieces: Vec::new(),
    })
}

/// Degrees in the units of the boxes, rounded outwards.
fn units(south: f64, north: f64, west: f64, east: f64) -> [i64; 4] {
    [
        (west * 1e7).floor() as i64,
        (east * 1e7).ceil() as i64,
        (south * 1e7).floor() as i64,
        (north * 1e7).ceil() as i64,
    ]
}

/// See [`Charts::find`] and [`Charts::read`].
fn find_in(
    view: &Connection,
    area: &Area,
    classes: Option<&[Class]>,
    also: &[Class],
    limit: usize,
) -> Result<Vec<Found>, ChartError> {
    check_area(area).map_err(|_| ChartError::BadArea)?;
    let mut count = 0;
    let mut features: BTreeMap<(String, usize), (Found, BTreeMap<i64, Piece>)> = BTreeMap::new();
    let mut statement = view.prepare(
        "SELECT c.name, p.place, p.id, f.class, p.shape, p.quality, f.record \
         FROM box b JOIN piece p ON p.id = b.id \
         JOIN feature f ON f.cell = p.cell AND f.place = p.place \
         JOIN cell c ON c.id = p.cell \
         WHERE b.east >= ?1 AND b.west <= ?2 AND b.north >= ?3 AND b.south <= ?4",
    )?;
    for span in spans(area) {
        let [west, east, south, north] = units(span.south, span.north, span.west, span.east);
        let mut rows = statement.query(params![west, east, south, north])?;
        while let Some(row) = rows.next()? {
            let class = row.get_ref(3)?.as_str().ok();
            // Whether it is one of those asked for, which count towards the limit.
            let mut asked = true;
            if let Some(wanted) = classes {
                let class = class_of(class)?;
                asked = wanted.contains(&class);
                if !asked && !also.contains(&class) {
                    continue;
                }
            }
            let place = usize::try_from(row.get::<_, i64>(1)?).map_err(|_| damaged("place"))?;
            let shape: Vec<u8> = row.get(4)?;
            let quality: Vec<u8> = row.get(5)?;
            let piece = piece_of(&shape, &quality)?;
            let (_, pieces) = match features.entry((row.get(0)?, place)) {
                Entry::Occupied(known) => known.into_mut(),
                Entry::Vacant(new) => {
                    let record = row.get_ref(6)?.as_blob().ok();
                    count += usize::from(asked);
                    if count > limit {
                        return Err(ChartError::TooMany);
                    }
                    let one = found(&new.key().0, place, class, record)?;
                    new.insert((one, BTreeMap::new()))
                }
            };
            pieces.insert(row.get(2)?, piece);
        }
    }
    Ok(features
        .into_values()
        .map(|(mut one, pieces)| {
            one.pieces = pieces.into_values().collect();
            one
        })
        .collect())
}

fn delete_raster(change: &Connection, number: &str) -> Result<bool, ChartError> {
    change.execute("DELETE FROM tile WHERE number = ?1", [number])?;
    Ok(change.execute("DELETE FROM raster WHERE number = ?1", [number])? > 0)
}

fn insert_raster(change: &Connection, chart: &RasterChart) -> Result<(), rusqlite::Error> {
    let bounds = &chart.bounds;
    change.execute(
        "INSERT INTO raster VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            chart.number,
            chart.name,
            chart.scale,
            bounds.south,
            bounds.north,
            bounds.west,
            bounds.east,
            chart.min_zoom,
            chart.max_zoom
        ],
    )?;
    Ok(())
}

impl Charts {
    /// Opens the store of the data directory, making an empty one when there is none.
    ///
    /// # Errors
    ///
    /// The file is of another version or cannot be read, or the database failed.
    pub fn open(data: &Path) -> Result<Self, ChartError> {
        Ok(Self {
            connection: store::open(data, &STORE)?,
        })
    }

    /// Another pair once anything in the store has been changed, by this connection or another.
    ///
    /// # Errors
    ///
    /// The database failed.
    pub fn revision(&self) -> Result<(i64, i64), ChartError> {
        // The first moves with the commits of other connections, the second with the rows that
        // this one changes.
        let read = "SELECT data_version, total_changes() FROM pragma_data_version";
        Ok(self
            .connection
            .query_row(read, [], |row| Ok((row.get(0)?, row.get(1)?)))?)
    }

    /// Gives back the room of what a change removed. Failing to is no harm.
    fn shrink(&self) {
        let _ = self.connection.execute_batch("PRAGMA incremental_vacuum");
    }

    /// Adds the cell, or replaces the one of its name unless that is newer, and keeps the files it
    /// was read from, so that later updates can be applied to them. A newer stored cell is
    /// marked behind when the older one says what the stored one lacks.
    ///
    /// # Errors
    ///
    /// The stored cell of the name is another agency's, or the database failed. Nothing is changed.
    pub fn add(&mut self, cell: &Cell, sources: &Sources) -> Result<Added, ChartError> {
        self.add_with(cell, sources, None, &CellTiles::new())
    }

    /// As [`Charts::add`], of a protected cell (SPEC-0218), whose `sources` are as received.
    ///
    /// # Errors
    ///
    /// As [`Charts::add`].
    pub fn add_protected(
        &mut self,
        cell: &Cell,
        sources: &Sources,
        permit: &Protection,
    ) -> Result<Added, ChartError> {
        self.add_with(cell, sources, Some(permit), &CellTiles::new())
    }

    /// As [`Charts::add`] and [`Charts::add_protected`], with the vector tiles of the cell,
    /// which are kept and replaced with it (SPEC-0322).
    ///
    /// # Errors
    ///
    /// As [`Charts::add`].
    pub fn add_with(
        &mut self,
        cell: &Cell,
        sources: &Sources,
        permit: Option<&Protection>,
        tiles: &CellTiles,
    ) -> Result<Added, ChartError> {
        let added = store::change(&mut self.connection, |change| {
            let mut header = cell.header().clone();
            if withdrawn(change, &header)? {
                return Ok(Added::Cancelled);
            }
            let Some(old) = header_in(change, &header.name)? else {
                insert(change, cell, &header, known_to(&header), sources)?;
                insert_tiles(change, &header.name, tiles)?;
                protect(change, &header.name, permit)?;
                return Ok(Added::New);
            };
            if old.agency != header.agency {
                return Err(ChartError::OtherAgency);
            }
            let same = header.edition == old.edition;
            if (header.edition, header.update) < (old.edition, old.update) {
                // What an earlier edition lacks says nothing of this one.
                let lacking = header.behind.filter(|behind| {
                    same && (behind.why == Staleness::NewEdition || behind.next > old.update)
                });
                if let Some(behind) = lacking {
                    set_behind(change, &header.name, behind, known_to(&header))?;
                }
                return Ok(Added::Older {
                    marked: lacking.is_some(),
                });
            }
            let mut newest = known_to(&header);
            if same {
                let known: u32 = change.query_row(
                    "SELECT newest FROM cell WHERE name = ?1",
                    [&header.name],
                    |row| row.get(0),
                )?;
                newest = newest.max(known);
                if let Some(new_edition) = old.behind.filter(|b| b.why == Staleness::NewEdition) {
                    header.behind = Some(new_edition);
                } else if header.behind.is_none() && header.update < known {
                    header.behind = Some(Behind {
                        next: header.update.saturating_add(1),
                        why: old.behind.map_or(Staleness::Missing, |b| b.why),
                    });
                }
            }
            // Files kept while who signed was not established do not go with a verified cell.
            if header.signing == Signing::Verified && old.signing != Signing::Verified {
                delete_files(change, &header.name)?;
            }
            delete(change, &header.name)?;
            insert(change, cell, &header, newest, sources)?;
            insert_tiles(change, &header.name, tiles)?;
            protect(change, &header.name, permit)?;
            Ok::<_, ChartError>(Added::Replaced)
        })?;
        self.shrink();
        Ok(added)
    }

    /// Keeps that the agency withdrew the cell of the name on the day, so that no data issued up
    /// to then is added again, and removes that agency's stored cell if it is as old; whether one
    /// was removed.
    ///
    /// # Errors
    ///
    /// The database failed.
    pub fn cancel(
        &mut self,
        name: &str,
        agency: u16,
        on: (u16, u8, u8),
    ) -> Result<bool, ChartError> {
        let removed = store::change(&mut self.connection, |change| {
            change.execute(
                "INSERT INTO cancelled(name, agency, year, month, day) \
                 VALUES (?1, ?2, ?3, ?4, ?5) ON CONFLICT DO UPDATE SET \
                 year = ?3, month = ?4, day = ?5 WHERE (?3, ?4, ?5) > (year, month, day)",
                params![name, agency, on.0, on.1, on.2],
            )?;
            let old = header_in(change, name)?;
            match old {
                Some(old) if old.agency == agency && old.issued <= on => {
                    delete_files(change, name)?;
                    delete(change, name)
                }
                _ => Ok(false),
            }
        })?;
        self.shrink();
        Ok(removed)
    }

    /// Removes a cell and all of it, and forgets any cancellation of its name; whether there was
    /// a cell.
    ///
    /// # Errors
    ///
    /// The database failed.
    pub fn remove(&mut self, name: &str) -> Result<bool, ChartError> {
        let removed = store::change(&mut self.connection, |change| {
            change.execute("DELETE FROM cancelled WHERE name = ?1", [name])?;
            delete_files(change, name)?;
            delete(change, name)
        })?;
        self.shrink();
        Ok(removed)
    }

    /// Keeps a raster chart and its tiles, in place of the one of its number (SPEC-0237).
    ///
    /// # Errors
    ///
    /// The database failed. Nothing is changed.
    pub fn put_raster(&mut self, chart: &RasterChart, tiles: &Tiles) -> Result<(), ChartError> {
        store::change(&mut self.connection, |change| {
            delete_raster(change, &chart.number)?;
            insert_raster(change, chart)?;
            let mut insert = change.prepare("INSERT INTO tile VALUES (?1, ?2, ?3, ?4, ?5)")?;
            for (&(zoom, x, y), picture) in tiles {
                insert.execute(params![chart.number, zoom, x, y, picture])?;
            }
            Ok::<_, ChartError>(())
        })?;
        self.shrink();
        Ok(())
    }

    /// The raster charts, in the order of their numbers.
    ///
    /// # Errors
    ///
    /// The database failed.
    pub fn rasters(&self) -> Result<Vec<RasterChart>, ChartError> {
        let mut read = self.connection.prepare(
            "SELECT number, name, scale, south, north, west, east, min_zoom, max_zoom \
             FROM raster ORDER BY number",
        )?;
        let charts = read.query_map([], |row| {
            Ok(RasterChart {
                number: row.get(0)?,
                name: row.get(1)?,
                scale: row.get(2)?,
                bounds: Area {
                    south: row.get(3)?,
                    north: row.get(4)?,
                    west: row.get(5)?,
                    east: row.get(6)?,
                },
                min_zoom: row.get(7)?,
                max_zoom: row.get(8)?,
            })
        })?;
        Ok(charts.collect::<Result<_, _>>()?)
    }

    /// The picture of one tile of a raster chart, if it has it.
    ///
    /// # Errors
    ///
    /// The database failed.
    pub fn raster_tile(
        &self,
        number: &str,
        zoom: u8,
        x: u32,
        y: u32,
    ) -> Result<Option<Vec<u8>>, ChartError> {
        let read = "SELECT picture FROM tile WHERE number = ?1 AND zoom = ?2 AND x = ?3 AND y = ?4";
        Ok(self
            .connection
            .query_row(read, params![number, zoom, x, y], |row| row.get(0))
            .optional()?)
    }

    /// Removes a raster chart and its tiles; whether there was one.
    ///
    /// # Errors
    ///
    /// The database failed.
    pub fn remove_raster(&mut self, number: &str) -> Result<bool, ChartError> {
        let removed = store::change(&mut self.connection, |change| delete_raster(change, number))?;
        self.shrink();
        Ok(removed)
    }

    /// Marks a cell as lacking an update; whether there was one. `known` is the highest update of
    /// its edition known to exist: a cell added later that does not hold it is marked too.
    ///
    /// # Errors
    ///
    /// The database failed.
    pub fn mark_behind(
        &mut self,
        name: &str,
        behind: Behind,
        known: u32,
    ) -> Result<bool, ChartError> {
        store::change(&mut self.connection, |change| {
            set_behind(change, name, behind, known)
        })
    }

    /// The files the stored cell of the name was read from; none if there is no such cell.
    ///
    /// # Errors
    ///
    /// A kept file is damaged, or the database failed.
    pub fn sources(&self, name: &str) -> Result<Sources, ChartError> {
        let mut rows = self.connection.prepare(
            "SELECT number, source.bytes FROM source JOIN cell ON cell.id = source.cell \
             WHERE name = ?1",
        )?;
        let mut sources = Sources::new();
        let kept = rows.query_map([name], |row| {
            Ok((row.get::<_, u32>(0)?, row.get::<_, Vec<u8>>(1)?))
        })?;
        for row in kept {
            let (number, packed) = row?;
            sources.insert(number, unpack(&packed, MAX_SOURCE)?);
        }
        Ok(sources)
    }

    /// The names of the files that the features of the stored cell refer to.
    ///
    /// # Errors
    ///
    /// The database failed.
    pub fn referred(&self, cell: &str) -> Result<BTreeSet<String>, ChartError> {
        let mut statement = self.connection.prepare(
            "SELECT record FROM feature JOIN cell ON cell.id = feature.cell WHERE name = ?1",
        )?;
        let mut rows = statement.query([cell])?;
        let mut names = BTreeSet::new();
        while let Some(row) = rows.next()? {
            let packed: Vec<u8> = row.get(0)?;
            let record = record::decode(&packed).ok_or_else(|| damaged("feature"))?;
            names.extend(
                record
                    .attributes
                    .into_iter()
                    .filter(|a| names_a_file(&a.code))
                    .map(|a| a.text)
                    .filter(|text| !text.is_empty()),
            );
        }
        Ok(names)
    }

    /// The kept file of the cell and name, without regard to the case of the name.
    ///
    /// # Errors
    ///
    /// The kept file is damaged, or the database failed.
    pub fn file(&self, cell: &str, name: &str) -> Result<Option<Vec<u8>>, ChartError> {
        let packed: Option<Vec<u8>> = self
            .connection
            .query_row(
                "SELECT bytes FROM file WHERE cell = ?1 AND name = ?2",
                [cell, name],
                |row| row.get(0),
            )
            .optional()?;
        packed
            .map(|packed| unpack(&packed, MAX_FILE as u64))
            .transpose()
    }

    /// Makes the files of the cell be those of `names`: the one in `new`, else the one kept
    /// before. All others of the cell are dropped.
    ///
    /// # Errors
    ///
    /// The database failed. Nothing is changed.
    pub fn keep_files(
        &mut self,
        cell: &str,
        names: &BTreeSet<String>,
        new: &Files,
    ) -> Result<(), ChartError> {
        store::change(&mut self.connection, |change| {
            let mut kept: Vec<String> = change
                .prepare("SELECT name FROM file WHERE cell = ?1")?
                .query_map([cell], |row| row.get(0))?
                .collect::<Result<_, _>>()?;
            kept.retain(|name| !names.iter().any(|n| n.eq_ignore_ascii_case(name)));
            for name in kept {
                change.execute(
                    "DELETE FROM file WHERE cell = ?1 AND name = ?2",
                    [cell, &name],
                )?;
            }
            for (name, bytes) in new.iter().filter(|(_, bytes)| bytes.len() <= MAX_FILE) {
                change.execute(
                    "INSERT OR REPLACE INTO file(cell, name, bytes) VALUES (?1, ?2, ?3)",
                    params![cell, name, pack(bytes)?],
                )?;
            }
            Ok::<_, ChartError>(())
        })?;
        self.shrink();
        Ok(())
    }

    /// What the stored cell of the name says of itself.
    ///
    /// # Errors
    ///
    /// A stored value is damaged, or the database failed.
    pub fn header(&self, name: &str) -> Result<Option<Header>, ChartError> {
        header_in(&self.connection, name)
    }

    /// As [`Charts::header`], as a client is told it (SPEC-0218).
    ///
    /// # Errors
    ///
    /// As [`Charts::header`].
    pub fn reported(&self, name: &str) -> Result<Option<Header>, ChartError> {
        seen_in(&self.connection, name, day_after(0))
    }

    /// Of the stored cell of the name, if it is protected: its permit.
    ///
    /// # Errors
    ///
    /// The database failed.
    pub fn protection(&self, name: &str) -> Result<Option<Protection>, ChartError> {
        let found = self
            .connection
            .query_row(
                "SELECT permit_server, permit_year, permit_month, permit_day FROM cell \
                 WHERE name = ?1 AND permit_server IS NOT NULL",
                [name],
                |row| {
                    Ok(Protection {
                        server: row.get(0)?,
                        expires: (row.get(1)?, row.get(2)?, row.get(3)?),
                    })
                },
            )
            .optional()?;
        Ok(found)
    }

    /// Takes up a new permit for a stored protected cell; whether there was one.
    ///
    /// # Errors
    ///
    /// The database failed.
    pub fn set_permit(&mut self, name: &str, permit: &Protection) -> Result<bool, ChartError> {
        store::change(&mut self.connection, |change| {
            if header_in(change, name)?.is_none() {
                return Ok(false);
            }
            let protected: bool = change.query_row(
                "SELECT permit_server IS NOT NULL FROM cell WHERE name = ?1",
                [name],
                |row| row.get(0),
            )?;
            if protected {
                protect(change, name, Some(permit))?;
            }
            Ok::<_, ChartError>(protected)
        })
    }

    /// Every cell, in the order of their names.
    ///
    /// # Errors
    ///
    /// A stored value is damaged, or the database failed.
    pub fn cells(&self) -> Result<Vec<Header>, ChartError> {
        let today = day_after(0);
        let mut statement = self.connection.prepare(&format!("{CELLS} ORDER BY name"))?;
        let mut rows = statement.query([])?;
        let mut cells = Vec::new();
        while let Some(row) = rows.next()? {
            cells.push(seen(row, today)?);
        }
        Ok(cells)
    }

    /// Each feature of the classes (or of any) with a piece whose box meets the area, with those
    /// pieces, in the order of cell name and place.
    ///
    /// # Errors
    ///
    /// The area is not one, a stored value is damaged, or the database failed.
    pub fn find(&self, area: &Area, classes: Option<&[Class]>) -> Result<Vec<Found>, ChartError> {
        // One view of the store for all that is read.
        let view = self.connection.unchecked_transaction()?;
        find_in(&view, area, classes, &[], usize::MAX)
    }

    /// What [`Charts::find`] gives of the classes and of those in `also`, with the headers of their
    /// cells, all as the store is at one moment.
    ///
    /// # Errors
    ///
    /// As [`Charts::find`], and when more than `limit` features are of the classes asked for.
    pub fn read(
        &self,
        area: &Area,
        classes: Option<&[Class]>,
        also: &[Class],
        limit: usize,
    ) -> Result<(Vec<Found>, Vec<Header>), ChartError> {
        let view = self.connection.unchecked_transaction()?;
        let found = find_in(&view, area, classes, also, limit)?;
        let today = day_after(0);
        let mut cells: Vec<Header> = Vec::new();
        for one in &found {
            // They come in the order of their cells.
            if cells.last().is_none_or(|cell| cell.name != one.cell) {
                let header = seen_in(&view, &one.cell, today)?;
                cells.push(header.ok_or_else(|| damaged("cell"))?);
            }
        }
        Ok((found, cells))
    }

    /// Every feature of one cell with all its pieces, in the order of places, and the edges they
    /// share; none when the cell is not installed.
    ///
    /// # Errors
    ///
    /// A stored value is damaged, or the database failed.
    pub fn whole_cell(&self, cell: &str) -> Result<Option<WholeCell>, ChartError> {
        // One view of the store for all that is read.
        let view = self.connection.unchecked_transaction()?;
        let id: Option<i64> = view
            .query_row("SELECT id FROM cell WHERE name = ?1", [cell], |row| {
                row.get(0)
            })
            .optional()?;
        let Some(id) = id else {
            return Ok(None);
        };
        let mut features = Vec::new();
        let mut statement =
            view.prepare("SELECT place, class, record FROM feature WHERE cell=?1 ORDER BY place")?;
        let mut rows = statement.query([id])?;
        while let Some(row) = rows.next()? {
            let place = usize::try_from(row.get::<_, i64>(0)?).map_err(|_| damaged("place"))?;
            let class = row.get_ref(1)?.as_str().ok();
            features.push(found(cell, place, class, row.get_ref(2)?.as_blob().ok())?);
        }
        let mut statement = view
            .prepare("SELECT place, shape, quality FROM piece WHERE cell=?1 ORDER BY place, id")?;
        let mut rows = statement.query([id])?;
        while let Some(row) = rows.next()? {
            let place = usize::try_from(row.get::<_, i64>(0)?).map_err(|_| damaged("place"))?;
            let at = features
                .binary_search_by_key(&place, |one| one.place)
                .map_err(|_| damaged("piece"))?;
            let shape: Vec<u8> = row.get(1)?;
            let quality: Vec<u8> = row.get(2)?;
            if let Some(one) = features.get_mut(at) {
                one.pieces.push(piece_of(&shape, &quality)?);
            }
        }
        let mut topology = Topology::default();
        let mut statement =
            view.prepare("SELECT number, shape, position FROM edge WHERE cell=?1")?;
        let mut rows = statement.query([id])?;
        while let Some(row) = rows.next()? {
            let number = u32::try_from(row.get::<_, i64>(0)?).map_err(|_| damaged("edge"))?;
            let shape: Vec<u8> = row.get(1)?;
            let Some(Shape::Line(line)) = decode(&shape) else {
                return Err(damaged("edge"));
            };
            topology.edges.insert(number, line);
            if let Some(position) = row.get::<_, Option<i64>>(2)? {
                let position = u8::try_from(position).map_err(|_| damaged("edge"))?;
                topology.positions.insert(number, position);
            }
        }
        let mut statement = view.prepare("SELECT place, runs FROM boundary WHERE cell=?1")?;
        let mut rows = statement.query([id])?;
        while let Some(row) = rows.next()? {
            let place = usize::try_from(row.get::<_, i64>(0)?).map_err(|_| damaged("place"))?;
            let runs: Vec<u8> = row.get(1)?;
            let runs = decode_runs(&runs).ok_or_else(|| damaged("boundary"))?;
            topology.features.insert(place, runs);
        }
        Ok(Some(WholeCell { features, topology }))
    }

    /// The vector tiles of a cell; none for a cell that is not held or has none.
    ///
    /// # Errors
    ///
    /// A stored tile is damaged, or the database failed.
    pub fn vector_tiles(&self, cell: &str) -> Result<CellTiles, ChartError> {
        let mut statement = self.connection.prepare(
            "SELECT zoom, x, y, bytes FROM vtile \
             WHERE cell = (SELECT id FROM cell WHERE name = ?1)",
        )?;
        let mut rows = statement.query([cell])?;
        let mut found = CellTiles::new();
        while let Some(row) = rows.next()? {
            let address = Address {
                zoom: row.get(0)?,
                x: row.get(1)?,
                y: row.get(2)?,
            };
            let packed: Vec<u8> = row.get(3)?;
            let tile = tiles::decode(&unpack(&packed, MAX_TILE)?).ok_or_else(|| damaged("tile"))?;
            found.insert(address, tile);
        }
        Ok(found)
    }

    /// One feature with all its pieces.
    ///
    /// # Errors
    ///
    /// A stored value is damaged, or the database failed.
    pub fn feature(&self, cell: &str, place: usize) -> Result<Option<Found>, ChartError> {
        let view = self.connection.unchecked_transaction()?;
        let id: Option<i64> = view
            .query_row("SELECT id FROM cell WHERE name = ?1", [cell], |row| {
                row.get(0)
            })
            .optional()?;
        let Some(id) = id else {
            return Ok(None);
        };
        let at = i64::try_from(place).map_err(|_| damaged("place"))?;
        let one = view
            .query_row(
                "SELECT class, record FROM feature WHERE cell=?1 AND place=?2",
                params![id, at],
                |row| {
                    let class = row.get_ref(0)?.as_str().ok();
                    Ok(found(cell, place, class, row.get_ref(1)?.as_blob().ok()))
                },
            )
            .optional()?;
        let Some(mut one) = one.transpose()? else {
            return Ok(None);
        };
        let mut statement = view
            .prepare("SELECT shape, quality FROM piece WHERE cell=?1 AND place=?2 ORDER BY id")?;
        let mut rows = statement.query(params![id, at])?;
        while let Some(row) = rows.next()? {
            let shape: Vec<u8> = row.get(0)?;
            let quality: Vec<u8> = row.get(1)?;
            one.pieces.push(piece_of(&shape, &quality)?);
        }
        Ok(Some(one))
    }
}
