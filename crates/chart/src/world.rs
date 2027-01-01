//! The file of the world map (SPEC-0286), as `tools/build_world_map.py` writes it.

#[cfg(test)]
mod tests;

use std::collections::BTreeSet;
use std::io::Read as _;

use engine_api::{Area, PlaceName, Position, WORLD_MAP_LEVELS, WorldMap, WorldMapError};
use flate2::read::ZlibDecoder;

use crate::catalogue::is_area;

const MAGIC: &[u8] = b"WORLDMAP1\n";
/// The most bytes a file may have; the one built on 2027-01-01 had 7.7 million.
pub const MAX_WORLD_BYTES: usize = 64 << 20;
const MAX_TILES: u32 = 100_000;
/// The most bytes a block may unpack to.
const MAX_BLOCK: u64 = 32 << 20;
/// The most points that one answer, or a whole check, holds.
const MAX_POINTS: usize = 8_000_000;
const UNITS: f64 = 10_000.0;

/// A tile as the directory lists it.
#[derive(Debug, Clone, Copy)]
struct Tile {
    level: u8,
    lake: bool,
    x: u16,
    y: u16,
    from: usize,
    length: usize,
}

/// A world map that has been opened: its directory read, its blocks not yet.
#[derive(Debug)]
pub struct World {
    bytes: Vec<u8>,
    made: String,
    credit: String,
    /// The side of a tile in degrees and the highest rank of name, of each level.
    levels: [(u16, u8); WORLD_MAP_LEVELS as usize],
    names: (usize, usize),
    tiles: Vec<Tile>,
}

fn damaged(what: &str) -> WorldMapError {
    WorldMapError::Unreadable(what.to_owned())
}

/// Takes the next `length` bytes.
fn take<'a>(bytes: &'a [u8], at: &mut usize, length: usize) -> Result<&'a [u8], WorldMapError> {
    let end = at.checked_add(length).ok_or_else(|| damaged("cut short"))?;
    let taken = bytes.get(*at..end).ok_or_else(|| damaged("cut short"))?;
    *at = end;
    Ok(taken)
}

fn number<const N: usize>(bytes: &[u8], at: &mut usize) -> Result<u32, WorldMapError> {
    let mut whole = [0; 4];
    let taken = take(bytes, at, N)?;
    whole
        .iter_mut()
        .zip(taken)
        .for_each(|(into, byte)| *into = *byte);
    Ok(u32::from_le_bytes(whole))
}

fn text(bytes: &[u8], at: &mut usize) -> Result<String, WorldMapError> {
    let length = number::<2>(bytes, at)? as usize;
    let taken = take(bytes, at, length)?;
    String::from_utf8(taken.to_vec()).map_err(|_| damaged("a text is not UTF-8"))
}

fn unpacked(bytes: &[u8]) -> Result<Vec<u8>, WorldMapError> {
    let mut out = Vec::new();
    ZlibDecoder::new(bytes)
        .take(MAX_BLOCK + 1)
        .read_to_end(&mut out)
        .map_err(|_| damaged("a block does not unpack"))?;
    if out.len() as u64 > MAX_BLOCK {
        return Err(damaged("a block is over its limit"));
    }
    Ok(out)
}

fn varint(bytes: &[u8], at: &mut usize) -> Result<i64, WorldMapError> {
    let mut value = 0_u64;
    for shift in (0..42).step_by(7) {
        let byte = *take(bytes, at, 1)?
            .first()
            .ok_or_else(|| damaged("cut short"))?;
        value |= u64::from(byte & 127) << shift;
        if byte < 128 {
            let half = i64::try_from(value >> 1).map_err(|_| damaged("a number"))?;
            return Ok(if value & 1 == 1 { -half - 1 } else { half });
        }
    }
    Err(damaged("a number is too long"))
}

/// Whether a text is `YYYY-MM-DD`: days are compared as texts.
fn is_day(text: &str) -> bool {
    text.len() == 10
        && text.bytes().enumerate().all(|(at, byte)| match at {
            4 | 7 => byte == b'-',
            _ => byte.is_ascii_digit(),
        })
}

