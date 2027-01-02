//! Raster charts (SPEC-0237, ADR-0049): a chart is placed by its reference points and written as a
//! pyramid of Web Mercator tiles in lossless WebP.

#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::PI;
use std::io::{Cursor, Read as _};
use std::path::Path;

use database::chart::mbtiles::MbtilesError;
use database::chart::{Charts, Tiles};
use engine_api::{Area, RasterChart};
use image_webp::{ColorType, WebPDecoder, WebPEncoder};

use crate::geotiff;
use crate::kap::{self, Kap};

/// The first bytes of an SQLite database.
const SQLITE: &[u8] = b"SQLite format 3\0";
/// The pixels of a tile's side.
const SIDE: usize = 256;
/// The pixels on a side of a block whose positions are interpolated.
const BLOCK: usize = 16;
/// How near, in pixels of the picture, interpolating must be.
const CLOSE: f64 = 0.1;
/// The bytes of a tile's pixels.
const BYTES: usize = SIDE * SIDE * 4;
/// The finest zoom there is a tile of.
const MAX_ZOOM: u8 = 22;
/// The most tiles of the finest level.
const MAX_TILES: u64 = 100_000;
/// The points along each side of the picture from which its bounds are taken.
const ALONG: u32 = 32;

/// Why a raster chart is not added.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RasterFailure {
    /// The file is not a chart that can be read and placed.
    Refused(String),
    /// The store cannot be used.
    Store(String),
}

pub(crate) fn refused(why: impl ToString) -> RasterFailure {
    RasterFailure::Refused(why.to_string())
}

/// Web Mercator, from 0 at the west and the north to 1.
pub(crate) fn world(latitude: f64, longitude: f64) -> (f64, f64) {
    let y = latitude.to_radians().tan().asinh();
    ((longitude + 180.0) / 360.0, (1.0 - y / PI) / 2.0)
}

/// The latitude and longitude of a place in Web Mercator.
fn position((u, v): (f64, f64)) -> (f64, f64) {
    let latitude = (PI * (1.0 - 2.0 * v)).sinh().atan().to_degrees();
    (latitude, u * 360.0 - 180.0)
}

/// A point and what it maps to.
pub(crate) type Pair = ((f64, f64), (f64, f64));

/// A polynomial of the first or second order in two numbers, for two results.
#[derive(Debug, Clone)]
pub(crate) struct Fit {
    centre: (f64, f64),
    scale: f64,
    first: [f64; 6],
    second: [f64; 6],
    terms: usize,
}

impl Fit {
    fn terms_of(&self, (a, b): (f64, f64)) -> [f64; 6] {
        let (a, b) = (
            (a - self.centre.0) / self.scale,
            (b - self.centre.1) / self.scale,
        );
        [1.0, a, b, a * a, a * b, b * b]
    }

    pub(crate) fn at(&self, from: (f64, f64)) -> (f64, f64) {
        let terms = self.terms_of(from);
        let sum = |of: &[f64; 6]| {
            of.iter()
                .zip(terms)
                .take(self.terms)
                .map(|(factor, term)| factor * term)
                .sum()
        };
        (sum(&self.first), sum(&self.second))
    }

    /// The least squares fit of the pairs; none when they do not fix it.
    pub(crate) fn of(pairs: &[Pair], terms: usize) -> Option<Self> {
        let count = pairs.len() as f64;
        let centre = pairs.iter().fold((0.0, 0.0), |sum, (from, _)| {
            (sum.0 + from.0 / count, sum.1 + from.1 / count)
        });
        let scale = pairs
            .iter()
            .map(|(from, _)| (from.0 - centre.0).abs().max((from.1 - centre.1).abs()))
            .fold(0.0, f64::max);
        if pairs.len() < terms || scale.is_nan() || scale <= 0.0 {
            return None;
        }
        let mut fit = Self {
            centre,
            scale,
            first: [0.0; 6],
            second: [0.0; 6],
            terms,
        };
        // The normal equations, with both results as further columns.
        let mut rows = [[0.0_f64; 8]; 6];
        for &(from, to) in pairs {
            let term = fit.terms_of(from);
            for (row, a) in rows.iter_mut().zip(term).take(terms) {
                for (place, b) in row.iter_mut().zip(term).take(terms) {
                    *place += a * b;
                }
                row[6] += a * to.0;
                row[7] += a * to.1;
            }
        }
        let largest = rows
            .iter()
            .flat_map(|row| &row[..6])
            .fold(0.0_f64, |most, value| most.max(value.abs()));
        for column in 0..terms {
            let pivot = (column..terms)
                .max_by(|&a, &b| rows[a][column].abs().total_cmp(&rows[b][column].abs()))?;
            rows.swap(column, pivot);
            let lead = rows[column];
            if lead[column].abs() <= largest * 1e-9 {
                return None;
            }
            for (at, row) in rows.iter_mut().enumerate().take(terms) {
                if at != column {
                    let factor = row[column] / lead[column];
                    for (place, value) in row.iter_mut().zip(lead) {
                        *place -= factor * value;
                    }
                }
            }
        }
        for (at, row) in rows.iter().enumerate().take(terms) {
            fit.first[at] = row[6] / row[at];
            fit.second[at] = row[7] / row[at];
        }
        Some(fit)
    }
}

