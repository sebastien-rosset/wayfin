//! GRIB edition 1 messages (SPEC-0288): regular latitude and longitude grids with simple packing,
//! which is what Saildocs sends. Every length is checked against the bytes that are there.

use super::decode::{Packed, Packing, Raster, Scan, Simple};
use super::message::{Contents, Corners, regular, unix_seconds};
use super::{Identity, Limits, Quantity, Refusal, Skip};

/// The number of `N` big-endian octets from `at`, counted from 0.
fn number<const N: usize>(section: &[u8], at: usize) -> Result<u32, Refusal> {
    let octets = section
        .get(at..)
        .and_then(|rest| rest.first_chunk::<N>())
        .ok_or(Refusal::Malformed)?;
    Ok(octets
        .iter()
        .fold(0, |number, &octet| number << 8 | u32::from(octet)))
}

fn octet(section: &[u8], at: usize) -> Result<u8, Refusal> {
    section.get(at).copied().ok_or(Refusal::Malformed)
}

/// A negative number is its magnitude with the highest bit set.
fn signed<const N: usize>(section: &[u8], at: usize) -> Result<i64, Refusal> {
    let raw = number::<N>(section, at)?;
    let sign = 1 << (8 * N - 1);
    let magnitude = i64::from(raw & (sign - 1));
    Ok(if raw & sign == 0 {
        magnitude
    } else {
        -magnitude
    })
}

/// A floating point number as IBM wrote it: a sign, a power of 16 in excess of 64, and a fraction
/// of 24 bits.
fn ibm(section: &[u8], at: usize) -> Result<f64, Refusal> {
    let raw = number::<4>(section, at)?;
    let fraction = f64::from(raw & 0x00FF_FFFF) / 16_777_216.0;
    let power = i32::try_from(raw >> 24 & 0x7F).map_err(|_| Refusal::Malformed)? - 64;
    let value = fraction * 16_f64.powi(power);
    Ok(if raw >> 31 == 0 { value } else { -value })
}

/// The section at the start of `rest`, whose first three octets are its length, and what follows.
fn section(rest: &[u8], least: usize) -> Result<(&[u8], &[u8]), Refusal> {
    let length = number::<3>(rest, 0)? as usize;
    if length < least {
        return Err(Refusal::BadLength);
    }
    rest.split_at_checked(length).ok_or(Refusal::BadLength)
}

/// Reads the message at the start of `rest`, whose edition is 1, and says how long it is.
pub(super) fn read_message<'a>(
    rest: &'a [u8],
    limits: Limits,
    contents: &mut Contents<'a>,
) -> Result<usize, Refusal> {
    let length = number::<3>(rest, 4)? as usize;
    // Messages of 8 MB and more are written in a way of ECMWF's own, which is not read.
    if !(12..0x80_0000).contains(&length) {
        return Err(Refusal::BadLength);
    }
    let message = rest.get(..length).ok_or(Refusal::Truncated)?;
    let body = message.strip_suffix(b"7777").ok_or(Refusal::BadLength)?;
    let (product, mut body) = section(&body[8..], 28)?;
    let flags = octet(product, 7)?;
    let mut grid = None;
    if flags & 0x80 != 0 {
        let (described, after) = section(body, 32)?;
        (grid, body) = (Some(described), after);
    }
    let mut bitmap = None;
    if flags & 0x40 != 0 {
        let (said, after) = section(body, 6)?;
        (bitmap, body) = (Some(said), after);
    }
    let (data, left) = section(body, 11)?;
    if !left.is_empty() {
        return Err(Refusal::BadLength);
    }
    match field(product, grid, bitmap, data, limits)? {
        Ok(packed) => contents.fields.push(packed),
        Err(reason) => contents.skipped.add(reason, 1),
    }
    Ok(length)
}

/// The quantity of a parameter of WMO's table 2, at a level it is read at.
fn quantity(product: &[u8]) -> Result<Result<Quantity, Skip>, Refusal> {
    let (table, centre) = (octet(product, 3)?, octet(product, 4)?);
    // Tables from 128 on are a centre's own.
    if !(1..=3).contains(&table) {
        return Ok(Err(Skip::Quantity));
    }
    let quantity = match (octet(product, 8)?, centre) {
        (2, _) => Quantity::Pressure,
        (33, _) => Quantity::WindEastward,
        (34, _) => Quantity::WindNorthward,
        // NCEP's own number for the gust.
        (180, 7) => Quantity::Gust,
        (100, _) => Quantity::WaveHeight,
        (107, _) => Quantity::PrimaryWaveDirection,
        (108, _) => Quantity::PrimaryWavePeriod,
        _ => return Ok(Err(Skip::Quantity)),
    };
    // Code table 3: 1 the surface, 102 mean sea level, 105 a height above ground.
    let (kind, level) = (octet(product, 9)?, number::<2>(product, 10)?);
    let ten_metres = kind == 105 && level == 10;
    let at_level = match quantity {
        Quantity::WindEastward | Quantity::WindNorthward => ten_metres,
        Quantity::Gust => kind == 1 || ten_metres,
        Quantity::Pressure => kind == 102,
        _ => kind == 1 || kind == 102,
    };
    Ok(if at_level {
        Ok(quantity)
    } else {
        Err(Skip::Level)
    })
}

