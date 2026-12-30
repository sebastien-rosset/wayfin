//! The values of one field. The `grib` crate unpacks them (ADR-0046), after the sizes it would
//! allocate from are checked.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::panic::{AssertUnwindSafe, catch_unwind};

use grib::{DecodeLimits, Grib2SubmessageDecoder};

use super::{Field, Grid, Identity, Quantity, Refusal};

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
    pub grid: Grid,
    pub scan: Scan,
}

impl Raster {
    /// Where the point the file gives at `index` is kept: rows from the south, west to east.
    fn place(self, index: usize) -> usize {
        let Grid { rows, columns, .. } = self.grid;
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

/// What makes a wind component the partner of another.
#[derive(Debug, PartialEq, Eq, Hash)]
pub(super) struct WindKey {
    pub northward: bool,
    identity: Identity,
    valid: i64,
    interval_start: Option<i64>,
    grid: u64,
}

/// A field whose framing was checked and whose values are still packed.
#[derive(Debug)]
pub(super) struct Packed<'a> {
    pub identity: Identity,
    pub quantity: Quantity,
    pub valid: i64,
    pub interval_start: Option<i64>,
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
        Some(WindKey {
            northward,
            identity: self.identity,
            valid: self.valid,
            interval_start: self.interval_start,
            grid: hasher.finish(),
        })
    }

    pub fn decode(&self) -> Result<Field, Refusal> {
        self.check()?;
        // The sizes are checked above. Should the crate panic all the same, the file is refused.
        let unpacked = catch_unwind(AssertUnwindSafe(|| self.unpack()));
        let values = unpacked.map_err(|_| Refusal::Malformed)??;
        Ok(Field {
            identity: self.identity,
            quantity: self.quantity,
            valid: self.valid,
            interval_start: self.interval_start,
            grid: self.raster.grid,
            values,
        })
    }

    fn unpack(&self) -> Result<Vec<Option<f32>>, Refusal> {
        let points = self.raster.grid.rows * self.raster.grid.columns;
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
        let radians = matches!(
            self.quantity,
            Quantity::PrimaryWaveDirection | Quantity::MeanWaveDirection
        );
        let mut values = vec![None; points];
        let mut count = 0;
        for (index, value) in decoded.take(points).enumerate() {
            let value = if radians { value.to_radians() } else { value };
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
        let number = |at: usize| -> Result<u32, Refusal> {
            five.get(at..)
                .and_then(|rest| rest.first_chunk::<4>())
                .map(|bytes| u32::from_be_bytes(*bytes))
                .ok_or(Refusal::Malformed)
        };
        let good = match self.packing {
            Packing::Simple => {
                bits <= 32 && data.len() as u64 * 8 >= self.encoded as u64 * u64::from(bits)
            }
            // The number of groups.
            Packing::Complex => bits <= 31 && number(31)? as usize <= self.encoded,
            Packing::Spatial => {
                // Octets 48 and 49: the order of differencing and the size of its first values.
                let extra = five.get(47..49).ok_or(Refusal::Malformed)?;
                bits <= 31
                    && number(31)? as usize <= self.encoded
                    && matches!(extra[0], 1 | 2)
                    && extra[1] <= 4
                    && data.len() >= (usize::from(extra[0]) + 1) * usize::from(extra[1])
            }
            Packing::Jpeg2000 => bits == 0 || jpeg2000_holds(data, self.encoded),
            Packing::Png => bits == 0 || (bits <= 32 && png_holds(data, self.encoded)),
            Packing::Ccsds => {
                let block = *five.get(22).ok_or(Refusal::Malformed)?;
                let interval = five.get(23..25).ok_or(Refusal::Malformed)?;
                let interval = u16::from_be_bytes([interval[0], interval[1]]);
                bits <= 32
                    && matches!(block, 8 | 16 | 32 | 64)
                    && (1..=4096).contains(&interval)
                    && (bits == 0 || !data.is_empty())
            }
        };
        if good {
            Ok(())
        } else {
            Err(Refusal::Malformed)
        }
    }
}

/// A JPEG 2000 code stream that is whole, with one component of as many samples as values.
fn jpeg2000_holds(data: &[u8], values: usize) -> bool {
    // Start of code stream, then the SIZ marker: sizes of the image and of its origin.
    let Some(header) = data.first_chunk::<42>() else {
        return false;
    };
    let number = |at: usize| {
        u64::from(u32::from_be_bytes([
            header[at],
            header[at + 1],
            header[at + 2],
            header[at + 3],
        ]))
    };
    let width = number(8).checked_sub(number(16));
    let height = number(12).checked_sub(number(20));
    let size = width.zip(height).and_then(|(w, h)| w.checked_mul(h));
    header[..4] == [0xFF, 0x4F, 0xFF, 0x51]
        && header[40..42] == [0, 1]
        && size == Some(values as u64)
        && data.ends_with(&[0xFF, 0xD9])
}

/// A PNG image of as many pixels as values.
fn png_holds(data: &[u8], values: usize) -> bool {
    let Some(header) = data.first_chunk::<24>() else {
        return false;
    };
    let width = u32::from_be_bytes([header[16], header[17], header[18], header[19]]);
    let height = u32::from_be_bytes([header[20], header[21], header[22], header[23]]);
    header[..8] == *b"\x89PNG\r\n\x1a\n"
        && header[12..16] == *b"IHDR"
        && u64::from(width) * u64::from(height) == values as u64
}