/// A position, its longitude not brought round from beyond 180°.
fn position(longitude: f64, latitude: f64) -> Result<Position, WorldMapError> {
    Some((longitude, latitude))
        .filter(|(longitude, _)| (-180.0..=180.0).contains(longitude))
        // -180° would come back as 180°, and a ring cut there would span the world.
        .and_then(|(longitude, latitude)| {
            Position::from_degrees(latitude, longitude.max(-179.999_999)).ok()
        })
        .ok_or_else(|| damaged("a position off the globe"))
}

/// Adds the rings of a block to `into`.
fn rings(
    block: &[u8],
    into: &mut Vec<Vec<Position>>,
    points: &mut usize,
) -> Result<(), WorldMapError> {
    let mut at = 0;
    let count = varint(block, &mut at)?;
    for _ in 0..count {
        let length = usize::try_from(varint(block, &mut at)?).map_err(|_| damaged("a ring"))?;
        // Each point takes two bytes at least.
        if length > block.len() / 2 {
            return Err(damaged("a ring is longer than its block"));
        }
        if length < 3 {
            return Err(damaged("a ring has fewer than three points"));
        }
        *points += length;
        if *points > MAX_POINTS {
            return Err(damaged("more points than a map has"));
        }
        let mut ring = Vec::with_capacity(length);
        let (mut x, mut y) = (0_i64, 0_i64);
        for _ in 0..length {
            x = x.saturating_add(varint(block, &mut at)?);
            y = y.saturating_add(varint(block, &mut at)?);
            // Both are checked to be on the globe.
            #[allow(clippy::cast_precision_loss)]
            let (longitude, latitude) = (x as f64 / UNITS, y as f64 / UNITS);
            ring.push(position(longitude, latitude)?);
        }
        into.push(ring);
    }
    if at != block.len() {
        return Err(damaged("a block holds more than its rings"));
    }
    Ok(())
}

impl World {
    /// Reads the header and the directory of a file.
    ///
    /// # Errors
    ///
    /// It is over a limit or is not a world map.
    pub fn open(bytes: Vec<u8>) -> Result<Self, WorldMapError> {
        if bytes.len() > MAX_WORLD_BYTES {
            return Err(damaged("it is over its limit"));
        }
        let mut at = 0;
        if take(&bytes, &mut at, MAGIC.len())? != MAGIC {
            return Err(damaged("it is not a world map"));
        }
        let made = text(&bytes, &mut at)?;
        if !is_day(&made) {
            return Err(damaged("the day it was built is not one"));
        }
        let credit = text(&bytes, &mut at)?;
        if number::<1>(&bytes, &mut at)? != u32::from(WORLD_MAP_LEVELS) {
            return Err(damaged("other levels"));
        }
        let mut levels = [(0, 0); WORLD_MAP_LEVELS as usize];
        for level in &mut levels {
            let side = u16::try_from(number::<2>(&bytes, &mut at)?).unwrap_or(0);
            let rank = u8::try_from(number::<1>(&bytes, &mut at)?).unwrap_or(0);
            if side == 0 || side > 180 {
                return Err(damaged("a tile size"));
            }
            *level = (side, rank);
        }
        let named = number::<4>(&bytes, &mut at)? as usize;
        let count = number::<4>(&bytes, &mut at)?;
        if count > MAX_TILES {
            return Err(damaged("too many tiles"));
        }
        let mut tiles = Vec::new();
        let mut seen = BTreeSet::new();
        let mut from = 0_usize;
        for _ in 0..count {
            let level = u8::try_from(number::<1>(&bytes, &mut at)?).unwrap_or(u8::MAX);
            let layer = number::<1>(&bytes, &mut at)?;
            let x = u16::try_from(number::<2>(&bytes, &mut at)?).unwrap_or(u16::MAX);
            let y = u16::try_from(number::<2>(&bytes, &mut at)?).unwrap_or(u16::MAX);
            let length = number::<4>(&bytes, &mut at)? as usize;
            if level >= WORLD_MAP_LEVELS || layer > 1 {
                return Err(damaged("a tile of no level or layer"));
            }
            if !seen.insert((level, layer, x, y)) {
                return Err(damaged("a tile twice"));
            }
            tiles.push(Tile {
                level,
                lake: layer == 1,
                x,
                y,
                from,
                length,
            });
            from = from.saturating_add(length);
        }
        let names = (at, named);
        let start = at.saturating_add(named);
        if start.saturating_add(from) != bytes.len() {
            return Err(damaged("not as long as its directory says"));
        }
        for tile in &mut tiles {
            tile.from += start;
        }
        Ok(Self {
            bytes,
            made,
            credit,
            levels,
            names,
            tiles,
        })
    }