/// Where a picture is.
pub(crate) trait Placement {
    /// The pixel of a place in Web Mercator.
    fn pixel(&self, world: (f64, f64)) -> (f64, f64);
    /// The place in Web Mercator of a pixel.
    fn world(&self, pixel: (f64, f64)) -> (f64, f64);
}

impl Placement for Placed {
    fn pixel(&self, world: (f64, f64)) -> (f64, f64) {
        self.to_pixel.at(world)
    }

    fn world(&self, pixel: (f64, f64)) -> (f64, f64) {
        self.to_world.at(pixel)
    }
}

/// What a picture is, apart from where.
pub(crate) struct Picture<'a> {
    pub(crate) number: String,
    pub(crate) name: String,
    pub(crate) scale: Option<u32>,
    pub(crate) width: u32,
    pub(crate) height: u32,
    /// The colour of the pixel in the column and row, none where it covers nothing.
    pub(crate) colour: &'a dyn Fn(usize, usize) -> Option<[u8; 3]>,
}

/// Where a chart is: from Web Mercator to its pixels and back.
pub(crate) struct Placed {
    /// Whether the chart is across the 180° meridian.
    crosses: bool,
    pub(crate) to_pixel: Fit,
    pub(crate) to_world: Fit,
}

/// A place of a chart across the 180° meridian, counted so that it runs on past 1 and does not
/// start again at 0.
fn unwrapped((u, v): (f64, f64), crosses: bool) -> (f64, f64) {
    if crosses && u < 0.5 {
        (u + 1.0, v)
    } else {
        (u, v)
    }
}

/// Fits the chart's reference points.
pub(crate) fn place(kap: &Kap) -> Result<Placed, RasterFailure> {
    let bad = || refused("its reference points do not place it");
    let mut pairs: Vec<Pair> = kap
        .references
        .iter()
        .map(|one| {
            let at = world(one.latitude + kap.shift.0, one.longitude + kap.shift.1);
            (at, (one.x, one.y))
        })
        .collect();
    let width = |pairs: &[Pair]| {
        let east = pairs.iter().map(|p| p.0.0).fold(f64::MIN, f64::max);
        east - pairs.iter().map(|p| p.0.0).fold(f64::MAX, f64::min)
    };
    // Points on both sides of the 180° meridian: the western ones are counted past the east edge.
    let crosses = width(&pairs) > 0.5;
    if crosses {
        for pair in &mut pairs {
            pair.0 = unwrapped(pair.0, true);
        }
        if width(&pairs) > 0.5 {
            return Err(refused("it is more than half the way round the world"));
        }
    }
    let back: Vec<_> = pairs.iter().map(|&(from, to)| (to, from)).collect();
    let terms = if kap.mercator { 3 } else { 6 };
    Ok(Placed {
        crosses,
        to_pixel: Fit::of(&pairs, terms).ok_or_else(bad)?,
        to_world: Fit::of(&back, terms).ok_or_else(bad)?,
    })
}

