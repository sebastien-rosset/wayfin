//! Reading the bytes of a file, never trusting a length or a count in it.

use std::collections::BTreeMap;
use std::io::Read as _;

use flate2::read::GzDecoder;
use jiff::tz::TimeZone;

use crate::{Area, MOST_BYTES, MOST_UNPACKED, ReadError, ZoneFile};

const MAGIC: &[u8] = b"TZFILE";
const FORMAT: u16 = 1;

/// The most points of all the outlines together: ten times what the map has, and 64 MB in memory.
const MOST_POINTS: usize = 4_000_000;

pub(crate) fn read(bytes: &[u8]) -> Result<ZoneFile, ReadError> {
    if bytes.len() > MOST_BYTES {
        return Err(ReadError::TooLarge);
    }
    let mut content = Vec::new();
    // To the end of the stream, where its checksum is checked.
    GzDecoder::new(bytes)
        .take(MOST_UNPACKED as u64 + 1)
        .read_to_end(&mut content)
        .map_err(|_| ReadError::Damaged)?;
    if content.len() > MOST_UNPACKED {
        return Err(ReadError::TooLarge);
    }
    let mut rest = Rest(content.strip_prefix(MAGIC).ok_or(ReadError::Format)?);
    if rest.u16()? != FORMAT {
        return Err(ReadError::Format);
    }
    body(&mut rest)
}

fn body(rest: &mut Rest<'_>) -> Result<ZoneFile, ReadError> {
    let made = u64::from_le_bytes(rest.array()?);
    let rules_release = rest.text()?;
    let map_release = rest.text()?;
    let attribution = rest.text()?;
    let mut rules = Vec::new();
    for _ in 0..rest.u16()? {
        let length =
            usize::try_from(u32::from_le_bytes(rest.array()?)).map_err(|_| ReadError::Content)?;
        let data = rest.take(length)?;
        rules.push(TimeZone::tzif("file", data).map_err(|_| ReadError::Content)?);
    }
    let mut names = Vec::new();
    let mut zones = BTreeMap::new();
    let mut areas = Vec::new();
    let mut left = MOST_POINTS;
    for zone in 0..usize::from(rest.u16()?) {
        let name = rest.text()?;
        let index = usize::from(rest.u16()?);
        if index >= rules.len() || zones.insert(name.clone(), index).is_some() {
            return Err(ReadError::Content);
        }
        names.push(name);
        for _ in 0..u32::from_le_bytes(rest.array()?) {
            areas.push(area(rest, zone, &mut left)?);
        }
    }
    if !rest.0.is_empty() {
        return Err(ReadError::Content);
    }
    Ok(ZoneFile {
        made,
        rules_release,
        map_release,
        attribution,
        rules,
        names,
        zones,
        areas,
    })
}

fn area(rest: &mut Rest<'_>, zone: usize, left: &mut usize) -> Result<Area, ReadError> {
    let mut rings = Vec::new();
    let (mut west, mut east, mut south, mut north) = (i64::MAX, i64::MIN, i64::MAX, i64::MIN);
    // A count larger than what follows runs out of bytes: nothing is set aside by a count.
    for _ in 0..rest.varint()? {
        let mut ring = Vec::new();
        let (mut x, mut y) = (0_i64, 0_i64);
        for _ in 0..rest.varint()? {
            x += rest.signed()?;
            y += rest.signed()?;
            // Outside the globe: not a map, and the sums stay small.
            if x.abs() > 1_800_000 || y.abs() > 900_000 {
                return Err(ReadError::Content);
            }
            (west, east) = (west.min(x), east.max(x));
            (south, north) = (south.min(y), north.max(y));
            *left = left.checked_sub(1).ok_or(ReadError::TooLarge)?;
            ring.push((x, y));
        }
        if ring.len() < 3 {
            return Err(ReadError::Content);
        }
        rings.push(ring);
    }
    if rings.is_empty() {
        return Err(ReadError::Content);
    }
    Ok(Area {
        zone,
        rings,
        west,
        east,
        south,
        north,
    })
}

/// What is left to read.
struct Rest<'a>(&'a [u8]);

impl<'a> Rest<'a> {
    fn take(&mut self, length: usize) -> Result<&'a [u8], ReadError> {
        let (taken, rest) = self.0.split_at_checked(length).ok_or(ReadError::Content)?;
        self.0 = rest;
        Ok(taken)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], ReadError> {
        self.take(N)?.try_into().map_err(|_| ReadError::Content)
    }

    fn u16(&mut self) -> Result<u16, ReadError> {
        self.array().map(u16::from_le_bytes)
    }

    fn text(&mut self) -> Result<String, ReadError> {
        let length = usize::from(self.u16()?);
        std::str::from_utf8(self.take(length)?)
            .map(str::to_owned)
            .map_err(|_| ReadError::Content)
    }

    /// Seven bits to a byte, the lowest first; 32 bits at most.
    fn varint(&mut self) -> Result<u32, ReadError> {
        let mut value = 0_u64;
        for shift in (0..35).step_by(7) {
            let [byte] = self.array()?;
            value |= u64::from(byte & 0x7f) << shift;
            if byte < 0x80 {
                return u32::try_from(value).map_err(|_| ReadError::Content);
            }
        }
        Err(ReadError::Content)
    }

    fn signed(&mut self) -> Result<i64, ReadError> {
        let value = i64::from(self.varint()?);
        Ok((value >> 1) ^ -(value & 1))
    }
}
