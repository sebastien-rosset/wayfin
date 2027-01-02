//! GeoTIFF maps (SPEC-0240, ADR-0050): the picture is decoded by the `tiff` crate and placed from
//! its tags, for a few coordinate systems.

#[cfg(test)]
mod tests;

use std::f64::consts::PI;
use std::io::Cursor;

use database::chart::Tiles;
use engine_api::RasterChart;
use tiff::ColorType;
use tiff::decoder::{Decoder, DecodingResult, Limits};
use tiff::tags::Tag;

use crate::kap::{MAX_PIXELS, MAX_SIDE};
use crate::raster::{Picture, Placement, RasterFailure, refused, tiled, world};
use crate::utm::Zone;

/// The radius of Web Mercator's sphere.
const RADIUS: f64 = 6_378_137.0;
/// The most characters of a number.
const MAX_NAME: usize = 200;

/// Whether the bytes begin as a TIFF or BigTIFF file does.
#[must_use]
pub fn is_tiff(bytes: &[u8]) -> bool {
    matches!(
        bytes.get(..4),
        Some(b"II*\0" | b"MM\0*" | b"II+\0" | b"MM\0+")
    )
}

/// What the model coordinates of the file are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum System {
    Geographic,
    WebMercator,
    Utm(Zone),
}

impl System {
    /// From the keys of the directory: (model type, geographic system, projected system).
    fn of(model: u16, geographic: u16, projected: u16) -> Option<Self> {
        let zone = |number: u16, south| {
            u8::try_from(number)
                .ok()
                .map(|number| Self::Utm(Zone { number, south }))
        };
        match (model, projected) {
            (2, _) if matches!(geographic, 4326 | 4269) => Some(Self::Geographic),
            (1, 3857) => Some(Self::WebMercator),
            (1, 32_601..=32_660) => zone(projected - 32_600, false),
            (1, 32_701..=32_760) => zone(projected - 32_700, true),
            (1, 26_901..=26_923) => zone(projected - 26_900, false),
            _ => None,
        }
    }

    /// Web Mercator of a model position.
    fn to_world(self, (x, y): (f64, f64)) -> (f64, f64) {
        match self {
            Self::Geographic => world(y, x),
            Self::WebMercator => {
                let across = 2.0 * PI * RADIUS;
                (x / across + 0.5, 0.5 - y / across)
            }
            Self::Utm(zone) => {
                let (latitude, longitude) = zone.inverse(x, y);
                world(latitude, longitude)
            }
        }
    }

    /// The model position of a place in Web Mercator.
    fn of_world(self, (u, v): (f64, f64)) -> (f64, f64) {
        let longitude = u * 360.0 - 180.0;
        let latitude = (PI * (1.0 - 2.0 * v)).sinh().atan().to_degrees();
        match self {
            Self::Geographic => (longitude, latitude),
            Self::WebMercator => {
                let across = 2.0 * PI * RADIUS;
                ((u - 0.5) * across, (0.5 - v) * across)
            }
            Self::Utm(zone) => zone.forward(latitude, longitude),
        }
    }
}

/// From pixels to model coordinates: `x = a column + b row + c`, `y = d column + e row + f`, the
/// column and row counted from the picture's north-west corner.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Affine([f64; 6]);

impl Affine {
    fn at(&self, (column, row): (f64, f64)) -> (f64, f64) {
        let [a, b, c, d, e, f] = self.0;
        (a * column + b * row + c, d * column + e * row + f)
    }

    fn inverse(&self) -> Option<Self> {
        let [a, b, c, d, e, f] = self.0;
        let determinant = a * e - b * d;
        let inverse = Self([
            e / determinant,
            -b / determinant,
            (b * f - c * e) / determinant,
            -d / determinant,
            a / determinant,
            (c * d - a * f) / determinant,
        ]);
        inverse.0.iter().all(|x| x.is_finite()).then_some(inverse)
    }