/// Makes every pixel outside the outline transparent: even and odd at the middle of each pixel.
fn cut(pixels: &mut [u8], width: usize, outline: &[(f64, f64)]) {
    if outline.len() < 3 {
        return;
    }
    let mut crossings = Vec::new();
    for (row, line) in pixels.chunks_mut(width).enumerate() {
        let y = row as f64 + 0.5;
        crossings.clear();
        let from = outline.iter().cycle().skip(outline.len() - 1);
        for (&(ax, ay), &(bx, by)) in from.zip(outline) {
            if (ay <= y) != (by <= y) {
                crossings.push(ax + (y - ay) / (by - ay) * (bx - ax));
            }
        }
        crossings.sort_by(f64::total_cmp);
        let column = |x: f64| ((x - 0.5).ceil().max(0.0) as usize).min(width);
        let mut kept = 0;
        for pair in crossings.chunks(2) {
            let (start, end) = (column(pair[0]), pair.get(1).map_or(width, |&x| column(x)));
            line[kept..start.max(kept)].fill(0);
            kept = end.max(kept);
        }
        line[kept..].fill(0);
    }
}

fn encoded(rgba: &[u8]) -> Result<Vec<u8>, RasterFailure> {
    let mut bytes = Vec::new();
    WebPEncoder::new(&mut bytes)
        .encode(rgba, SIDE as u32, SIDE as u32, ColorType::Rgba8)
        .map_err(refused)?;
    Ok(bytes)
}

/// The pixels of a tile this module wrote, as RGBA.
pub(crate) fn decoded(bytes: &[u8]) -> Result<Vec<u8>, RasterFailure> {
    let mut decoder = WebPDecoder::new(Cursor::new(bytes)).map_err(refused)?;
    if decoder.dimensions() != (SIDE as u32, SIDE as u32) {
        return Err(refused("a tile of another size"));
    }
    let size = decoder.output_buffer_size();
    let mut pixels = vec![0; size.ok_or_else(|| refused("a tile too large"))?];
    decoder.read_image(&mut pixels).map_err(refused)?;
    if decoder.has_alpha() {
        return Ok(pixels);
    }
    let (threes, _) = pixels.as_chunks::<3>();
    Ok(threes
        .iter()
        .flat_map(|&[r, g, b]| [r, g, b, 255])
        .collect())
}

/// The first and last tile of the range along one axis.
fn range(from: f64, to: f64, zoom: u8) -> (u32, u32) {
    let across = f64::from(1_u32 << zoom);
    let tile = |at: f64| (at * across).floor().clamp(0.0, across - 1.0) as u32;
    // Less than a hair across is in one tile.
    (tile(from), tile(to - 1e-12).max(tile(from)))
}

/// The tiles of the chart, and what it is.
pub(crate) fn pyramid(mut kap: Kap) -> Result<(RasterChart, Tiles), RasterFailure> {
    let placed = place(&kap)?;
    let outline: Vec<(f64, f64)> = kap
        .outline
        .iter()
        .map(|&(latitude, longitude)| {
            let at = world(latitude + kap.shift.0, longitude + kap.shift.1);
            placed.to_pixel.at(unwrapped(at, placed.crosses))
        })
        .collect();
    cut(&mut kap.pixels, kap.width as usize, &outline);

    let across = kap.width as usize;
    let colour = |x: usize, y: usize| {
        let &n = kap.pixels.get(y * across + x)?;
        kap.palette.get(usize::from(n)).copied().flatten()
    };
    let picture = Picture {
        number: kap.number.clone(),
        name: kap.name.clone(),
        scale: kap.scale,
        width: kap.width,
        height: kap.height,
        colour: &colour,
    };
    tiled(&picture, &placed)
}

