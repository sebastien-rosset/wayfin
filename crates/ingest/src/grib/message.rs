//! The framing and the headers of GRIB2 messages. Every length is checked against the bytes that
//! are there before anything is read with it (ADR-0046).

use super::cells::Cells;
use super::decode::{Codes, Packed, Packing, Raster, Scan, supported};
use super::projected::{Kind, Projected, Said};
use super::{Grid, Identity, Limits, Quantity, Refusal, Skip, Statistic};
use geodesy::Angle;

/// What a file holds.
pub(super) struct Contents<'a> {
    pub fields: Vec<Packed<'a>>,
    /// The fields of the latitudes (`true`) and longitudes of the cells of unstructured grids.
    pub positions: Vec<(bool, Packed<'a>)>,
    pub skipped: Skipped,
}

/// Counts of the fields that are not read.
#[derive(Default)]
pub(super) struct Skipped(Vec<(Skip, usize)>);

impl Skipped {
    pub fn add(&mut self, reason: Skip, count: usize) {
        if count == 0 {
            return;
        }
        match self.0.iter_mut().find(|(known, _)| *known == reason) {
            Some((_, total)) => *total += count,
            None => self.0.push((reason, count)),
        }
    }

    pub fn into_counts(self) -> Vec<(Skip, usize)> {
        self.0
    }
}

/// The bytes of one section, read at octet offsets from its start.
#[derive(Clone, Copy)]
struct Section<'a>(&'a [u8]);

impl<'a> Section<'a> {
    fn bytes<const N: usize>(self, at: usize) -> Result<[u8; N], Refusal> {
        self.0
            .get(at..)
            .and_then(|rest| rest.first_chunk::<N>())
            .copied()
            .ok_or(Refusal::Malformed)
    }

    fn u8(self, at: usize) -> Result<u8, Refusal> {
        self.bytes::<1>(at).map(|[byte]| byte)
    }

    fn u16(self, at: usize) -> Result<u16, Refusal> {
        self.bytes(at).map(u16::from_be_bytes)
    }

    fn u32(self, at: usize) -> Result<u32, Refusal> {
        self.bytes(at).map(u32::from_be_bytes)
    }

    /// GRIB2 writes a negative number as its magnitude with the highest bit set.
    fn signed(self, at: usize) -> Result<i64, Refusal> {
        let raw = self.u32(at)?;
        let magnitude = i64::from(raw & 0x7FFF_FFFF);
        Ok(if raw >> 31 == 0 {
            magnitude
        } else {
            -magnitude
        })
    }
}

/// Reads every message of a file.
pub(super) fn walk(bytes: &[u8], limits: Limits) -> Result<Contents<'_>, Refusal> {
    let mut contents = Contents {
        fields: Vec::new(),
        positions: Vec::new(),
        skipped: Skipped::default(),
    };
    let mut rest = bytes;
    loop {
        let first = rest.len() == bytes.len();
        let starts = rest.len().min(4);
        if rest.is_empty() || rest[..starts] != b"GRIB"[..starts] {
            return Err(if first {
                Refusal::NotGrib
            } else {
                Refusal::BadLength
            });
        }
        match rest.get(7) {
            Some(2) => {}
            Some(1) => {
                let length = super::edition1::read_message(rest, limits, &mut contents)?;
                rest = &rest[length..];
                if rest.is_empty() {
                    return Ok(contents);
                }
                continue;
            }
            Some(_) => return Err(Refusal::NotGrib),
            None => return Err(Refusal::Truncated),
        }
        let header = rest.first_chunk::<16>().ok_or(Refusal::Truncated)?;
        let mut length = [0; 8];
        length.copy_from_slice(&header[8..]);
        let length = usize::try_from(u64::from_be_bytes(length)).map_err(|_| Refusal::Truncated)?;
        if length < 20 {
            return Err(Refusal::BadLength);
        }
        let message = rest.get(..length).ok_or(Refusal::Truncated)?;
        if !message.ends_with(b"7777") {
            return Err(Refusal::BadLength);
        }
        read_message(header[6], &message[16..length - 4], limits, &mut contents)?;
        rest = &rest[length..];
        if rest.is_empty() {
            return Ok(contents);
        }
    }
}