    /// From `ModelTransformation`, else from the first tie point and the pixel's scale.
    fn of(matrix: Option<&[f64]>, tie: Option<&[f64]>, scale: Option<&[f64]>) -> Option<Self> {
        if let Some(&[a, b, _, c, d, e, _, f, ..]) = matrix {
            return Some(Self([a, b, c, d, e, f]));
        }
        let (&[i, j, _, x, y, ..], &[sx, sy, ..]) = (tie?, scale?) else {
            return None;
        };
        Some(Self([sx, 0.0, x - i * sx, 0.0, -sy, y + j * sy]))
    }

    /// Of a file whose positions are of the middles of its pixels, not their corners.
    fn of_points(self) -> Self {
        let [a, b, c, d, e, f] = self.0;
        Self([a, b, c - (a + b) / 2.0, d, e, f - (d + e) / 2.0])
    }
}

struct Placed {
    system: System,
    to_model: Affine,
    to_pixel: Affine,
}

impl Placement for Placed {
    fn pixel(&self, at: (f64, f64)) -> (f64, f64) {
        self.to_pixel.at(self.system.of_world(at))
    }

    fn world(&self, pixel: (f64, f64)) -> (f64, f64) {
        self.system.to_world(self.to_model.at(pixel))
    }
}

/// The value of the key in a directory of `GeoKey`s, or 0.
fn key(directory: &[u16], wanted: u16) -> u16 {
    let (entries, _) = directory.as_chunks::<4>();
    entries
        .iter()
        .skip(1)
        .find(|entry| entry[0] == wanted && entry[1] == 0)
        .map_or(0, |entry| entry[3])
}

/// The decoder knows no palette pictures: in a TIFF whose first picture has a palette, says that
/// it is grey, so that its pixels are read as the numbers they are. Whether it did.
fn as_numbers(bytes: &mut [u8]) -> bool {
    let little = bytes.starts_with(b"II");
    // An unsigned number of `size` bytes.
    let number = |bytes: &[u8], at: usize, size: usize| {
        let part = bytes.get(at..at.checked_add(size)?)?;
        let add = |sum: u64, &byte: &u8| (sum << 8) | u64::from(byte);
        Some(if little {
            part.iter().rev().fold(0, add)
        } else {
            part.iter().fold(0, add)
        })
    };
    // In BigTIFF offsets are of 8 bytes, and an entry of 20 with its value at 12.
    let (start, count, entry, value) = match number(bytes, 2, 2) {
        Some(42) if is_tiff(bytes) => (number(bytes, 4, 4), 2, 12, 8),
        Some(43) if is_tiff(bytes) => (number(bytes, 8, 8), 8, 20, 12),
        _ => return false,
    };
    let Some(start) = start.and_then(|start| usize::try_from(start).ok()) else {
        return false;
    };
    let entries = number(bytes, start, count)
        .unwrap_or(0)
        .min(u64::from(u16::MAX));
    for n in 0..entries as usize {
        let at = start.saturating_add(count + entry * n);
        // PhotometricInterpretation, of one short: 3 is a palette, 1 is grey with black at 0.
        if number(bytes, at, 2) == Some(262)
            && number(bytes, at.saturating_add(value), 2) == Some(3)
        {
            let grey = if little { [1, 0] } else { [0, 1] };
            let at = at.saturating_add(value);
            if let Some(value) = bytes.get_mut(at..at.saturating_add(2)) {
                value.copy_from_slice(&grey);
                return true;
            }
        }
    }
    false
}