/// The tiles of a picture that is placed.
pub(crate) fn tiled(
    picture: &Picture<'_>,
    placed: &dyn Placement,
) -> Result<(RasterChart, Tiles), RasterFailure> {
    let (width, height) = (f64::from(picture.width), f64::from(picture.height));
    let border: Vec<(f64, f64)> = (0..=ALONG)
        .flat_map(|step| {
            let part = f64::from(step) / f64::from(ALONG);
            [
                (part * width, 0.0),
                (part * width, height),
                (0.0, part * height),
                (width, part * height),
            ]
        })
        .map(|pixel| placed.world(pixel))
        .collect();
    let (mut west, mut north, mut east, mut south) = (1.0_f64, 1.0_f64, 0.0_f64, 0.0_f64);
    for (u, v) in border {
        (west, east) = (west.min(u), east.max(u));
        (north, south) = (north.min(v), south.max(v));
    }
    // A chart across the 180° meridian goes past 1 in the east, by less than half the world.
    if !((0.0..1.0).contains(&west)
        && west < east
        && east - west <= 1.0
        && east <= 1.5
        && 0.0 <= north
        && north < south
        && south <= 1.0)
    {
        return Err(refused("its position is off the world"));
    }

    // The finest level is the first whose pixels are no larger than the chart's.
    let middle = placed.world((width / 2.0, height / 2.0));
    let beside = placed.world((width / 2.0 + 1.0, height / 2.0));
    let pixel = (beside.0 - middle.0).hypot(beside.1 - middle.1);
    if pixel.is_nan() || pixel <= 0.0 {
        return Err(refused("its position does not place it"));
    }
    let max_zoom = ((1.0 / (SIDE as f64 * pixel)).log2() - 1e-6)
        .ceil()
        .clamp(0.0, f64::from(MAX_ZOOM)) as u8;
    let around = 1_u32 << max_zoom;
    let column = |at: f64| (at * f64::from(around)).floor() as u32;
    let first_x = column(west);
    let last_x = column(east - 1e-12).max(first_x).min(first_x + around - 1);
    let (first_y, last_y) = range(north, south, max_zoom);
    if u64::from(last_x - first_x + 1) * u64::from(last_y - first_y + 1) > MAX_TILES {
        return Err(RasterFailure::Refused(
            "it would need too many tiles".into(),
        ));
    }

    let mut tiles = Tiles::new();
    let mut rgba = vec![0_u8; BYTES];
    let across = SIDE as f64 * f64::from(1_u32 << max_zoom);
    for x in first_x..=last_x {
        for y in first_y..=last_y {
            let mut covered = false;
            let at = |column: usize, row: usize| {
                let u = (f64::from(x) * SIDE as f64 + column as f64 + 0.5) / across;
                let v = (f64::from(y) * SIDE as f64 + row as f64 + 0.5) / across;
                placed.pixel((u, v))
            };
            for block in 0..(SIDE / BLOCK) * (SIDE / BLOCK) {
                let left = block % (SIDE / BLOCK) * BLOCK;
                let top = block / (SIDE / BLOCK) * BLOCK;
                let positions = positions(|column, row| at(left + column, top + row));
                for (n, (px, py)) in positions.into_iter().enumerate() {
                    let colour = (px >= 0.0 && py >= 0.0 && px < width && py < height)
                        .then(|| (picture.colour)(px as usize, py as usize))
                        .flatten();
                    let out = ((top + n / BLOCK) * SIDE + left + n % BLOCK) * 4;
                    let value = colour.map_or([0; 4], |[r, g, b]| [r, g, b, 255]);
                    rgba[out..out + 4].copy_from_slice(&value);
                    covered |= colour.is_some();
                }
            }
            if covered {
                tiles.insert((max_zoom, x % around, y), encoded(&rgba)?);
            }
        }
    }
    if tiles.is_empty() {
        return Err(refused("nothing of it is covered"));
    }

    // Coarser levels, until the chart is within one tile across.
    let extent = (east - west).max(south - north);
    let mut min_zoom = max_zoom;
    while min_zoom > 0 && extent * f64::from(1_u32 << min_zoom) > 1.0 {
        tiles.append(&mut coarser(&tiles, min_zoom)?);
        min_zoom -= 1;
    }

    let (top, left) = position((west, north));
    let (bottom, right) = position((east, south));
    // West above east says that the area crosses the meridian.
    let right = if right > 180.0 { right - 360.0 } else { right };
    let chart = RasterChart {
        number: picture.number.clone(),
        name: picture.name.clone(),
        scale: picture.scale,
        bounds: Area {
            south: bottom,
            north: top,
            west: left,
            east: right,
        },
        min_zoom,
        max_zoom,
    };
    Ok((chart, tiles))
}

