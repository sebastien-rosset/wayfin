//! The tests' own painter of drawing data, pixel for pixel the same on every machine: what a
//! picture holds is tested with it, without a graphics adapter (SPEC-0282). What the product
//! draws with is `chart-render`.

use std::io::Write as _;

use engine_api::{ChartPicture, PictureShape};
use flate2::write::ZlibEncoder;
use flate2::{Compression, Crc};

use super::At;

/// Red, green and blue pixels, row by row from the top.
#[derive(Debug)]
pub(crate) struct Painter {
    width: usize,
    height: usize,
    pixels: Vec<[u8; 3]>,
}

/// The pixels of `0..limit` whose middles may lie from `from` to `to`.
fn span(from: f64, to: f64, limit: usize) -> std::ops::Range<usize> {
    #[allow(clippy::cast_precision_loss)]
    let limit_at = limit as f64;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let pixel = |at: f64| at.clamp(0.0, limit_at) as usize;
    pixel((from - 0.5).ceil())..pixel((to + 0.5).floor())
}

impl Painter {
    pub(crate) fn new(width: u32, height: u32, colour: [u8; 3]) -> Self {
        let (width, height) = (width as usize, height as usize);
        Self {
            width,
            height,
            pixels: vec![colour; width * height],
        }
    }

    /// The painting of a picture.
    pub(crate) fn of(picture: &ChartPicture) -> Self {
        let mut painter = Self::new(picture.width, picture.height, picture.background);
        for shape in &picture.shapes {
            painter.shape(shape);
        }
        painter
    }

    pub(crate) fn shape(&mut self, shape: &PictureShape) {
        match shape {
            // Text needs a font: tests read what it says from the shapes.
            PictureShape::Text { .. } => {}
            PictureShape::Pattern {
                rings,
                tile,
                places,
            } => self.pattern(rings, tile, places),
            PictureShape::Fill {
                rings,
                colour,
                cover,
                soft: true,
            } => self.fill_soft(rings, *colour, *cover),
            PictureShape::Fill {
                rings,
                colour,
                cover,
                soft: false,
            } => self.fill(rings, *colour, *cover),
            PictureShape::Stroke {
                segments,
                width,
                colour,
            } => {
                let segments: Vec<_> = segments.iter().map(|&[a, b]| (a, b)).collect();
                self.segments(&segments, *width, *colour);
            }
        }
    }

    /// The colour of a pixel.
    pub(crate) fn pixel(&self, x: usize, y: usize) -> [u8; 3] {
        self.pixels
            .get(y * self.width + x)
            .copied()
            .unwrap_or_default()
    }

    /// Lays a colour over a pixel, `cover` from 0 to 1 of it.
    fn blend(&mut self, x: usize, y: usize, colour: [u8; 3], cover: f64) {
        let Some(pixel) = self.pixels.get_mut(y * self.width + x) else {
            return;
        };
        for (under, over) in pixel.iter_mut().zip(colour) {
            let mixed = f64::from(*under) + (f64::from(over) - f64::from(*under)) * cover;
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let mixed = mixed.round().clamp(0.0, 255.0) as u8;
            *under = mixed;
        }
    }

    /// Fills the pixels whose middles are inside an odd number of the rings. Edges are not
    /// softened, so that the pieces an area is cut into leave no seam.
    pub(super) fn fill(&mut self, rings: &[Vec<At>], colour: [u8; 3], cover: f64) {
        let edges: Vec<(At, At)> = rings
            .iter()
            .flat_map(|ring| ring.iter().zip(ring.iter().cycle().skip(1)))
            .map(|(&a, &b)| (a, b))
            .collect();
        let rows = edges.iter().fold((f64::MAX, f64::MIN), |(low, high), e| {
            (low.min(e.0.1), high.max(e.0.1))
        });
        let mut crossings = Vec::new();
        for y in span(rows.0, rows.1, self.height) {
            #[allow(clippy::cast_precision_loss)]
            let middle = y as f64 + 0.5;
            crossings.clear();
            crossings.extend(
                edges
                    .iter()
                    .filter(|(a, b)| (a.1 > middle) != (b.1 > middle))
                    .map(|(a, b)| a.0 + (middle - a.1) / (b.1 - a.1) * (b.0 - a.0)),
            );
            crossings.sort_by(f64::total_cmp);
            for &[from, to] in crossings.as_chunks::<2>().0 {
                for x in span(from, to, self.width) {
                    self.blend(x, y, colour, cover);
                }
            }
        }
    }

    /// Repeats a tile at places, inside the rings.
    fn pattern(&mut self, rings: &[Vec<At>], tile: &[PictureShape], places: &[At]) {
        let before = self.pixels.clone();
        for &(x, y) in places {
            let moved = |at: &At| (at.0 + x, at.1 + y);
            for shape in tile {
                match shape {
                    PictureShape::Fill {
                        rings,
                        colour,
                        cover,
                        ..
                    } => {
                        let rings: Vec<Vec<At>> = rings
                            .iter()
                            .map(|ring| ring.iter().map(moved).collect())
                            .collect();
                        self.fill(&rings, *colour, *cover);
                    }
                    PictureShape::Stroke {
                        segments,
                        width,
                        colour,
                    } => {
                        let segments: Vec<(At, At)> = segments
                            .iter()
                            .map(|[from, to]| (moved(from), moved(to)))
                            .collect();
                        self.segments(&segments, *width, *colour);
                    }
                    _ => {}
                }
            }
        }
        // What is outside the rings stays as it was.
        let mut inside = Self::new(1, 1, [0; 3]);
        (inside.width, inside.height) = (self.width, self.height);
        inside.pixels = vec![[0; 3]; before.len()];
        inside.fill(rings, [255; 3], 1.0);
        for ((pixel, before), inside) in self.pixels.iter_mut().zip(before).zip(inside.pixels) {
            if inside == [0; 3] {
                *pixel = before;
            }
        }
    }

