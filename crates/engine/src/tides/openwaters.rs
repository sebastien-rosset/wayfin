//! Open Waters' database of stations (SPEC-0257): a FlatBuffers file, by the schema
//! `schemas/database.fbs` of openwatersio/slackwater-database, read as untrusted bytes. Nothing is
//! trusted to be where it says it is.

use std::collections::HashMap;
use std::collections::hash_map::Entry;

use engine_api::{Position, TideKind, TideStation};
use envstore::harmonic::{Line, doodson, speed};

use database::tides::{Kept, Term};

/// The newest format read.
const VERSION: u16 = 1;

/// The most entries of a list that are read; the database has about 12,000 stations.
const MOST_ENTRIES: usize = 100_000;

/// The most lines of one list, names of one line, members of one line and constituents of one
/// station; the database has about 200, 3, 8 and 100.
const MOST_LINES: usize = 1_000;
const MOST_ALIASES: usize = 16;
const MOST_MEMBERS: usize = 16;
const MOST_CONSTITUENTS: usize = 512;

/// The most constituents and sources of a whole file: what bounds the work and the memory.
const MOST_TERMS: usize = 2_000_000;
const MOST_SOURCES: usize = 64;

/// How deep a line may be made of other lines, and how many members are looked at for one.
const DEPTH: u8 = 4;
const MOST_VISITS: u16 = 256;

#[cfg(test)]
mod tests;

type Read<T> = Result<T, String>;

fn short() -> String {
    "the file ends early or is damaged".to_owned()
}

#[derive(Clone, Copy)]
struct File<'a>(&'a [u8]);

/// A table: where it is, and where its table of fields is.
#[derive(Clone, Copy)]
struct Table {
    at: usize,
    fields: usize,
    size: usize,
}

impl<'a> File<'a> {
    fn bytes<const N: usize>(self, at: usize) -> Read<[u8; N]> {
        at.checked_add(N)
            .and_then(|end| self.0.get(at..end))
            .and_then(|found| found.try_into().ok())
            .ok_or_else(short)
    }

    fn u8(self, at: usize) -> Read<u8> {
        self.bytes::<1>(at).map(|[byte]| byte)
    }

    fn u16(self, at: usize) -> Read<u16> {
        self.bytes(at).map(u16::from_le_bytes)
    }

    fn f32(self, at: usize) -> Read<f64> {
        self.bytes(at)
            .map(|bytes| f64::from(f32::from_le_bytes(bytes)))
    }

    fn f64(self, at: usize) -> Read<f64> {
        self.bytes(at).map(f64::from_le_bytes)
    }

    /// Where the offset at `at` points.
    fn target(self, at: usize) -> Read<usize> {
        let offset = u32::from_le_bytes(self.bytes(at)?);
        usize::try_from(offset)
            .ok()
            .and_then(|offset| at.checked_add(offset))
            .ok_or_else(short)
    }

    fn table(self, at: usize) -> Read<Table> {
        let back = i32::from_le_bytes(self.bytes(at)?);
        let fields = i64::try_from(at)
            .ok()
            .and_then(|at| at.checked_sub(i64::from(back)))
            .and_then(|at| usize::try_from(at).ok())
            .ok_or_else(short)?;
        let size = usize::from(self.u16(fields)?);
        Ok(Table { at, fields, size })
    }

    /// Where the field of a number is, if the table has it.
    fn field(self, table: Table, number: usize) -> Read<Option<usize>> {
        let entry = 4 + 2 * number;
        if entry + 2 > table.size {
            return Ok(None);
        }
        let place = usize::from(self.u16(table.fields.checked_add(entry).ok_or_else(short)?)?);
        Ok((place != 0).then(|| table.at.saturating_add(place)))
    }

    fn byte(self, table: Table, number: usize) -> Read<u8> {
        self.field(table, number)?.map_or(Ok(0), |at| self.u8(at))
    }

    fn double(self, table: Table, number: usize) -> Read<f64> {
        self.field(table, number)?
            .map_or(Ok(0.0), |at| self.f64(at))
    }

    fn sub(self, table: Table, number: usize) -> Read<Option<Table>> {
        self.field(table, number)?
            .map(|at| self.table(self.target(at)?))
            .transpose()
    }

