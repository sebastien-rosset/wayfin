//! A tile as bytes: a version, then each kind of entry with its length, and each place as the
//! difference from the one before.

use super::{Area, Line, Mark, Place, Tile};
use crate::pieces::bytes::{Reader, Writer};

const VERSION: u8 = 1;

fn put_place(to: &mut Writer, last: &mut Place, at: Place) {
    for axis in 0..2 {
        let step = i32::from(at[axis]) - i32::from(last[axis]);
        // Small either way round zero is small.
        to.number(((step << 1) ^ (step >> 31)) as u32);
    }
    *last = at;
}

fn put_places(to: &mut Writer, places: &[Place]) {
    to.length(places.len());
    let mut last = [0, 0];
    for &at in places {
        put_place(to, &mut last, at);
    }
}

fn place(from: &mut Reader<'_>, last: &mut Place) -> Option<Place> {
    for part in last.iter_mut() {
        let n = from.number()?;
        let step = (n >> 1) as i32 ^ -((n & 1) as i32);
        *part = i16::try_from(i32::from(*part).checked_add(step)?).ok()?;
    }
    Some(*last)
}

fn places(from: &mut Reader<'_>) -> Option<Vec<Place>> {
    let count = from.length(2)?;
    let mut last = [0, 0];
    (0..count).map(|_| place(from, &mut last)).collect()
}

fn float(from: &mut Reader<'_>) -> Option<f32> {
    let mut bytes = [0; 4];
    for byte in &mut bytes {
        *byte = from.byte()?;
    }
    let number = f32::from_le_bytes(bytes);
    number.is_finite().then_some(number)
}

/// The tile as bytes.
#[must_use]
pub fn encode(tile: &Tile) -> Vec<u8> {
    let mut to = Writer::new();
    to.bytes.push(VERSION);
    to.length(tile.areas.len());
    for area in &tile.areas {
        to.number(area.feature);
        put_places(&mut to, &area.corners);
        to.length(area.triangles.len());
        for &corner in &area.triangles {
            to.number(corner);
        }
    }
    to.length(tile.lines.len());
    for line in &tile.lines {
        to.number(line.edge);
        to.bytes.extend_from_slice(&line.along.to_le_bytes());
        put_places(&mut to, &line.places);
    }
    to.length(tile.marks.len());
    let mut last = [0, 0];
    for mark in &tile.marks {
        to.number(mark.feature);
        put_place(&mut to, &mut last, mark.at);
        match mark.depth {
            Some(depth) => {
                to.bytes.push(1);
                to.bytes.extend_from_slice(&depth.to_le_bytes());
            }
            None => to.bytes.push(0),
        }
    }
    to.bytes
}

/// The tile of the bytes, if they are one.
#[must_use]
pub fn decode(bytes: &[u8]) -> Option<Tile> {
    let mut from = Reader::new(bytes);
    if from.byte()? != VERSION {
        return None;
    }
    let mut tile = Tile::default();
    for _ in 0..from.length(3)? {
        let feature = from.number()?;
        let corners = places(&mut from)?;
        let count = from.length(1)?;
        if count % 3 != 0 {
            return None;
        }
        let triangles = (0..count)
            .map(|_| {
                let corner = from.number()?;
                ((corner as usize) < corners.len()).then_some(corner)
            })
            .collect::<Option<_>>()?;
        tile.areas.push(Area {
            feature,
            corners,
            triangles,
        });
    }
    for _ in 0..from.length(6)? {
        tile.lines.push(Line {
            edge: from.number()?,
            along: float(&mut from)?,
            places: places(&mut from)?,
        });
    }
    let mut last = [0, 0];
    for _ in 0..from.length(4)? {
        let feature = from.number()?;
        let at = place(&mut from, &mut last)?;
        let depth = match from.byte()? {
            0 => None,
            1 => Some(float(&mut from)?),
            _ => return None,
        };
        tile.marks.push(Mark { feature, at, depth });
    }
    from.rest.is_empty().then_some(tile)
}