/// What the start of a message says.
pub(super) fn heading(bytes: &[u8]) -> Result<super::Heading, Refusal> {
    let header = bytes.first_chunk::<16>().ok_or(Refusal::Truncated)?;
    if !header.starts_with(b"GRIB") || header[7] != 2 {
        return Err(Refusal::NotGrib);
    }
    let mut length = [0; 8];
    length.copy_from_slice(&header[8..]);
    let length = u64::from_be_bytes(length);
    if length < 20 {
        return Err(Refusal::BadLength);
    }
    let mut body = &bytes[16..];
    let mut reference = None;
    loop {
        let size = Section(body).u32(0).map_err(|_| Refusal::Truncated)?;
        let size = usize::try_from(size).map_err(|_| Refusal::BadLength)?;
        if size < 5 {
            return Err(Refusal::BadLength);
        }
        let (section, rest) = body.split_at_checked(size).ok_or(Refusal::Truncated)?;
        body = rest;
        let section = Section(section);
        match section.u8(4)? {
            1 => reference = Some(identification(section)?),
            4 => {
                let (centre, run) = reference.ok_or(Refusal::Malformed)?;
                let product = product(header[6], centre, section)?.ok();
                let valid = product
                    .and_then(|product| product.end.or_else(|| run.checked_add(product.forecast)));
                return Ok(super::Heading {
                    length,
                    run,
                    valid: valid.unwrap_or(run),
                    quantity: product.map(|product| product.quantity),
                });
            }
            _ => {}
        }
    }
}

/// What the sections before a field's data have said.
#[derive(Default)]
struct State<'a> {
    reference: Option<(u16, i64)>,
    points: Option<usize>,
    raster: Option<Raster>,
    product: Option<Result<Product, Skip>>,
    /// Whether the field is the latitude or the longitude of cells.
    position: Option<bool>,
    representation: Option<&'a [u8]>,
    bitmap: Option<Bitmap<'a>>,
    previous_bitmap: Option<Bitmap<'a>>,
}

/// The bitmap that applies to a field, with its points counted once: several fields can use one.
#[derive(Clone, Copy)]
enum Bitmap<'a> {
    /// Section 6, whole, the number of points it covers and of those it keeps.
    Here {
        section: &'a [u8],
        points: usize,
        present: usize,
    },
    /// One that the centre defines elsewhere.
    Elsewhere,
}

fn read_message<'a>(
    discipline: u8,
    mut body: &'a [u8],
    limits: Limits,
    contents: &mut Contents<'a>,
) -> Result<(), Refusal> {
    let mut state = State::default();
    let mut previous = 0;
    while !body.is_empty() {
        let length = Section(body).u32(0).map_err(|_| Refusal::BadLength)?;
        let length = usize::try_from(length).map_err(|_| Refusal::BadLength)?;
        if length < 5 {
            return Err(Refusal::BadLength);
        }
        let (bytes, rest) = body.split_at_checked(length).ok_or(Refusal::BadLength)?;
        body = rest;
        let section = Section(bytes);
        let number = section.u8(4)?;
        let follows = match number {
            1 => previous == 0,
            2 => previous == 1 || previous == 7,
            3 => matches!(previous, 1 | 2 | 7),
            4 => previous == 3 || previous == 7,
            5..=7 => previous == number - 1,
            _ => false,
        };
        if !follows {
            return Err(Refusal::Malformed);
        }
        previous = number;
        match number {
            1 => state.reference = Some(identification(section)?),
            3 => {
                let (points, raster) = grid(section, limits)?;
                state.points = Some(points);
                state.raster = raster;
            }
            4 => {
                let centre = state.reference.map_or(0, |(centre, _)| centre);
                state.product = Some(product(discipline, centre, section)?);
                // Parameter category 191, numbers 1 and 2: the latitude and the longitude.
                state.position = match (discipline, section.u8(9)?, section.u8(10)?) {
                    (0, 191, number @ (1 | 2)) => Some(number == 1),
                    _ => None,
                };
            }
            5 => state.representation = Some(bytes),
            6 => match section.u8(5)? {
                0 => {
                    let points = state.points.ok_or(Refusal::Malformed)?;
                    if bytes.len() != 6 + points.div_ceil(8) {
                        return Err(Refusal::BadLength);
                    }
                    // Bits past the last point are padding.
                    let present = bytes[6..]
                        .iter()
                        .enumerate()
                        .map(|(at, byte)| {
                            let kept = (points - at * 8).min(8);
                            (byte.checked_shr(8 - kept as u32).unwrap_or(0)).count_ones() as usize
                        })
                        .sum();
                    state.bitmap = Some(Bitmap::Here {
                        section: bytes,
                        points,
                        present,
                    });
                    state.previous_bitmap = state.bitmap;
                }
                254 => {
                    state.bitmap = Some(state.previous_bitmap.ok_or(Refusal::Malformed)?);
                }
                255 => state.bitmap = None,
                _ => state.bitmap = Some(Bitmap::Elsewhere),
            },
            7 => field(&state, bytes, contents)?,
            _ => {}
        }
    }
    if previous == 7 {
        Ok(())
    } else {
        Err(Refusal::Malformed)
    }
}