/// Whether the sizes that the first directory states are ones the decoder can be given. It
/// multiplies and allocates from some of them outside its own limits.
fn sizes_within(bytes: &[u8]) -> bool {
    let little = bytes.starts_with(b"II");
    // An unsigned number of `size` bytes.
    let number = |at: usize, size: usize| {
        let part = bytes.get(at..at.checked_add(size)?)?;
        let add = |sum: u64, &byte: &u8| (sum << 8) | u64::from(byte);
        Some(if little {
            part.iter().rev().fold(0, add)
        } else {
            part.iter().fold(0, add)
        })
    };
    // In BigTIFF offsets and counts are of 8 bytes and an entry of 20.
    let (start, count, entry, wide) = match number(2, 2) {
        Some(43) => (number(8, 8), 8, 20, 8),
        _ => (number(4, 4), 2, 12, 4),
    };
    let Some(start) = start.and_then(|start| usize::try_from(start).ok()) else {
        return false;
    };
    let entries = number(start, count).unwrap_or(0).min(u64::from(u16::MAX));
    let mut tile = 1;
    for n in 0..entries as usize {
        let at = start.saturating_add(count + entry * n);
        let tag = number(at, 2);
        let most = match tag {
            // ImageWidth, ImageLength, TileWidth and TileLength.
            Some(256 | 257 | 322 | 323) => u64::from(MAX_SIDE),
            // SamplesPerPixel.
            Some(277) => 4,
            _ => continue,
        };
        let size = match number(at + 2, 2) {
            Some(3) => 2,
            Some(4) => 4,
            Some(16) => 8,
            _ => return false,
        };
        let value = match number(at + 4, wide) {
            Some(1) if size <= wide => number(at + 4 + wide, size),
            _ => None,
        };
        let Some(value) = value.filter(|&value| value <= most) else {
            return false;
        };
        if matches!(tag, Some(322 | 323)) {
            tile *= value.max(1);
        }
    }
    tile <= MAX_PIXELS
}

/// The pixels of a picture.
struct Pixels {
    samples: Vec<u8>,
    channels: usize,
    /// Of a palette picture: the colour of each number.
    palette: Option<Vec<[u8; 3]>>,
    no_data: Option<u8>,
    /// Whether the three samples are `YCbCr`, as JPEG holds colour; the decoder leaves them so.
    ycbcr: bool,
}

impl Pixels {
    fn colour(&self, place: usize) -> Option<[u8; 3]> {
        let pixel = self
            .samples
            .get(place * self.channels..)?
            .get(..self.channels)?;
        let mut colours = pixel.get(..3).unwrap_or(pixel);
        let converted;
        if let (true, &[y, cb, cr]) = (self.ycbcr, colours) {
            converted = rgb(y, cb, cr);
            colours = &converted;
        }
        if self
            .no_data
            .is_some_and(|none| colours.iter().all(|&sample| sample == none))
            || (self.channels == 4 && pixel.get(3) == Some(&0))
        {
            return None;
        }
        match (&self.palette, colours) {
            (Some(palette), &[number]) => palette.get(usize::from(number)).copied(),
            (None, &[grey]) => Some([grey; 3]),
            (None, &[r, g, b]) => Some([r, g, b]),
            _ => None,
        }
    }
}

/// The colour of a `YCbCr` sample of the full range, as JFIF has it.
fn rgb(y: u8, cb: u8, cr: u8) -> [u8; 3] {
    let (y, cb, cr) = (f64::from(y), f64::from(cb) - 128.0, f64::from(cr) - 128.0);
    [
        y + 1.402 * cr,
        y - 0.344_136 * cb - 0.714_136 * cr,
        y + 1.772 * cb,
    ]
    .map(|sample| sample.round().clamp(0.0, 255.0) as u8)
}

