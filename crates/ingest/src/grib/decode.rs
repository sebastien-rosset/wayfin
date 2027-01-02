//! The values of one field. The `grib` crate unpacks them (ADR-0046), after the sizes it would
//! allocate from are checked.

use std::collections::hash_map::DefaultHasher;
use std::f32::consts::TAU;
use std::hash::{Hash, Hasher};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use grib::{DecodeLimits, Grib2SubmessageDecoder};

use super::cells::{Cells, Mesh};
use super::projected::Projected;
use super::{Field, Grid, Identity, Quantity, Refusal, Statistic};

/// The scanning mode of code table 3.4.
#[derive(Debug, Clone, Copy)]
pub(super) struct Scan(pub u8);

impl Scan {
    pub fn westward(self) -> bool {
        self.0 & 0x80 != 0
    }

    pub fn northward(self) -> bool {
        self.0 & 0x40 != 0
    }
}

/// A grid, and the order in which the file gives its points.
#[derive(Debug, Clone, Copy)]
pub(super) struct Raster {
    /// The grid of latitude and longitude of the values returned.
    pub grid: Grid,
    pub scan: Scan,
    /// The file's own grid, when it is not that one: a projected grid, or cells.
    pub projected: Option<Projected>,
    pub cells: Option<Cells>,
}

impl Raster {
    /// The rows and columns of the file's grid.
    fn shape(self) -> (usize, usize) {
        if let Some(cells) = self.cells {
            return (1, cells.count);
        }
        self.projected
            .map_or((self.grid.rows, self.grid.columns), |projected| {
                (projected.rows, projected.columns)
            })
    }

    /// The number of points of the file's grid.
    fn points(self) -> usize {
        let (rows, columns) = self.shape();
        rows * columns
    }

    /// Where the point the file gives at `index` is kept: rows from the south, west to east.
    fn place(self, index: usize) -> usize {
        let (rows, columns) = self.shape();
        let columns_first = self.scan.0 & 0x20 != 0;
        let line = if columns_first { rows } else { columns };
        let across = index / line;
        let mut along = index % line;
        if self.scan.0 & 0x10 != 0 && across % 2 == 1 {
            along = line - 1 - along;
        }
        let (mut row, mut column) = if columns_first {
            (along, across)
        } else {
            (across, along)
        };
        if !self.scan.northward() {
            row = rows - 1 - row;
        }
        if self.scan.westward() {
            column = columns - 1 - column;
        }
        row * columns + column
    }
}

/// The packings that are read (code table 5.0).
#[derive(Debug, Clone, Copy)]
pub(super) enum Packing {
    Simple,
    Complex,
    Spatial,
    Jpeg2000,
    Png,
    Ccsds,
    /// GRIB edition 1's simple packing (SPEC-0288).
    Edition1(Simple),
}

/// How edition 1 packs values: each is `(reference + packed * 2^binary) / 10^decimal`.
#[derive(Debug, Clone, Copy)]
pub(super) struct Simple {
    pub reference: f64,
    pub binary: i16,
    pub decimal: i16,
    pub bits: u8,
}

impl Packing {
    pub fn of(template: u16) -> Option<Self> {
        Some(match template {
            0 => Self::Simple,
            2 => Self::Complex,
            3 => Self::Spatial,
            40 => Self::Jpeg2000,
            41 => Self::Png,
            42 => Self::Ccsds,
            _ => return None,
        })
    }
}

/// Whether section 5 asks only for what is read: values that are floating point numbers, the usual
/// ways of grouping and of differencing, and samples of whole octets in a PNG image.
pub(super) fn supported(packing: Packing, five: &[u8]) -> bool {
    let octet = |at: usize| five.get(at).copied();
    let numbers = octet(20) == Some(0);
    // Group splitting by general group splitting, and missing values managed in the three ways.
    let groups = octet(21) == Some(1) && octet(22).is_some_and(|way| way <= 2);
    match packing {
        Packing::Simple | Packing::Jpeg2000 | Packing::Ccsds => numbers,
        Packing::Png => numbers && matches!(octet(19), Some(0 | 8 | 16 | 24 | 32)),
        Packing::Complex => numbers && groups,
        Packing::Spatial => numbers && groups && matches!(octet(47), Some(1 | 2)),
        // Edition 1 has no section 5.
        Packing::Edition1(_) => false,
    }
}