/// Section 1: the originating centre and the reference time in Unix seconds.
fn identification(section: Section<'_>) -> Result<(u16, i64), Refusal> {
    Ok((section.u16(5)?, date_time(section, 12)?))
}

/// Unix seconds of a year (two octets), month, day, hour, minute and second.
fn date_time(section: Section<'_>, at: usize) -> Result<i64, Refusal> {
    let year = i64::from(section.u16(at)?);
    let [month, day, hour, minute, second] = section.bytes::<5>(at + 2)?.map(i64::from);
    unix_seconds(year, month, day, hour, minute, second)
}

/// Unix seconds of a Gregorian date and time of day.
pub(super) fn unix_seconds(
    year: i64,
    month: i64,
    day: i64,
    hour: i64,
    minute: i64,
    second: i64,
) -> Result<i64, Refusal> {
    if !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || hour > 23
        || minute > 59
        || second > 60
    {
        return Err(Refusal::Malformed);
    }
    // Days since 1970-01-01 of a Gregorian date, with the year starting in March.
    let year = if month <= 2 { year - 1 } else { year };
    let of_era = year.rem_euclid(400);
    let of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let day_of_era = of_era * 365 + of_era / 4 - of_era / 100 + of_year;
    let days = year.div_euclid(400) * 146_097 + day_of_era - 719_468;
    Ok(days * 86_400 + hour * 3_600 + minute * 60 + second)
}

const MICRO: i64 = 1_000_000;
const TURN: i64 = 360 * MICRO;

/// Template 3.101: cells with no positions, under the name of their grid.
fn unstructured(section: Section<'_>, count: usize) -> Result<Raster, Refusal> {
    let nothing = Angle::from_degrees(0.0);
    Ok(Raster {
        // Made when the positions of the cells are known.
        grid: Grid {
            south: nothing,
            west: nothing,
            latitude_step: nothing,
            longitude_step: nothing,
            rows: 0,
            columns: 0,
        },
        scan: Scan(0x40),
        projected: None,
        cells: Some(Cells {
            count,
            name: section.bytes(19)?,
        }),
    })
}

/// Templates 3.10, 3.20 and 3.30: a Mercator, polar stereographic or Lambert conformal grid, if it
/// is one that is read.
fn projected(
    section: Section<'_>,
    template: u16,
    points: usize,
    limits: Limits,
) -> Result<Option<Raster>, Refusal> {
    let number = |at| {
        section
            .u32(at)
            .map(|n| usize::try_from(n).unwrap_or(usize::MAX))
    };
    let (columns, rows) = (number(30)?, number(34)?);
    if columns.checked_mul(rows) != Some(points) {
        return Err(Refusal::BadPointCount);
    }
    // Code table 3.2: the shape of the earth, a sphere.
    let radius = match section.u8(14)? {
        0 => 6_367_470.0,
        1 => f64::from(section.u32(16)?) * 10_f64.powi(-i32::from(section.u8(15)?)),
        6 => 6_371_229.0,
        _ => return Ok(None),
    };
    let degrees = |at| {
        #[allow(clippy::cast_precision_loss)]
        section.signed(at).map(|angle| angle as f64 / 1e6)
    };
    let metres = |at| section.u32(at).map(|mm| f64::from(mm) / 1e3);
    // Points that go east, then north.
    let scan = section.u8(if template == 10 { 59 } else { 64 })?;
    if scan != 0x40 {
        return Ok(None);
    }
    let (kind, spacing) = match template {
        10 => {
            // A grid turned from the equator is not read.
            if section.u32(60)? != 0 {
                return Ok(None);
            }
            (Kind::Mercator, (metres(64)?, metres(68)?))
        }
        20 => {
            // Flag table 3.5: bit 1, the South Pole; bit 2, both poles, which is not read.
            let centre = section.u8(63)?;
            if centre & 0x40 != 0 {
                return Ok(None);
            }
            let kind = Kind::Polar {
                central: degrees(51)?,
                south: centre & 0x80 != 0,
            };
            (kind, (metres(55)?, metres(59)?))
        }
        _ => {
            // The North Pole on the plane, one centre.
            if section.u8(63)? != 0 {
                return Ok(None);
            }
            let kind = Kind::Lambert {
                central: degrees(51)?,
                parallels: (degrees(65)?, degrees(69)?),
            };
            (kind, (metres(55)?, metres(59)?))
        }
    };
    let said = Said {
        radius,
        columns,
        rows,
        first: (degrees(38)?, degrees(42)?),
        true_at: degrees(47)?,
        spacing,
        kind,
    };
    // Flag table 3.3, bit 5: winds along the grid's axes.
    let turns = section.u8(46)? & 0x08 != 0;
    Ok(
        Projected::new(said, turns, limits.points).map(|(projected, grid)| Raster {
            grid,
            scan: Scan(scan),
            projected: Some(projected),
            cells: None,
        }),
    )
}