    /// The day it was built, as `YYYY-MM-DD`.
    #[must_use]
    pub fn made(&self) -> &str {
        &self.made
    }

    fn block(&self, from: usize, length: usize) -> Result<Vec<u8>, WorldMapError> {
        let mut at = from;
        unpacked(take(&self.bytes, &mut at, length)?)
    }

    /// Every block, unpacked and read: a file that passes has nothing damaged left to find.
    ///
    /// # Errors
    ///
    /// A block is damaged.
    pub fn check(&self) -> Result<(), WorldMapError> {
        self.all_names()?;
        let mut points = 0;
        for tile in &self.tiles {
            rings(
                &self.block(tile.from, tile.length)?,
                &mut Vec::new(),
                &mut points,
            )?;
        }
        Ok(())
    }

    fn all_names(&self) -> Result<Vec<PlaceName>, WorldMapError> {
        let bytes = self.block(self.names.0, self.names.1)?;
        let text = std::str::from_utf8(&bytes).map_err(|_| damaged("the names are not UTF-8"))?;
        text.lines()
            .map(|line| {
                let mut fields = line.splitn(4, '\t');
                let mut next = || fields.next().ok_or_else(|| damaged("a name"));
                let rank = next()?.parse().map_err(|_| damaged("a rank"))?;
                let longitude: f64 = next()?.parse().map_err(|_| damaged("a longitude"))?;
                let latitude: f64 = next()?.parse().map_err(|_| damaged("a latitude"))?;
                Ok(PlaceName {
                    name: next()?.to_owned(),
                    position: position(longitude, latitude)?,
                    rank,
                })
            })
            .collect()
    }

    /// What the tiles that meet an area hold, at a level.
    ///
    /// # Errors
    ///
    /// The area or level is not one, or a block is damaged.
    pub fn read(&self, area: &Area, level: u8) -> Result<WorldMap, WorldMapError> {
        let Some(&(side, rank)) = self.levels.get(usize::from(level)) else {
            return Err(WorldMapError::BadRequest);
        };
        if !is_area(area) {
            return Err(WorldMapError::BadRequest);
        }
        let side = f64::from(side);
        // The longitudes of an area over 180° are those outside its two edges.
        let east_of = |longitude: f64| longitude >= area.west;
        let west_of = |longitude: f64| longitude <= area.east;
        let across = area.west > area.east;
        let spans = |low: f64, high: f64| {
            if across {
                east_of(high) || west_of(low)
            } else {
                east_of(high) && west_of(low)
            }
        };
        let mut map = WorldMap {
            made: self.made.clone(),
            credit: self.credit.clone(),
            ..WorldMap::default()
        };
        let mut points = 0;
        for tile in self.tiles.iter().filter(|tile| tile.level == level) {
            let west = f64::from(tile.x) * side - 180.0;
            let south = f64::from(tile.y) * side - 90.0;
            if spans(west, west + side) && south <= area.north && south + side >= area.south {
                let into = if tile.lake {
                    &mut map.lakes
                } else {
                    &mut map.land
                };
                rings(&self.block(tile.from, tile.length)?, into, &mut points)?;
            }
        }
        map.names = self
            .all_names()?
            .into_iter()
            .filter(|name| {
                let (latitude, longitude) = (
                    name.position.latitude_degrees(),
                    name.position.longitude_degrees(),
                );
                name.rank <= rank
                    && (area.south..=area.north).contains(&latitude)
                    && spans(longitude, longitude)
            })
            .collect();
        map.names.sort_by_key(|name| name.rank);
        Ok(map)
    }
}