    /// Fills as [`Canvas::fill`] does, with the edges softened: each pixel is covered by the
    /// share of it that is inside, taken on four rows across it. For shapes that are not cut
    /// into pieces.
    pub(super) fn fill_soft(&mut self, rings: &[Vec<At>], colour: [u8; 3], cover: f64) {
        const ROWS: u32 = 4;
        let edges: Vec<(At, At)> = rings
            .iter()
            .flat_map(|ring| ring.iter().zip(ring.iter().cycle().skip(1)))
            .map(|(&a, &b)| (a, b))
            .collect();
        let rows = edges.iter().fold((f64::MAX, f64::MIN), |(low, high), e| {
            (low.min(e.0.1), high.max(e.0.1))
        });
        let mut crossings = Vec::new();
        let mut shares = std::collections::HashMap::<usize, f64>::new();
        for y in span(rows.0 - 0.5, rows.1 + 0.5, self.height) {
            shares.clear();
            for row in 0..ROWS {
                #[allow(clippy::cast_precision_loss)]
                let at = y as f64 + (f64::from(row) + 0.5) / f64::from(ROWS);
                crossings.clear();
                crossings.extend(
                    edges
                        .iter()
                        .filter(|(a, b)| (a.1 > at) != (b.1 > at))
                        .map(|(a, b)| a.0 + (at - a.1) / (b.1 - a.1) * (b.0 - a.0)),
                );
                crossings.sort_by(f64::total_cmp);
                for &[from, to] in crossings.as_chunks::<2>().0 {
                    for x in span(from - 0.5, to + 0.5, self.width) {
                        #[allow(clippy::cast_precision_loss)]
                        let left = x as f64;
                        let share = (to.min(left + 1.0) - from.max(left)).clamp(0.0, 1.0);
                        *shares.entry(x).or_default() += share / f64::from(ROWS);
                    }
                }
            }
            for (&x, &share) in &shares {
                self.blend(x, y, colour, share.min(1.0) * cover);
            }
        }
    }

    /// Strokes segments that are already cut to the picture and into dashes.
    pub(crate) fn segments(&mut self, segments: &[(At, At)], width: f64, colour: [u8; 3]) {
        let reach = width / 2.0 + 0.5;
        // How much of each pixel the line covers; laid on once, so that joins are not darker.
        let mut covered = std::collections::HashMap::<(usize, usize), f64>::new();
        for &(from, to) in segments {
            let columns = span(
                from.0.min(to.0) - reach,
                from.0.max(to.0) + reach,
                self.width,
            );
            for y in span(
                from.1.min(to.1) - reach,
                from.1.max(to.1) + reach,
                self.height,
            ) {
                for x in columns.clone() {
                    #[allow(clippy::cast_precision_loss)]
                    let middle = (x as f64 + 0.5, y as f64 + 0.5);
                    let cover = (reach - distance(middle, from, to)).clamp(0.0, 1.0);
                    if cover > 0.0 {
                        let most = covered.entry((x, y)).or_default();
                        *most = most.max(cover);
                    }
                }
            }
        }
        for ((x, y), cover) in covered {
            self.blend(x, y, colour, cover);
        }
    }

    /// The picture as PNG, 8 bits of red, green and blue.
    pub(crate) fn png(&self) -> std::io::Result<Vec<u8>> {
        let mut data = ZlibEncoder::new(Vec::new(), Compression::fast());
        for row in self.pixels.chunks_exact(self.width.max(1)) {
            // No filter.
            data.write_all(&[0])?;
            data.write_all(row.as_flattened())?;
        }
        let mut header = Vec::new();
        for side in [self.width, self.height] {
            header.extend(u32::try_from(side).unwrap_or(u32::MAX).to_be_bytes());
        }
        // 8 bits, red green and blue, and the only compression, filtering and order.
        header.extend([8, 2, 0, 0, 0]);
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        chunk(&mut png, *b"IHDR", &header);
        chunk(&mut png, *b"IDAT", &data.finish()?);
        chunk(&mut png, *b"IEND", &[]);
        Ok(png)
    }
}

fn chunk(to: &mut Vec<u8>, name: [u8; 4], data: &[u8]) {
    to.extend(u32::try_from(data.len()).unwrap_or(u32::MAX).to_be_bytes());
    let mut check = Crc::new();
    check.update(&name);
    check.update(data);
    to.extend(name);
    to.extend(data);
    to.extend(check.sum().to_be_bytes());
}

/// How far a position is from the segment.
fn distance(at: At, from: At, to: At) -> f64 {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let length = dx * dx + dy * dy;
    let along = if length > 0.0 {
        (((at.0 - from.0) * dx + (at.1 - from.1) * dy) / length).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (at.0 - from.0 - along * dx).hypot(at.1 - from.1 - along * dy)
}