/// Section 3: the number of points and, for a grid that is read, where they are.
fn grid(section: Section<'_>, limits: Limits) -> Result<(usize, Option<Raster>), Refusal> {
    let points = usize::try_from(section.u32(6)?).map_err(|_| Refusal::BadPointCount)?;
    if points == 0 || points > limits.points {
        return Err(Refusal::BadPointCount);
    }
    let list_octets = section.u8(10)?;
    if section.u16(12)? == 101 && list_octets == 0 {
        return Ok((points, Some(unstructured(section, points)?)));
    }
    let template = section.u16(12)?;
    if matches!(template, 10 | 20 | 30) && list_octets == 0 {
        return Ok((points, projected(section, template, points, limits)?));
    }
    if section.u16(12)? != 0 || list_octets != 0 {
        return Ok((points, None));
    }
    let columns = section.u32(30)?;
    let rows = section.u32(34)?;
    if u64::from(columns) * u64::from(rows) != points as u64 {
        return Err(Refusal::BadPointCount);
    }
    // Angles in other units than millionths of a degree, and offset points, are not read.
    let basic = section.u32(38)?;
    let scan = section.u8(71)?;
    if (basic != 0 && basic != u32::MAX) || scan & 0x0F != 0 {
        return Ok((points, None));
    }
    let columns = usize::try_from(columns).map_err(|_| Refusal::BadPointCount)?;
    let rows = usize::try_from(rows).map_err(|_| Refusal::BadPointCount)?;
    let raster = regular(Corners {
        columns,
        rows,
        scan: Scan(scan),
        first: (section.signed(46)?, section.signed(50)?),
        last: (section.signed(55)?, section.signed(59)?),
        increments: (section.u32(63)?, section.u32(67)?),
    })?;
    Ok((points, Some(raster)))
}

/// A regular grid as a file says it: angles in millionths of a degree, latitude first.
pub(super) struct Corners {
    pub columns: usize,
    pub rows: usize,
    pub scan: Scan,
    pub first: (i64, i64),
    pub last: (i64, i64),
    /// Of longitude and of latitude; `u32::MAX` where the file gives none.
    pub increments: (u32, u32),
}

