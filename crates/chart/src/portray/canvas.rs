//! What is to be drawn, gathered as drawing data: polygons filled, lines cut into segments.
//!
//! `chart-render` draws it (ADR-0053).

use engine_api::PictureShape;

#[cfg(test)]
pub(super) mod paint;

/// A position in pixels from the north-west corner.
pub(super) type At = (f64, f64);

/// The shapes of a picture, in order.
#[derive(Debug)]
pub(super) struct Canvas {
    width: usize,
    height: usize,
    pub(super) background: [u8; 3],
    pub(super) shapes: Vec<PictureShape>,
}

impl Canvas {
    pub(super) fn new(width: u32, height: u32, background: [u8; 3]) -> Self {
        Self {
            width: width as usize,
            height: height as usize,
            background,
            shapes: Vec::new(),
        }
    }

    /// The colour of a pixel as the tests paint it.
    #[cfg(test)]
    pub(super) fn pixel(&self, x: usize, y: usize) -> [u8; 3] {
        #[allow(clippy::cast_possible_truncation)]
        let (width, height) = (self.width as u32, self.height as u32);
        let mut painter = paint::Painter::new(width, height, self.background);
        self.shapes.iter().for_each(|shape| painter.shape(shape));
        painter.pixel(x, y)
    }

    fn area(&mut self, rings: &[Vec<At>], colour: [u8; 3], cover: f64, soft: bool) {
        self.shapes.push(PictureShape::Fill {
            rings: rings.to_vec(),
            colour,
            cover,
            soft,
        });
    }

    /// Fills the places inside an odd number of the rings. Edges are not softened, so that the
    /// pieces an area is cut into leave no seam.
    pub(super) fn fill(&mut self, rings: &[Vec<At>], colour: [u8; 3], cover: f64) {
        self.area(rings, colour, cover, false);
    }

    /// Fills as [`Canvas::fill`] does, with edges that may be softened. For shapes that are not
    /// cut into pieces.
    pub(super) fn fill_soft(&mut self, rings: &[Vec<At>], colour: [u8; 3], cover: f64) {
        self.area(rings, colour, cover, true);
    }

    /// Repeats the shapes of `tile` at places, inside the rings.
    pub(super) fn pattern(&mut self, rings: &[Vec<At>], tile: Vec<PictureShape>, places: Vec<At>) {
        self.shapes.push(PictureShape::Pattern {
            rings: rings.to_vec(),
            tile,
            places,
        });
    }

    /// Writes a text aligned to a place, when any of it can reach the picture.
    pub(super) fn text(&mut self, shape: PictureShape) {
        let PictureShape::Text { at, text, size, .. } = &shape else {
            return;
        };
        // No character is wider than its font is high.
        #[allow(clippy::cast_precision_loss)]
        let reach = size * text.chars().count() as f64;
        #[allow(clippy::cast_precision_loss)]
        let near = |at: f64, side: usize| at >= -reach && at <= side as f64 + reach;
        if near(at.0, self.width) && near(at.1, self.height) {
            self.shapes.push(shape);
        }
    }

    /// Strokes a line `width` pixels wide with round ends; with `dash`, the length of a dash
    /// and of the dash with its gap, in pixels.
    pub(super) fn stroke(
        &mut self,
        line: &[At],
        width: f64,
        dash: Option<(f64, f64)>,
        colour: [u8; 3],
    ) {
        let reach = width / 2.0 + 0.5;
        let segments: Vec<[At; 2]> = dashes(line, dash, (self.width, self.height), reach)
            .into_iter()
            .map(|(from, to)| [from, to])
            .collect();
        if !segments.is_empty() {
            self.shapes.push(PictureShape::Stroke {
                segments,
                width,
                colour,
            });
        }
    }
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