    fn text_at(self, at: usize) -> Read<&'a str> {
        let (start, length) = self.list_at(at, 1)?;
        std::str::from_utf8(&self.0[start..start + length]).map_err(|_| short())
    }

    fn text(self, table: Table, number: usize) -> Read<Option<&'a str>> {
        self.field(table, number)?
            .map(|at| self.text_at(self.target(at)?))
            .transpose()
    }

    /// The start and the length of the list at `at`, all of which is in the file.
    fn list_at(self, at: usize, each: usize) -> Read<(usize, usize)> {
        let length = usize::try_from(u32::from_le_bytes(self.bytes(at)?)).map_err(|_| short())?;
        let start = at + 4;
        let fits = length
            .checked_mul(each)
            .and_then(|bytes| bytes.checked_add(start))
            .is_some_and(|end| end <= self.0.len());
        if fits {
            Ok((start, length))
        } else {
            Err(short())
        }
    }

    /// How many entries a list has, refused when more than `most`.
    fn count(self, table: Table, number: usize, each: usize, most: usize) -> Read<usize> {
        let length = self.list(table, number, each)?.count();
        if length > most {
            return Err("it has more entries than a tide database".to_owned());
        }
        Ok(length)
    }

    /// Where each entry of a list is; none where the table has no such list.
    fn list(
        self,
        table: Table,
        number: usize,
        each: usize,
    ) -> Read<impl Iterator<Item = usize> + use<>> {
        let (start, length) = match self.field(table, number)? {
            Some(at) => self.list_at(self.target(at)?, each)?,
            None => (0, 0),
        };
        if length > MOST_ENTRIES {
            return Err(short());
        }
        Ok((0..length).map(move |n| start + n * each))
    }

    fn texts(self, table: Table, number: usize) -> Read<Vec<&'a str>> {
        self.list(table, number, 4)?
            .map(|at| self.text_at(self.target(at)?))
            .collect()
    }
}

/// A line as the file defines it, its members by the file's names.
struct Defined<'a> {
    doodson: Option<[i8; 7]>,
    members: Vec<(&'a str, f64)>,
    aliases: Vec<&'a str>,
}

/// The lines of a list, each found under its name and its other spellings.
#[derive(Default)]
struct Lines<'a> {
    lines: Vec<Defined<'a>>,
    names: HashMap<&'a str, usize>,
}

impl<'a> Lines<'a> {
    fn get(&self, name: &str) -> Option<&Defined<'a>> {
        self.names.get(name).and_then(|&at| self.lines.get(at))
    }

    fn add(&mut self, name: &'a str, line: Defined<'a>) {
        let at = self.lines.len();
        // A name of its own comes before another line's spelling of it.
        for alias in &line.aliases {
            self.names.entry(*alias).or_insert(at);
        }
        self.names.insert(name, at);
        self.lines.push(line);
    }
}