/// The grid between two corners.
pub(super) fn regular(corners: Corners) -> Result<Raster, Refusal> {
    let Corners {
        columns,
        rows,
        scan,
        first: (first_latitude, first_longitude),
        last: (last_latitude, last_longitude),
        increments,
    } = corners;
    let (west, east) = if scan.westward() {
        (last_longitude, first_longitude)
    } else {
        (first_longitude, last_longitude)
    };
    // The steps come from the ends, which are exact; an increment may be rounded or left out.
    let step = |span: i64, count: usize, increment: u32| -> f64 {
        // Counts are within the limit of points, so the casts are exact.
        #[allow(clippy::cast_precision_loss)]
        if count > 1 {
            span as f64 / (count - 1) as f64
        } else if increment == u32::MAX {
            0.0
        } else {
            f64::from(increment)
        }
    };
    let longitude_span = match (east - west).rem_euclid(TURN) {
        0 => TURN,
        span => span,
    };
    let latitude_span = (last_latitude - first_latitude).abs();
    let longitude_step = step(longitude_span, columns, increments.0);
    let latitude_step = step(latitude_span, rows, increments.1);
    let south = first_latitude.min(last_latitude);
    let north = first_latitude.max(last_latitude);
    let order_fits = rows == 1 || (first_latitude < last_latitude) == scan.northward();
    if south < -90 * MICRO || north > 90 * MICRO || !order_fits {
        return Err(Refusal::Malformed);
    }
    let degrees = |micro: f64| Angle::from_degrees(micro / 1e6);
    let west = (west + TURN / 2).rem_euclid(TURN) - TURN / 2;
    // At most half a turn in millionths, so the casts are exact.
    #[allow(clippy::cast_precision_loss)]
    let grid = Grid {
        south: degrees(south as f64),
        west: degrees(west as f64),
        latitude_step: degrees(latitude_step),
        longitude_step: degrees(longitude_step),
        rows,
        columns,
    };
    Ok(Raster {
        grid,
        scan,
        projected: None,
        cells: None,
    })
}

/// What section 4 says of a field that is read.
#[derive(Clone, Copy)]
struct Product {
    quantity: Quantity,
    /// What the file's values are multiplied by to be in the quantity's unit.
    scale: f32,
    /// What the values are codes of, where they are types.
    codes: Codes,
    process: u8,
    member: Option<u8>,
    /// Seconds from the reference time to the value, or to the start of its interval.
    forecast: i64,
    /// The end of the interval, in Unix seconds, and what the value says of it.
    end: Option<i64>,
    statistic: Option<Statistic>,
}