/// What makes a wind component the partner of another.
#[derive(Debug, PartialEq, Eq, Hash)]
pub(super) struct WindKey {
    pub northward: bool,
    identity: Identity,
    valid: i64,
    interval_start: Option<i64>,
    statistic: Option<Statistic>,
    grid: u64,
}

/// A field whose framing was checked and whose values are still packed.
#[derive(Debug, Clone)]
pub(super) struct Packed<'a> {
    pub identity: Identity,
    pub quantity: Quantity,
    /// What the file's values are multiplied by.
    pub scale: f32,
    /// What the values are codes of, where they are types.
    pub codes: Codes,
    pub valid: i64,
    pub interval_start: Option<i64>,
    pub statistic: Option<Statistic>,
    pub raster: Raster,
    pub packing: Packing,
    /// How many values section 7 holds.
    pub encoded: usize,
    /// Section 5, whole.
    pub representation: &'a [u8],
    /// Section 6, whole, when some points have no value.
    pub bitmap: Option<&'a [u8]>,
    /// Section 7, whole.
    pub data: &'a [u8],
    /// The other wind component, when the two are turned from the axes of their grid.
    pub partner: Option<Box<Packed<'a>>>,
    /// Where the cells are, for a field on an unstructured grid.
    pub mesh: Option<Arc<Mesh>>,
}

/// The codes a type is given in.
#[derive(Debug, Clone, Copy)]
pub(super) enum Codes {
    /// Code table 4.201.
    Types,
    /// Significant weather, WMO code 4677.
    Weather,
}

impl Codes {
    /// The place of the type a code stands for in `engine_api::PrecipitationType::ALL`; not a
    /// number where the code names none.
    fn kind(self, code: f32) -> f32 {
        // Codes are small whole numbers; anything else is none of them.
        #[allow(clippy::cast_possible_truncation)]
        let code = code.round() as i32;
        let kind = match self {
            Self::Types => match code {
                0 => 0_u8,
                1 | 2 | 11 => 1,
                3 | 12 => 2,
                5 | 6 => 3,
                4 | 7 => 4,
                8..=10 => 5,
                _ => return f32::NAN,
            },
            Self::Weather => match code {
                0..=49 => 0,
                50..=55 | 58..=65 | 80..=82 | 95 => 1,
                56 | 57 | 66 | 67 => 2,
                70..=78 | 85 | 86 => 3,
                68 | 69 | 83 | 84 => 4,
                79 | 87..=90 | 96 | 99 => 5,
                _ => return f32::NAN,
            },
        };
        f32::from(kind)
    }
}