/// The run and the valid time, in Unix seconds.
fn times(product: &[u8]) -> Result<Result<(i64, i64), Skip>, Refusal> {
    let at = |at| octet(product, at).map(i64::from);
    let year = (at(24)? - 1) * 100 + at(12)?;
    let run = unix_seconds(year, at(13)?, at(14)?, at(15)?, at(16)?, 0)?;
    let unit = match at(17)? {
        0 => 60,
        1 => 3_600,
        2 => 86_400,
        10 => 3 * 3_600,
        11 => 6 * 3_600,
        12 => 12 * 3_600,
        254 => 1,
        _ => return Ok(Err(Skip::Product)),
    };
    // Code table 5: a forecast after P1, an analysis, or a forecast whose P1 takes two octets.
    let after = match at(20)? {
        0 => at(18)?,
        1 => 0,
        10 => i64::from(number::<2>(product, 18)?),
        _ => return Ok(Err(Skip::Product)),
    };
    Ok(Ok((run, run + after * unit)))
}

/// The number of points and the grid, if it is one of latitude and longitude.
fn raster(described: &[u8], limits: Limits) -> Result<Option<(usize, Raster)>, Refusal> {
    let (columns, rows) = (number::<2>(described, 6)?, number::<2>(described, 8)?);
    // Code table 6: 0 is latitude and longitude. A row of no fixed length has all bits set.
    if octet(described, 5)? != 0 || columns == 0xFFFF || rows == 0xFFFF {
        return Ok(None);
    }
    let (columns, rows) = (columns as usize, rows as usize);
    let points = columns
        .checked_mul(rows)
        .filter(|&points| points > 0 && points <= limits.points)
        .ok_or(Refusal::BadPointCount)?;
    let scan = octet(described, 27)?;
    if scan & 0x1F != 0 {
        return Ok(None);
    }
    // Millidegrees in the file.
    let angle = |at| signed::<3>(described, at).map(|angle| angle * 1_000);
    let increment = |at| {
        number::<2>(described, at).map(|step| {
            if step == 0xFFFF {
                u32::MAX
            } else {
                step * 1_000
            }
        })
    };
    let raster = regular(Corners {
        columns,
        rows,
        scan: Scan(scan),
        first: (angle(10)?, angle(13)?),
        last: (angle(17)?, angle(20)?),
        increments: (increment(23)?, increment(25)?),
    })?;
    Ok(Some((points, raster)))
}

fn field<'a>(
    product: &'a [u8],
    described: Option<&'a [u8]>,
    bitmap: Option<&'a [u8]>,
    data: &'a [u8],
    limits: Limits,
) -> Result<Result<Packed<'a>, Skip>, Refusal> {
    let quantity = match quantity(product)? {
        Ok(quantity) => quantity,
        Err(reason) => return Ok(Err(reason)),
    };
    let (run, valid) = match times(product)? {
        Ok(times) => times,
        Err(reason) => return Ok(Err(reason)),
    };
    // A grid known only by its number is not read.
    let Some(described) = described else {
        return Ok(Err(Skip::Grid));
    };
    let Some((points, raster)) = raster(described, limits)? else {
        return Ok(Err(Skip::Grid));
    };
    let mut encoded = points;
    if let Some(bitmap) = bitmap {
        // A bitmap the centre defines elsewhere is not read.
        if number::<2>(bitmap, 4)? != 0 {
            return Ok(Err(Skip::Product));
        }
        if bitmap.len() < 6 + points.div_ceil(8) {
            return Err(Refusal::BadLength);
        }
        // Bits past the last point are padding.
        encoded = (0..points)
            .filter(|index| bitmap[6 + index / 8] & (0x80 >> (index % 8)) != 0)
            .count();
    }
    // Flags: spherical harmonics, second order packing, integers and more flags are not read.
    if octet(data, 3)? & 0xF0 != 0 {
        return Ok(Err(Skip::Product));
    }
    let scale = |section, at| {
        signed::<2>(section, at).and_then(|n| i16::try_from(n).map_err(|_| Refusal::Malformed))
    };
    let packing = Simple {
        reference: ibm(data, 6)?,
        binary: scale(data, 4)?,
        decimal: scale(product, 26)?,
        bits: octet(data, 10)?,
    };
    Ok(Ok(Packed {
        codes: super::decode::Codes::Types,
        identity: Identity {
            centre: u16::from(octet(product, 4)?),
            process: octet(product, 5)?,
            run,
            member: None,
        },
        quantity,
        scale: 1.0,
        valid,
        interval_start: None,
        statistic: None,
        raster,
        packing: Packing::Edition1(packing),
        encoded,
        representation: &[],
        bitmap,
        data,
        partner: None,
        mesh: None,
    }))
}