fn product(
    discipline: u8,
    centre: u16,
    section: Section<'_>,
) -> Result<Result<Product, Skip>, Refusal> {
    // Templates 4.0 and 4.1 are at one time, 4.8 and 4.11 over an interval.
    let (member_at, end_at) = match section.u16(7)? {
        0 => (None, None),
        1 => (Some(35), None),
        8 => (None, Some(34)),
        11 => (Some(35), Some(37)),
        _ => return Ok(Err(Skip::Product)),
    };
    let quantity = match (discipline, section.u8(9)?, section.u8(10)?) {
        (0, 2, 2) => Quantity::WindEastward,
        (0, 2, 3) => Quantity::WindNorthward,
        (0, 2, 22) => Quantity::Gust,
        (0, 3, 0 | 1) => Quantity::Pressure,
        // NCEP's own number for pressure at mean sea level, as its regional models give it.
        (0, 3, 198) if centre == 7 => Quantity::Pressure,
        (0, 6, 1) => Quantity::CloudCover,
        // ECMWF's own number for the total cloud cover, as a part and not percent.
        (0, 6, 192) if centre == 98 => Quantity::CloudCover,
        (0, 1, 7) => Quantity::PrecipitationRate,
        // A rate at one time, or a total over an interval: told apart by the statistic below.
        (0, 1, 52) => Quantity::PrecipitationRate,
        (0, 1, 8) => Quantity::Precipitation,
        (0, 6, 3) => Quantity::LowCloud,
        (0, 6, 4) => Quantity::MiddleCloud,
        (0, 6, 5) => Quantity::HighCloud,
        // ECMWF's own numbers, as parts.
        (0, 6, 193) if centre == 98 => Quantity::LowCloud,
        (0, 6, 194) if centre == 98 => Quantity::MiddleCloud,
        (0, 6, 195) if centre == 98 => Quantity::HighCloud,
        // DWD's own number for all three, told apart by the layer.
        (0, 6, 22) if centre == 78 => match dwd_layer(section)? {
            Some(layer) => layer,
            None => return Ok(Err(Skip::Level)),
        },
        (0, 19, 0) => Quantity::Visibility,
        (0, 19, 25) if centre == 78 => Quantity::PrecipitationType,
        (0, 1, 19) => Quantity::PrecipitationType,
        (0, 1, 33) => Quantity::RainFlag,
        (0, 1, 34) => Quantity::FreezingRainFlag,
        (0, 1, 35) => Quantity::IcePelletsFlag,
        (0, 1, 36) => Quantity::SnowFlag,
        // NCEP's own numbers for the flags.
        (0, 1, 192) if centre == 7 => Quantity::RainFlag,
        (0, 1, 193) if centre == 7 => Quantity::FreezingRainFlag,
        (0, 1, 194) if centre == 7 => Quantity::IcePelletsFlag,
        (0, 1, 195) if centre == 7 => Quantity::SnowFlag,
        (10, 0, 3) => Quantity::WaveHeight,
        (10, 0, 10) => Quantity::PrimaryWaveDirection,
        (10, 0, 14) => Quantity::MeanWaveDirection,
        (10, 0, 11) => Quantity::PrimaryWavePeriod,
        (10, 0, 15) => Quantity::MeanWavePeriod,
        (10, 0, 34) => Quantity::PeakWavePeriod,
        _ => return Ok(Err(Skip::Quantity)),
    };
    let surface = section.u8(22)?;
    // 10 m above ground, whatever power of ten the value is written with.
    let ten_metres = surface == 103 && {
        let scale = section.u8(23)?;
        let value = f64::from(section.u32(24)?);
        let power = i32::from(scale & 0x7F) * if scale & 0x80 == 0 { -1 } else { 1 };
        (value * 10_f64.powi(power) - 10.0).abs() < 1e-6
    };
    let level = match quantity {
        Quantity::WindEastward | Quantity::WindNorthward => ten_metres,
        Quantity::Gust => surface == 1 || ten_metres,
        Quantity::Pressure => surface == 101,
        // The ground, or the whole atmosphere: a layer of cloud has another level.
        Quantity::CloudCover => surface == 1 || surface == 10,
        Quantity::PrecipitationRate
        | Quantity::Precipitation
        | Quantity::Visibility
        | Quantity::PrecipitationType
        | Quantity::RainFlag
        | Quantity::FreezingRainFlag
        | Quantity::IcePelletsFlag
        | Quantity::SnowFlag => surface == 1,
        // The parameter says which layer; NCEP gives it a level of its own, others the ground or
        // a pressure.
        Quantity::LowCloud | Quantity::MiddleCloud | Quantity::HighCloud => {
            matches!(surface, 1 | 100 | 214 | 224 | 234)
        }
        _ => surface == 1 || surface == 101,
    };
    if !level {
        return Ok(Err(Skip::Level));
    }
    let unit = match section.u8(17)? {
        0 => 60,
        1 => 3_600,
        2 => 86_400,
        10 => 3 * 3_600,
        11 => 6 * 3_600,
        12 => 12 * 3_600,
        13 => 1,
        // Months, years and longer have no fixed length.
        _ => return Ok(Err(Skip::Product)),
    };
    // Octet of the statistic, after the end of the interval: the number of time ranges (1), the
    // number of missing values (4), then the first range (code table 4.10).
    let statistic = match end_at.map(|at| section.u8(at + 12)).transpose()? {
        None => None,
        Some(0) => Some(Statistic::Average),
        Some(1) => Some(Statistic::Accumulation),
        Some(2) => Some(Statistic::Maximum),
        Some(3) => Some(Statistic::Minimum),
        // Differences and the rest are not what these quantities are.
        Some(_) => return Ok(Err(Skip::Product)),
    };
    let total_parameter = section.u8(10)? == 52;
    let quantity = match (quantity, statistic) {
        (Quantity::PrecipitationRate, Some(Statistic::Accumulation)) if total_parameter => {
            Quantity::Precipitation
        }
        (Quantity::Precipitation, Some(Statistic::Accumulation)) => Quantity::Precipitation,
        // A total is accumulated; cloud and a rate are read at one time only.
        (Quantity::Precipitation, _) => return Ok(Err(Skip::Product)),
        (
            Quantity::PrecipitationRate
            | Quantity::CloudCover
            | Quantity::LowCloud
            | Quantity::MiddleCloud
            | Quantity::HighCloud
            | Quantity::Visibility
            | Quantity::PrecipitationType
            | Quantity::RainFlag
            | Quantity::FreezingRainFlag
            | Quantity::IcePelletsFlag
            | Quantity::SnowFlag,
            Some(_),
        )
        | (_, Some(Statistic::Accumulation)) => return Ok(Err(Skip::Product)),
        _ => quantity,
    };
    // Cloud cover is in percent, but for ECMWF's own numbers.
    let percent = match quantity {
        Quantity::CloudCover => section.u8(10)? == 1,
        Quantity::LowCloud | Quantity::MiddleCloud | Quantity::HighCloud => section.u8(10)? < 192,
        _ => false,
    };
    let scale = if percent { 0.01 } else { 1.0 };
    let codes = if section.u8(9)? == 19 && quantity == Quantity::PrecipitationType {
        Codes::Weather
    } else {
        Codes::Types
    };
    Ok(Ok(Product {
        quantity,
        scale,
        codes,
        process: section.u8(13)?,
        member: member_at.map(|at| section.u8(at)).transpose()?,
        forecast: section.signed(18)? * unit,
        end: end_at.map(|at| date_time(section, at)).transpose()?,
        statistic,
    }))
}

