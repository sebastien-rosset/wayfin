//! A picture in memory: polygons filled, lines stroked, written as PNG.
//!
//! It is what a headless picture needs and no more (ADR-0052). A screen is drawn by
//! `chart-render`.

use std::io::Write as _;

use flate2::write::ZlibEncoder;
use flate2::{Compression, Crc};

/// A position in pixels from the north-west corner.
pub(super) type At = (f64, f64);

/// Red, green and blue pixels, row by row from the top.
#[derive(Debug)]
pub(super) struct Canvas {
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

impl Canvas {
    pub(super) fn new(width: u32, height: u32, colour: [u8; 3]) -> Self {
        let (width, height) = (width as usize, height as usize);
        Self {
            width,
            height,
            pixels: vec![colour; width * height],
        }
    }

    /// The colour of a pixel.
    #[cfg(test)]
    pub(super) fn pixel(&self, x: usize, y: usize) -> [u8; 3] {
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

    /// Strokes a line `width` pixels wide with softened edges; with `dash`, the length of a dash
    /// and of the dash with its gap, in pixels.
    pub(super) fn stroke(
        &mut self,
        line: &[At],
        width: f64,
        dash: Option<(f64, f64)>,
        colour: [u8; 3],
    ) {
        let reach = width / 2.0 + 0.5;
        // How much of each pixel the line covers; laid on once, so that joins are not darker.
        let mut covered = std::collections::HashMap::<(usize, usize), f64>::new();
        for (from, to) in dashes(line, dash, (self.width, self.height), reach) {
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
    pub(super) fn png(&self) -> std::io::Result<Vec<u8>> {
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

/// The part of a segment within the box of the picture, widened by `reach`, as fractions of the
/// segment; none when it passes by.
fn inside(from: At, to: At, size: (usize, usize), reach: f64) -> Option<(f64, f64)> {
    let (mut first, mut last) = (0.0_f64, 1.0_f64);
    #[allow(clippy::cast_precision_loss)]
    let sides = [
        (from.0, to.0 - from.0, size.0 as f64),
        (from.1, to.1 - from.1, size.1 as f64),
    ];
    for (start, step, limit) in sides {
        let (low, high) = (-reach - start, limit + reach - start);
        if step == 0.0 {
            if low > 0.0 || high < 0.0 {
                return None;
            }
        } else {
            let (a, b) = (low / step, high / step);
            first = first.max(a.min(b));
            last = last.min(a.max(b));
        }
    }
    (first <= last).then_some((first, last))
}

/// The segments of a line that are drawn and can be seen. The dashes run on from one segment to
/// the next. What is off the picture costs nothing, however long it is.
fn dashes(
    line: &[At],
    dash: Option<(f64, f64)>,
    size: (usize, usize),
    reach: f64,
) -> Vec<(At, At)> {
    let mut drawn = Vec::new();
    let mut run = 0.0;
    for pair in line.windows(2) {
        let [from, to] = *pair else {
            continue;
        };
        let length = (to.0 - from.0).hypot(to.1 - from.1);
        let Some((first, last)) = inside(from, to, size, reach) else {
            run += length;
            continue;
        };
        let at = |part: f64| {
            (
                from.0 + (to.0 - from.0) * part,
                from.1 + (to.1 - from.1) * part,
            )
        };
        match dash {
            Some((on, every)) if on > 0.0 && every >= 1.0 && length > 0.0 => {
                let from_the_start = ((run + first * length) / every).floor() * every - run;
                // As many as fit in the part that can be seen, so that the steps have an end.
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let most = (((last - first) * length / every) as usize).saturating_add(2);
                for start in
                    std::iter::successors(Some(from_the_start), |start| Some(start + every))
                        .take(most)
                        .take_while(|&start| start < last * length)
                {
                    let begin = (start / length).max(first);
                    let end = ((start + on) / length).min(last);
                    if begin < end {
                        drawn.push((at(begin), at(end)));
                    }
                }
            }
            _ => drawn.push((at(first), at(last))),
        }
        run += length;
    }
    drawn
}

#[cfg(test)]
mod tests;