impl Packed<'_> {
    pub fn wind_key(&self) -> Option<WindKey> {
        let northward = match self.quantity {
            Quantity::WindEastward => false,
            Quantity::WindNorthward => true,
            _ => return None,
        };
        let grid = self.raster.grid;
        let mut hasher = DefaultHasher::new();
        for angle in [
            grid.south,
            grid.west,
            grid.latitude_step,
            grid.longitude_step,
        ] {
            angle.degrees().to_bits().hash(&mut hasher);
        }
        (grid.rows, grid.columns).hash(&mut hasher);
        if let Some(projected) = self.raster.projected {
            projected.hash_into(&mut hasher);
        }
        if let Some(cells) = self.raster.cells {
            (cells.count, cells.name).hash(&mut hasher);
        }
        Some(WindKey {
            northward,
            identity: self.identity,
            valid: self.valid,
            interval_start: self.interval_start,
            statistic: self.statistic,
            grid: hasher.finish(),
        })
    }

    pub fn decode(&self) -> Result<Field, Refusal> {
        let mut values = self.file_values()?;
        if let Some(mesh) = &self.mesh {
            values = if self.is_code() {
                mesh.nearest(&values)
            } else {
                self.resampled(&values, |values| mesh.resample(values))
            };
        }
        if let Some(projected) = self.raster.projected {
            let grid = self.raster.grid;
            values = match &self.partner {
                None if self.is_code() => projected.nearest(&values, grid),
                None => self.resampled(&values, |values| projected.resample(values, grid)),
                Some(partner) => {
                    let other = partner.file_values()?;
                    if self.quantity == Quantity::WindNorthward {
                        projected.turned(&other, &values, grid, true)
                    } else {
                        projected.turned(&values, &other, grid, false)
                    }
                }
            };
        }
        Ok(Field {
            identity: self.identity,
            quantity: self.quantity,
            valid: self.valid,
            interval_start: self.interval_start,
            statistic: self.statistic,
            grid: self.raster.grid,
            values,
        })
    }

    /// Whether the values are codes, of which there is no mean.
    fn is_code(&self) -> bool {
        matches!(
            self.quantity,
            Quantity::PrecipitationType
                | Quantity::RainFlag
                | Quantity::FreezingRainFlag
                | Quantity::IcePelletsFlag
                | Quantity::SnowFlag
        )
    }

    /// The values resampled; a direction through its sine and cosine, so that the mean of two
    /// directions either side of north is north.
    fn resampled(
        &self,
        values: &[Option<f32>],
        resample: impl Fn(&[Option<f32>]) -> Vec<Option<f32>>,
    ) -> Vec<Option<f32>> {
        if !matches!(
            self.quantity,
            Quantity::PrimaryWaveDirection | Quantity::MeanWaveDirection
        ) {
            return resample(values);
        }
        let part = |of: fn(f32) -> f32| {
            let part: Vec<_> = values.iter().map(|value| value.map(of)).collect();
            resample(&part)
        };
        part(f32::sin)
            .into_iter()
            .zip(part(f32::cos))
            .map(|(sine, cosine)| Some(sine?.atan2(cosine?).rem_euclid(TAU)))
            .collect()
    }

    /// The values at the points of the file's grid, rows from the south, west to east.
    pub fn file_values(&self) -> Result<Vec<Option<f32>>, Refusal> {
        if let Packing::Edition1(packing) = self.packing {
            return self.edition1(packing);
        }
        if let Some(value) = self.one_value()? {
            return Ok(self.filled(value));
        }
        self.check()?;
        // The sizes are checked above. Should the crate panic all the same, the file is refused.
        let unpacked = catch_unwind(AssertUnwindSafe(|| self.unpack()));
        unpacked.map_err(|_| Refusal::Malformed)?
    }

    /// The values of an edition 1 field: `data` is the whole binary data section, whose numbers
    /// start at its twelfth octet.
    fn edition1(&self, packing: Simple) -> Result<Vec<Option<f32>>, Refusal> {
        let data = self.data.get(11..).ok_or(Refusal::Malformed)?;
        if !simple_holds(packing.bits, data, self.encoded) {
            return Err(Refusal::Malformed);
        }
        let points = self.raster.points();
        let bits = self.bitmap.and_then(|bitmap| bitmap.get(6..));
        let width = usize::from(packing.bits);
        let (binary, decimal) = (
            f64::from(packing.binary).exp2(),
            10_f64.powi(-i32::from(packing.decimal)),
        );
        let mut values = vec![None; points];
        let mut at = 0;
        for index in 0..points {
            let present = bits.is_none_or(|bits| {
                bits.get(index / 8)
                    .is_some_and(|byte| byte & (0x80 >> (index % 8)) != 0)
            });
            if !present {
                continue;
            }
            let mut packed = 0_u64;
            for bit in at..at + width {
                let byte = data.get(bit / 8).ok_or(Refusal::Malformed)?;
                packed = packed << 1 | u64::from(byte >> (7 - bit % 8) & 1);
            }
            at += width;
            // At most 32 bits, so exact; the result is kept as precise as the store holds it.
            #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
            let value = ((packing.reference + packed as f64 * binary) * decimal) as f32;
            let value = self.in_unit(value);
            values[self.raster.place(index)] = value.is_finite().then_some(value);
        }
        Ok(values)
    }

    /// The value of every point that has one, where nothing is packed: a field with no point that
    /// has a value, or a complex packed field of no groups, which is how NCEP's library writes a
    /// constant. The crate reads neither.
    fn one_value(&self) -> Result<Option<f32>, Refusal> {
        if self.encoded == 0 {
            return Ok(Some(f32::NAN));
        }
        let five = self.representation;
        let complex = matches!(self.packing, Packing::Complex | Packing::Spatial);
        if !complex || five.get(31..35) != Some(&[0; 4]) || self.data.len() != 5 {
            return Ok(None);
        }
        // The reference value and the decimal scale factor.
        let reference = five.get(11..).and_then(|rest| rest.first_chunk::<4>());
        let decimal = five.get(17..).and_then(|rest| rest.first_chunk::<2>());
        let (Some(reference), Some(decimal)) = (reference, decimal) else {
            return Err(Refusal::Malformed);
        };
        let decimal = u16::from_be_bytes(*decimal);
        let sign = if decimal & 0x8000 == 0 { -1 } else { 1 };
        let power = i32::from(decimal & 0x7FFF) * sign;
        Ok(Some(f32::from_be_bytes(*reference) * 10_f32.powi(power)))
    }

    /// `value` at every point the bitmap does not leave out.
    fn filled(&self, value: f32) -> Vec<Option<f32>> {
        let points = self.raster.points();
        let value = self.in_unit(value);
        let value = value.is_finite().then_some(value);
        let bits = self.bitmap.and_then(|bitmap| bitmap.get(6..));
        let mut values = vec![None; points];
        for index in 0..points {
            let present = bits.is_none_or(|bits| {
                bits.get(index / 8)
                    .is_some_and(|byte| byte & (0x80 >> (index % 8)) != 0)
            });
            if present {
                values[self.raster.place(index)] = value;
            }
        }
        values
    }

    /// Directions are in degrees in the file, and most cloud cover in percent. Packing can put a
    /// part of the sky or an amount of rain just outside what it can be.
    fn in_unit(&self, value: f32) -> f32 {
        if !value.is_finite() {
            return value;
        }
        match self.quantity {
            Quantity::PrimaryWaveDirection | Quantity::MeanWaveDirection => value.to_radians(),
            Quantity::CloudCover
            | Quantity::LowCloud
            | Quantity::MiddleCloud
            | Quantity::HighCloud => (value * self.scale).clamp(0.0, 1.0),
            Quantity::PrecipitationRate | Quantity::Precipitation | Quantity::Visibility => {
                value.max(0.0)
            }
            Quantity::PrecipitationType => self.codes.kind(value),
            Quantity::RainFlag
            | Quantity::FreezingRainFlag
            | Quantity::IcePelletsFlag
            | Quantity::SnowFlag => {
                if value >= 0.5 {
                    1.0
                } else {
                    0.0
                }
            }
            _ => value,
        }
    }

    fn unpack(&self) -> Result<Vec<Option<f32>>, Refusal> {
        let points = self.raster.points();
        let no_bitmap = [0, 0, 0, 6, 6, 255];
        let decoder = Grib2SubmessageDecoder::new(
            points,
            self.representation.to_vec(),
            self.bitmap.unwrap_or(&no_bitmap).to_vec(),
            self.data.to_vec(),
        )
        .map_err(|_| Refusal::Malformed)?;
        let mut limits = DecodeLimits::default();
        limits.max_grid_points_decoded = u32::try_from(self.encoded).ok();
        limits.max_tiles_decoded = Some(1);
        let decoder = decoder.with_limits(limits);
        let decoded = decoder.dispatch().map_err(|_| Refusal::Malformed)?;
        let mut values = vec![None; points];
        let mut count = 0;
        for (index, value) in decoded.take(points).enumerate() {
            let value = self.in_unit(value);
            values[self.raster.place(index)] = value.is_finite().then_some(value);
            count += 1;
        }
        if count == points {
            Ok(values)
        } else {
            Err(Refusal::Malformed)
        }
    }

    /// What the unpacking would trust: numbers it allocates or loops by, and data that ends early.
    fn check(&self) -> Result<(), Refusal> {
        let five = self.representation;
        let data = self.data.get(5..).ok_or(Refusal::Malformed)?;
        let bits = *five.get(19).ok_or(Refusal::Malformed)?;
        let good = match self.packing {
            Packing::Simple => simple_holds(bits, data, self.encoded),
            Packing::Complex => groups_hold(five, self.encoded),
            Packing::Spatial => spatial_holds(five, data, self.encoded),
            Packing::Jpeg2000 => bits == 0 || jpeg2000_holds(data, self.encoded),
            Packing::Png => bits == 0 || png_holds(data, self.encoded, bits),
            Packing::Ccsds => ccsds_holds(five, data),
            // Not unpacked through here.
            Packing::Edition1(_) => false,
        };
        if good {
            Ok(())
        } else {
            Err(Refusal::Malformed)
        }
    }
}