/// DWD's three layers of cloud begin at 800, 400 and 0 hPa.
fn dwd_layer(section: Section<'_>) -> Result<Option<Quantity>, Refusal> {
    if section.u8(22)? != 100 {
        // Every layer DWD publishes begins at a pressure.
        return Ok(None);
    }
    let scale = section.u8(23)?;
    let value = f64::from(section.u32(24)?);
    let power = i32::from(scale & 0x7F) * if scale & 0x80 == 0 { -1 } else { 1 };
    let pascals = value * 10_f64.powi(power);
    Ok([
        (80_000.0, Quantity::LowCloud),
        (40_000.0, Quantity::MiddleCloud),
        (0.0, Quantity::HighCloud),
    ]
    .into_iter()
    .find(|(level, _)| (pascals - level).abs() < 0.5)
    .map(|(_, quantity)| quantity))
}

/// Section 7 ends a field: check what belongs together and keep it for decoding.
fn field<'a>(
    state: &State<'a>,
    data: &'a [u8],
    contents: &mut Contents<'a>,
) -> Result<(), Refusal> {
    let (Some((centre, run)), Some(points), Some(product), Some(representation)) = (
        state.reference,
        state.points,
        state.product,
        state.representation,
    ) else {
        return Err(Refusal::Malformed);
    };
    let section = Section(representation);
    let encoded = usize::try_from(section.u32(5)?).map_err(|_| Refusal::BadPointCount)?;
    let template = section.u16(9)?;
    // With a bitmap, section 5 counts the points that have a value.
    let (bitmap, present, elsewhere) = match state.bitmap {
        Some(Bitmap::Here {
            section,
            points: covered,
            present,
        }) => {
            if covered != points {
                return Err(Refusal::BadPointCount);
            }
            (Some(section), present, false)
        }
        Some(Bitmap::Elsewhere) => (None, points, true),
        None => (None, points, false),
    };
    if !elsewhere && encoded != present {
        return Err(Refusal::BadPointCount);
    }
    // The positions of cells are kept apart, and are no fields of the file.
    let position = state
        .position
        .filter(|_| state.raster.is_some_and(|raster| raster.cells.is_some()));
    let product = match product {
        Ok(product) => product,
        Err(_) if position.is_some() => Product {
            codes: Codes::Types,
            // Not used: it says only that the values are taken as they are.
            quantity: Quantity::Pressure,
            scale: 1.0,
            process: 0,
            member: None,
            forecast: 0,
            end: None,
            statistic: None,
        },
        Err(reason) => {
            contents.skipped.add(reason, 1);
            return Ok(());
        }
    };
    let Some(raster) = state.raster else {
        contents.skipped.add(Skip::Grid, 1);
        return Ok(());
    };
    let packing = Packing::of(template);
    let packing = packing.filter(|&packing| supported(packing, representation));
    let (Some(packing), false) = (packing, elsewhere) else {
        contents.skipped.add(Skip::Product, 1);
        return Ok(());
    };
    let start = run + product.forecast;
    let packed = Packed {
        identity: Identity {
            centre,
            process: product.process,
            run,
            member: product.member,
        },
        quantity: product.quantity,
        scale: product.scale,
        codes: product.codes,
        valid: product.end.unwrap_or(start),
        interval_start: product.end.map(|_| start),
        statistic: product.statistic,
        raster,
        packing,
        encoded,
        representation,
        bitmap,
        data,
        partner: None,
        mesh: None,
    };
    match position {
        Some(latitude) => contents.positions.push((latitude, packed)),
        None => contents.fields.push(packed),
    }
    Ok(())
}