/// The picture's pixel of each pixel of a block of a tile, of which `exact` says the column and
/// row. Placing is costly (a projection), so it is interpolated from the corners of the block where
/// that is right at its middle, and done pixel by pixel where it is not.
fn positions(exact: impl Fn(usize, usize) -> (f64, f64)) -> [(f64, f64); BLOCK * BLOCK] {
    let last = BLOCK - 1;
    let [nw, ne, sw, se] = [(0, 0), (last, 0), (0, last), (last, last)].map(|(x, y)| exact(x, y));
    let between = |column: usize, row: usize| {
        let (right, down) = (column as f64 / last as f64, row as f64 / last as f64);
        let mix = |nw: f64, ne: f64, sw: f64, se: f64| {
            let north = nw + (ne - nw) * right;
            north + (sw + (se - sw) * right - north) * down
        };
        (mix(nw.0, ne.0, sw.0, se.0), mix(nw.1, ne.1, sw.1, se.1))
    };
    let middle = BLOCK / 2;
    let (there, guess) = (exact(middle, middle), between(middle, middle));
    let near = (there.0 - guess.0).hypot(there.1 - guess.1) < CLOSE;
    std::array::from_fn(|n| {
        let (column, row) = (n % BLOCK, n / BLOCK);
        if near {
            between(column, row)
        } else {
            exact(column, row)
        }
    })
}

/// The level above `zoom`: each pixel is the mean of the covered pixels of its four.
fn coarser(tiles: &Tiles, zoom: u8) -> Result<Tiles, RasterFailure> {
    let parents: BTreeSet<(u32, u32)> = tiles
        .keys()
        .filter(|key| key.0 == zoom)
        .map(|&(_, x, y)| (x / 2, y / 2))
        .collect();
    let mut made = BTreeMap::new();
    for (x, y) in parents {
        let mut rgba = vec![0_u8; BYTES];
        for (right, down) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            let Some(child) = tiles.get(&(zoom, 2 * x + right, 2 * y + down)) else {
                continue;
            };
            let child = decoded(child)?;
            let half = SIDE / 2;
            for row in 0..half {
                for column in 0..half {
                    let (mut sum, mut count) = ([0_u32; 3], 0);
                    for (i, j) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                        let at = ((2 * row + j) * SIDE + 2 * column + i) * 4;
                        if child[at + 3] > 0 {
                            for (total, &value) in sum.iter_mut().zip(&child[at..at + 3]) {
                                *total += u32::from(value);
                            }
                            count += 1;
                        }
                    }
                    if count > 0 {
                        let at =
                            ((down as usize * half + row) * SIDE + right as usize * half + column)
                                * 4;
                        let mean = sum.map(|total| (total / count) as u8);
                        rgba[at..at + 4].copy_from_slice(&[mean[0], mean[1], mean[2], 255]);
                    }
                }
            }
        }
        made.insert((zoom - 1, x, y), encoded(&rgba)?);
    }
    Ok(made)
}

/// Compiles the file into the store of the data directory, replacing the chart of its number.
///
/// # Errors
///
/// The file cannot be read or placed, or the store cannot be used. The store is then as before.
pub fn add_raster(file: &Path, data: &Path) -> Result<RasterChart, RasterFailure> {
    let store = |error: database::chart::ChartError| RasterFailure::Store(format!("{error:?}"));
    let mut source = std::fs::File::open(file).map_err(refused)?;
    let mut bytes = Vec::new();
    source
        .by_ref()
        .take(SQLITE.len() as u64)
        .read_to_end(&mut bytes)
        .map_err(refused)?;
    // An MBTiles file is an SQLite database, whatever its name (SPEC-0239).
    if bytes == SQLITE {
        let mut charts = Charts::open(data).map_err(store)?;
        return charts.add_mbtiles(file).map_err(|error| match error {
            MbtilesError::Refused(why) => RasterFailure::Refused(why),
            MbtilesError::Store(why) => store(why),
        });
    }
    source
        .take(kap::MAX_FILE as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(refused)?;
    let (chart, tiles) = if geotiff::is_tiff(&bytes) {
        if bytes.len() > kap::MAX_FILE {
            return Err(refused(kap::KapError::TooLarge));
        }
        let number = file.file_stem().and_then(|stem| stem.to_str());
        geotiff::pyramid(
            bytes,
            number.ok_or_else(|| refused("its name cannot be read"))?,
        )?
    } else {
        let kap = kap::read(&bytes).map_err(refused)?;
        drop(bytes);
        pyramid(kap)?
    };
    Charts::open(data)
        .map_err(store)?
        .put_raster(&chart, &tiles)
        .map_err(store)?;
    Ok(chart)
}