/// Simple packing of a width the unpacking takes, with data for every value.
pub(super) fn simple_holds(bits: u8, data: &[u8], values: usize) -> bool {
    bits <= 32 && data.len() as u64 * 8 >= values as u64 * u64::from(bits)
}

/// Groups of complex packing: of a width the unpacking takes, and no more than there are values.
pub(super) fn groups_hold(five: &[u8], values: usize) -> bool {
    let width = five.get(19).is_some_and(|bits| *bits <= 31);
    let groups = five.get(31..).and_then(|rest| rest.first_chunk::<4>());
    width && groups.is_some_and(|groups| u32::from_be_bytes(*groups) as usize <= values)
}

/// Complex packing with spatial differencing: of the first or second order, with its first values
/// and its overall minimum at the start of the data.
pub(super) fn spatial_holds(five: &[u8], data: &[u8], values: usize) -> bool {
    // Octets 48 and 49: the order of differencing and the size of its first values.
    let Some(&[order @ (1 | 2), size]) = five.get(47..49).and_then(|at| at.first_chunk()) else {
        return false;
    };
    groups_hold(five, values)
        && size <= 4
        && data.len() >= (usize::from(order) + 1) * usize::from(size)
}

/// CCSDS parameters that the unpacking takes, with samples laid out as it reads them.
pub(super) fn ccsds_holds(five: &[u8], data: &[u8]) -> bool {
    let Some(&[bits, _, flags, block, high, low]) =
        five.get(19..25).and_then(|at| at.first_chunk())
    else {
        return false;
    };
    // Flags: 24 bit samples in three octets (2) and the high octet first (4). The crate takes the
    // unpacked samples to be so.
    (bits <= 8 || flags & 4 != 0)
        && (!(17..=24).contains(&bits) || flags & 2 != 0)
        && bits <= 32
        && matches!(block, 8 | 16 | 32 | 64)
        && (1..=4096).contains(&u16::from_be_bytes([high, low]))
        && (bits == 0 || !data.is_empty())
}