/// The tiles of the GeoTIFF of the bytes, known by `number`.
///
/// # Errors
///
/// The file is damaged, over a limit, of a kind that is not read or in another system.
pub fn pyramid(mut bytes: Vec<u8>, number: &str) -> Result<(RasterChart, Tiles), RasterFailure> {
    if !sizes_within(&bytes) {
        return Err(refused("its sizes are over the limit, or cannot be read"));
    }
    let palette = as_numbers(&mut bytes);
    let mut limits = Limits::default();
    limits.decoding_buffer_size = MAX_PIXELS as usize * 4;
    limits.intermediate_buffer_size = MAX_PIXELS as usize * 4;
    let mut decoder = Decoder::new(Cursor::new(bytes))
        .map_err(refused)?
        .with_limits(limits);
    let (width, height) = decoder.dimensions().map_err(refused)?;
    if width == 0
        || height == 0
        || width > MAX_SIDE
        || height > MAX_SIDE
        || u64::from(width) * u64::from(height) > MAX_PIXELS
    {
        return Err(refused("it is larger than the limit"));
    }

    let directory = decoder
        .get_tag_u16_vec(Tag::GeoKeyDirectoryTag)
        .map_err(|_| refused("it does not say what its coordinates are"))?;
    let (model, geographic, projected) = (
        key(&directory, 1024),
        key(&directory, 2048),
        key(&directory, 3072),
    );
    let system = System::of(model, geographic, projected).ok_or_else(|| {
        let code = if model == 2 { geographic } else { projected };
        refused(format!("its coordinate system, EPSG:{code}, is not read"))
    })?;
    let matrix = decoder.get_tag_f64_vec(Tag::ModelTransformationTag).ok();
    let tie = decoder.get_tag_f64_vec(Tag::ModelTiepointTag).ok();
    let scale = decoder.get_tag_f64_vec(Tag::ModelPixelScaleTag).ok();
    let mut to_model = Affine::of(matrix.as_deref(), tie.as_deref(), scale.as_deref())
        .ok_or_else(|| refused("it does not say where it is"))?;
    if key(&directory, 1025) == 2 {
        to_model = to_model.of_points();
    }
    let to_pixel = to_model
        .inverse()
        .ok_or_else(|| refused("its position does not place it"))?;
    let no_data = decoder
        .get_tag_ascii_string(Tag::GdalNodata)
        .ok()
        .and_then(|text| text.trim_matches(['\0', ' ']).parse().ok());

    let palette = if palette {
        // All the reds, then all the greens, then all the blues, each of 16 bits.
        let map = decoder.get_tag_u16_vec(Tag::ColorMap).map_err(refused)?;
        let third = map.len() / 3;
        // Some old writers give values of 8 bits.
        let shift = if map.iter().any(|&value| value > 255) {
            8
        } else {
            0
        };
        let colour = |n: usize| {
            let part = |at: usize| map.get(at).map_or(0, |&value| (value >> shift) as u8);
            [part(n), part(n + third), part(n + 2 * third)]
        };
        Some((0..third.min(256)).map(colour).collect())
    } else {
        None
    };
    let kind = decoder.colortype().map_err(refused)?;
    let channels = match kind {
        ColorType::Gray(8) => 1,
        ColorType::RGB(8) | ColorType::YCbCr(8) => 3,
        ColorType::RGBA(8) => 4,
        other => return Err(refused(format!("its pixels, {other:?}, are not read"))),
    };
    // The decoder does not lay out samples beside those of the colour, and converts `YCbCr` only
    // as JPEG holds it.
    let samples_each = decoder.get_tag_u32(Tag::SamplesPerPixel).unwrap_or(1);
    let compression = decoder.get_tag_u32(Tag::Compression).unwrap_or(1);
    if samples_each as usize != channels || (kind == ColorType::YCbCr(8) && compression != 7) {
        return Err(refused("samples of its kind are not read"));
    }
    // 2 is a plane for each sample, one after the other.
    let planar = decoder.get_tag_u32(Tag::PlanarConfiguration).unwrap_or(1) == 2;
    if planar && kind == ColorType::YCbCr(8) {
        return Err(refused("samples of its kind are not read"));
    }
    let mut result = DecodingResult::U8(Vec::new());
    decoder.read_image_to_buffer(&mut result).map_err(refused)?;
    let DecodingResult::U8(mut samples) = result else {
        return Err(refused("its samples are not bytes"));
    };
    let across = width as usize;
    if samples.len() != across * height as usize * channels {
        return Err(refused("its picture is not whole"));
    }
    if planar && channels > 1 {
        let each = samples.len() / channels;
        samples = (0..samples.len())
            .map(|at| samples.get(at % channels * each + at / channels).copied())
            .collect::<Option<Vec<u8>>>()
            .ok_or_else(|| refused("its picture is not whole"))?;
    }
    let pixels = Pixels {
        samples,
        channels,
        palette,
        no_data,
        ycbcr: kind == ColorType::YCbCr(8),
    };

    let number: String = number.chars().take(MAX_NAME).collect();
    let colour = |x: usize, y: usize| pixels.colour(y * across + x);
    let picture = Picture {
        name: number.clone(),
        number,
        scale: None,
        width,
        height,
        colour: &colour,
    };
    let placed = Placed {
        system,
        to_model,
        to_pixel,
    };
    tiled(&picture, &placed)
}