fn name_of<'a>(file: File<'a>, names: &[&'a str], at: usize) -> Read<&'a str> {
    names
        .get(usize::from(file.u16(at)?))
        .copied()
        .ok_or_else(short)
}

fn lines<'a>(file: File<'a>, table: Table, number: usize, names: &[&'a str]) -> Read<Lines<'a>> {
    let mut lines = Lines::default();
    file.count(table, number, 4, MOST_LINES)?;
    for at in file.list(table, number, 4)? {
        let entry = file.table(file.target(at)?)?;
        let name = match file.field(entry, 0)? {
            Some(at) => name_of(file, names, at)?,
            None => names.first().copied().ok_or_else(short)?,
        };
        let doodson = match file.field(entry, 2)? {
            Some(at) => {
                let (start, length) = file.list_at(file.target(at)?, 1)?;
                let numbers: [u8; 7] = (length == 7)
                    .then(|| file.bytes(start))
                    .transpose()?
                    .ok_or_else(short)?;
                Some(numbers.map(|byte| i8::from_le_bytes([byte])))
            }
            None => None,
        };
        file.count(entry, 3, 8, MOST_MEMBERS)?;
        file.count(entry, 4, 2, MOST_ALIASES)?;
        let members = file
            .list(entry, 3, 8)?
            .map(|at| Ok((name_of(file, names, at)?, file.f32(at + 4)?)))
            .collect::<Read<_>>()?;
        let aliases = file
            .list(entry, 4, 2)?
            .map(|at| name_of(file, names, at))
            .collect::<Read<_>>()?;
        lines.add(
            name,
            Defined {
                doodson,
                members,
                aliases,
            },
        );
    }
    Ok(lines)
}

/// The name of SPEC-0255 that a name of the file is, if it is one.
fn known(name: &str, defined: Option<&Defined<'_>>) -> Option<String> {
    std::iter::once(name)
        .chain(
            defined
                .into_iter()
                .flat_map(|line| line.aliases.iter().copied()),
        )
        .map(str::to_ascii_uppercase)
        .find(|name| speed(name).is_some())
}

/// What a line is made of: a source's own lines, then the file's.
struct Catalogue<'l, 'a> {
    own: &'l Lines<'a>,
    common: &'l Lines<'a>,
    visits: u16,
}

impl<'l, 'a> Catalogue<'l, 'a> {
    fn get(&self, name: &str) -> Option<&'l Defined<'a>> {
        self.own.get(name).or_else(|| self.common.get(name))
    }

    fn visit(&mut self) -> Option<()> {
        self.visits = self.visits.checked_sub(1)?;
        Some(())
    }

    /// The Doodson numbers of a name: its own, or for a line that has none the sum of its
    /// members'.
    fn argument(&mut self, name: &str, depth: u8) -> Option<[f64; 7]> {
        self.visit()?;
        let defined = self.get(name);
        if let Some(name) = known(name, defined) {
            return doodson(&name).map(|numbers| numbers.map(f64::from));
        }
        let defined = defined?;
        if let Some(numbers) = defined.doodson {
            return Some(numbers.map(f64::from));
        }
        if defined.members.is_empty() {
            return None;
        }
        let depth = depth.checked_sub(1)?;
        let mut sum = [0.0; 7];
        for &(member, times) in &defined.members {
            let of = self.argument(member, depth)?;
            for (sum, of) in sum.iter_mut().zip(of) {
                *sum += of * times;
            }
        }
        Some(sum)
    }

    /// The nodal corrections of members, as names of SPEC-0255 each how many times. A member
    /// that is a line of its own gives its members'; one with none has no correction.
    fn corrections(
        &mut self,
        members: &[(&'a str, f64)],
        times: f64,
        depth: u8,
        into: &mut Vec<(String, f64)>,
    ) -> Option<()> {
        for &(name, count) in members {
            self.visit()?;
            let defined = self.get(name);
            if let Some(name) = known(name, defined) {
                into.push((name, count * times));
            } else {
                let depth = depth.checked_sub(1)?;
                self.corrections(&defined?.members, count * times, depth, into)?;
            }
        }
        Some(())
    }

    /// The line of a name that is not one of SPEC-0255's.
    fn line(&mut self, name: &str) -> Option<Line> {
        self.visits = MOST_VISITS;
        let argument = self.argument(name, DEPTH)?;
        let mut numbers = [0; 7];
        for (number, of) in numbers.iter_mut().zip(argument) {
            // A sum that is not whole, or does not fit, is not a line.
            #[allow(clippy::cast_possible_truncation)]
            let whole = of as i8;
            if f64::from(whole) != of {
                return None;
            }
            *number = whole;
        }
        let mut members = Vec::new();
        self.corrections(&self.get(name)?.members, 1.0, DEPTH, &mut members)?;
        Some(Line {
            doodson: numbers,
            members,
        })
    }

    /// One constituent of a station as it is kept: by the name of SPEC-0255, or with its line.
    fn term(&mut self, name: &str, amplitude: f64, phase: f64) -> Option<Term> {
        let phase = phase.to_radians();
        let (name, line) = match known(name, self.get(name)) {
            Some(name) => (name, None),
            None => (name.to_owned(), Some(self.line(name)?)),
        };
        Some(Term {
            name,
            amplitude,
            phase,
            line,
        })
    }
}

/// The datums of a station, m above its zero.
fn levels<'a>(file: File<'a>, station: Table, datums: &[&'a str]) -> Read<HashMap<&'a str, f64>> {
    let mut levels = HashMap::new();
    file.count(station, 14, 8, MOST_ALIASES * 4)?;
    for at in file.list(station, 14, 8)? {
        let datum = datums.get(usize::from(file.u16(at)?)).ok_or_else(short)?;
        levels.insert(*datum, file.f32(at + 4)?);
    }
    Ok(levels)
}

/// The stations of a file that SPEC-0257 keeps and `wanted` takes by their place: each as it is
/// kept, or its id and why not.
pub(crate) fn stations(
    bytes: &[u8],
    wanted: impl Fn(Position) -> bool,
) -> Read<Vec<Result<Kept, (String, String)>>> {
    let file = File(bytes);
    if bytes.get(4..8) != Some(b"TCDB") {
        return Err("it is not a tide database".to_owned());
    }
    let root = file.table(file.target(0)?)?;
    let version = file.field(root, 6)?.map_or(Ok(0), |at| file.u16(at))?;
    if version > VERSION {
        return Err(format!("its format {version} is newer than is read"));
    }
    let names = file.texts(root, 2)?;
    let datums = file.texts(root, 3)?;
    let common = lines(file, root, 7, &names)?;
    // The lines of a source replace those of the same name for its stations.
    let mut of_source: HashMap<Option<usize>, Lines<'_>> = HashMap::new();
    let mut found = Vec::new();
    let mut terms = 0;
    for at in file.list(root, 1, 4)? {
        let station = file.table(file.target(at)?)?;
        // A tide station, with constants of its own, that the database accepts.
        if file.byte(station, 2)? != 0 || file.byte(station, 3)? != 0 {
            continue;
        }
        if file.byte(station, 11)? == 0 {
            continue;
        }
        let (Some(id), Some(name)) = (file.text(station, 0)?, file.text(station, 1)?) else {
            return Err(short());
        };
        let Ok(position) =
            Position::from_degrees(file.double(station, 4)?, file.double(station, 5)?)
        else {
            continue;
        };
        if !wanted(position) {
            continue;
        }
        let count = file.count(station, 13, 12, MOST_CONSTITUENTS)?;
        terms += count;
        if terms > MOST_TERMS {
            return Err("it has more entries than a tide database".to_owned());
        }
        if count == 0 {
            continue;
        }
        let (Some(source), Some(licence)) = (file.sub(station, 21)?, file.sub(station, 22)?) else {
            continue;
        };
        // NOAA's are fetched from NOAA (SPEC-0256).
        let noaa = file
            .text(source, 0)?
            .is_some_and(|name| name.contains("National Oceanic and Atmospheric"));
        if noaa || file.byte(licence, 3)? == 0 {
            continue;
        }
        // Each station has a source table of its own; the lines of a source are one list that
        // they share.
        let list = file
            .field(source, 4)?
            .map(|at| file.target(at))
            .transpose()?;
        if of_source.len() > MOST_SOURCES {
            return Err("it has more entries than a tide database".to_owned());
        }
        let own = match of_source.entry(list) {
            Entry::Occupied(read) => read.into_mut(),
            Entry::Vacant(new) => new.insert(lines(file, source, 4, &names)?),
        };
        let mut catalogue = Catalogue {
            own,
            common: &common,
            visits: 0,
        };
        let levels = levels(file, station, &datums)?;
        let level = |name: &str| {
            levels
                .get(name)
                .copied()
                .ok_or_else(|| format!("no datum {name}"))
        };
        // Everything is read before anything about the station is judged: a file that is
        // damaged is refused whole.
        let chart = file.text(station, 16)?;
        let attribution = file.text(station, 24)?;
        let mut constituents = Vec::new();
        let mut unusable = None;
        for at in file.list(station, 13, 12)? {
            let name = name_of(file, &names, at)?;
            match catalogue.term(name, file.f32(at + 4)?, file.f32(at + 8)?) {
                Some(term) => constituents.push(term),
                None => unusable = Some(format!("the constituent {name} cannot be used")),
            }
        }
        let judged = || -> Read<Kept> {
            if let Some(why) = unusable {
                return Err(why);
            }
            let chart = chart.ok_or("no chart datum")?;
            let attribution = attribution
                .filter(|text| !text.is_empty())
                .ok_or("no credit, which its licence requires")?;
            let high_water = level("MHW")
                .ok()
                .zip(level(chart).ok())
                .map(|(high, low)| high - low);
            Ok(Kept {
                station: TideStation {
                    reference: None,
                    id: id.to_owned(),
                    name: name.to_owned(),
                    position,
                    kind: TideKind::Height,
                    datum: Some(chart.to_owned()),
                    attribution: Some(attribution.to_owned()),
                },
                mean: level("MSL")? - level(chart)?,
                constituents,
                high_water,
                offsets: None,
            })
        };
        found.push(judged().map_err(|why| (id.to_owned(), why)));
    }
    Ok(found)
}