/// A JPEG 2000 code stream of the plain kind GRIB2 files hold: one tile of one tile part, one
/// component of as many samples as values, one layer and the default precincts. Nothing else the
/// format allows is needed.
pub(super) fn jpeg2000_holds(data: &[u8], values: usize) -> bool {
    jpeg2000_plain(data, values).is_some()
}

fn jpeg2000_plain(data: &[u8], values: usize) -> Option<()> {
    const SOC: u16 = 0xFF4F;
    const SIZ: u16 = 0xFF51;
    const COD: u16 = 0xFF52;
    const QCD: u16 = 0xFF5C;
    const QCC: u16 = 0xFF5D;
    const COM: u16 = 0xFF64;
    const SOT: u16 = 0xFF90;
    const SOD: u16 = 0xFF93;
    let two = |at: usize| {
        data.get(at..)
            .and_then(|rest| rest.first_chunk::<2>())
            .map(|bytes| u16::from_be_bytes(*bytes))
    };
    let four = |at: usize| {
        data.get(at..)
            .and_then(|rest| rest.first_chunk::<4>())
            .map(|bytes| u64::from(u32::from_be_bytes(*bytes)))
    };
    let octet = |at: usize| data.get(at).copied();
    // SIZ: the sizes and origins of the image and of its tiles, then the one component.
    (two(0)? == SOC && two(2)? == SIZ && two(4)? == 41 && two(40)? == 1).then_some(())?;
    let (right, bottom, left, top) = (four(8)?, four(12)?, four(16)?, four(20)?);
    let size = right
        .checked_sub(left)?
        .checked_mul(bottom.checked_sub(top)?)?;
    let one_tile =
        four(32)?.checked_add(four(24)?)? >= right && four(36)?.checked_add(four(28)?)? >= bottom;
    let sampled_fully = octet(43)? == 1 && octet(44)? == 1;
    (size == values as u64 && one_tile && sampled_fully).then_some(())?;
    // The rest of the main header, up to the tile part.
    let mut at = 45;
    let mut coded = false;
    while two(at)? != SOT {
        let marker = two(at)?;
        let length = usize::from(two(at + 2)?);
        (length >= 2).then_some(())?;
        match marker {
            COD => {
                // No precincts of its own, one layer, and code blocks of at least 32 by 32.
                let plain = octet(at + 4)? & 1 == 0
                    && two(at + 6)? == 1
                    && octet(at + 10)? >= 3
                    && octet(at + 11)? >= 3;
                (plain && !coded).then_some(())?;
                coded = true;
            }
            QCD | QCC | COM => {}
            _ => return None,
        }
        at = at.checked_add(2 + length)?;
    }
    // One tile part, which ends where the stream does.
    let part = usize::try_from(four(at + 6)?).ok()?;
    let ends = data.len().checked_sub(2)?;
    let only = two(at + 2)? == 10
        && two(at + 4)? == 0
        && (part == 0 || at.checked_add(part)? == ends)
        && octet(at + 10)? == 0
        && octet(at + 11)? <= 1
        && two(ends)? == 0xFFD9;
    (coded && only).then_some(())?;
    // Its header may say again how to quantize, as JasPer does, and nothing else.
    let mut at = at.checked_add(12)?;
    while two(at)? != SOD {
        let length = usize::from(two(at + 2)?);
        (matches!(two(at)?, QCD | QCC | COM) && length >= 2).then_some(())?;
        at = at.checked_add(2 + length)?;
    }
    Some(())
}

/// A PNG image of as many pixels as values, with samples of as many bits as section 5 says.
pub(super) fn png_holds(data: &[u8], values: usize, bits: u8) -> bool {
    let Some(header) = data.first_chunk::<26>() else {
        return false;
    };
    let width = u32::from_be_bytes([header[16], header[17], header[18], header[19]]);
    let height = u32::from_be_bytes([header[20], header[21], header[22], header[23]]);
    // Bit depth and colour type: grey, or for 24 and 32 bits colour with 8 bits a part.
    let samples = match (header[24], header[25]) {
        (8, 0) => 8,
        (16, 0) => 16,
        (8, 2) => 24,
        (8, 6) => 32,
        _ => return false,
    };
    header[..8] == *b"\x89PNG\r\n\x1a\n"
        && header[12..16] == *b"IHDR"
        && samples == bits
        && u64::from(width) * u64::from(height) == values as u64
}
