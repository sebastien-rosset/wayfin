//! The shapes of a picture as triangles.
//!
//! A fill is drawn in two steps: a fan of each ring turns the stencil of the places it passes
//! over, which leaves those inside an odd number of rings; then a box over the rings colours
//! them. No ring has to be cut into triangles, whatever its shape.

use engine_api::{ChartPicture, PictureShape};

/// The sides of the round end of a stroke.
const END: u32 = 12;

/// The largest coordinate kept, in pixels: far past the widest picture.
const FAR: f64 = 1.0e6;

/// Twice the area of a triangle that is taken to have none, in square pixels.
const NO_AREA: f64 = 1.0e-3;

/// A corner: its place in clip space and its colour.
pub(crate) type Vertex = [f32; 6];

/// What to do with a run of corners, three to a triangle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Step {
    /// Turn the stencil, colour nothing.
    Stencil,
    /// Colour where the stencil is turned, and clear it.
    Cover,
    /// Colour.
    Paint,
    /// Turn the stencil that a pattern is cut to, colour nothing.
    Clip,
    /// As [`Step::Stencil`], [`Step::Cover`] and [`Step::Paint`], inside the cut only.
    InnerStencil,
    InnerCover,
    InnerPaint,
    /// Clear the cut.
    Unclip,
    /// Write the texts of a run.
    Text(u32),
}

pub(crate) struct Mesh {
    width: f64,
    height: f64,
    pub(crate) vertices: Vec<Vertex>,
    /// Each step and the corner after its last.
    pub(crate) steps: Vec<(Step, u32)>,
    /// The runs of texts that follow one another, each as places in the shapes of the picture.
    pub(crate) texts: Vec<Vec<usize>>,
}

impl Mesh {
    pub(crate) fn of(picture: &ChartPicture) -> Self {
        let mut mesh = Self {
            width: f64::from(picture.width),
            height: f64::from(picture.height),
            vertices: Vec::new(),
            steps: Vec::new(),
            texts: Vec::new(),
        };
        for (at, shape) in picture.shapes.iter().enumerate() {
            match shape {
                PictureShape::Fill {
                    rings,
                    colour,
                    cover,
                    ..
                } => mesh.fill(rings, *colour, *cover),
                PictureShape::Stroke {
                    segments,
                    width,
                    colour,
                } => mesh.stroke(segments, *width, *colour),
                PictureShape::Text { .. } => mesh.text(at),
                PictureShape::Pattern {
                    rings,
                    tile,
                    places,
                } => mesh.pattern(rings, tile, places),
            }
        }
        mesh
    }

    fn triangle(&mut self, corners: [(f64, f64); 3], colour: [f32; 4]) {
        for (x, y) in corners {
            #[allow(clippy::cast_possible_truncation)]
            let at = (
                (x / self.width * 2.0 - 1.0) as f32,
                (1.0 - y / self.height * 2.0) as f32,
            );
            let [r, g, b, a] = colour;
            self.vertices.push([at.0, at.1, r, g, b, a]);
        }
    }

    /// Ends a run of one step, joined to the run before when that does the same.
    fn end(&mut self, step: Step) {
        let end = u32::try_from(self.vertices.len()).unwrap_or(u32::MAX);
        match self.steps.last_mut() {
            Some((last, to)) if *last == step && matches!(step, Step::Paint | Step::InnerPaint) => {
                *to = end;
            }
            _ => self.steps.push((step, end)),
        }
    }

    /// Adds the text at a place of the shapes to the run that it follows, or to a new one.
    fn text(&mut self, at: usize) {
        match (self.steps.last(), self.texts.last_mut()) {
            (Some((Step::Text(_), _)), Some(run)) => run.push(at),
            _ => {
                let run = u32::try_from(self.texts.len()).unwrap_or(u32::MAX);
                self.texts.push(vec![at]);
                self.end(Step::Text(run));
            }
        }
    }

    fn fill(&mut self, rings: &[Vec<(f64, f64)>], colour: [u8; 3], cover: f64) {
        let colour = rgba(colour, cover);
        if let Some(around) = around(rings) {
            self.fan(rings, colour);
            self.end(Step::Stencil);
            self.boxed(around, colour);
            self.end(Step::Cover);
        }
    }

    /// A fan of each ring, which turns the stencil.
    fn fan(&mut self, rings: &[Vec<(f64, f64)>], colour: [f32; 4]) {
        for ring in rings {
            let ring: Vec<_> = ring.iter().copied().filter(|at| whole(*at)).collect();
            for pair in ring.windows(2).skip(1) {
                // A triangle without an area covers nothing, and Mesa's software driver loses
                // the fill when the stencil is given one.
                if let (Some(&from), [a, b]) = (ring.first(), pair)
                    && area(from, *a, *b) > NO_AREA
                {
                    self.triangle([from, *a, *b], colour);
                }
            }
        }
    }

    fn boxed(&mut self, (low, high): Around, colour: [f32; 4]) {
        let (a, b, c, d) = (low, (high.0, low.1), high, (low.0, high.1));
        self.triangle([a, b, c], colour);
        self.triangle([a, c, d], colour);
    }

    /// The tile at each place, cut to the rings.
    fn pattern(&mut self, rings: &[Vec<(f64, f64)>], tile: &[PictureShape], places: &[(f64, f64)]) {
        let Some(around_rings) = around(rings) else {
            return;
        };
        self.fan(rings, [0.0; 4]);
        self.end(Step::Clip);
        for &(x, y) in places.iter().filter(|at| whole(**at)) {
            let moved = |at: &(f64, f64)| (at.0 + x, at.1 + y);
            for shape in tile {
                match shape {
                    PictureShape::Fill {
                        rings,
                        colour,
                        cover,
                        ..
                    } => {
                        let rings: Vec<Vec<_>> = rings
                            .iter()
                            .map(|ring| ring.iter().map(moved).collect())
                            .collect();
                        let colour = rgba(*colour, *cover);
                        if let Some(around) = around(&rings) {
                            self.fan(&rings, colour);
                            self.end(Step::InnerStencil);
                            self.boxed(around, colour);
                            self.end(Step::InnerCover);
                        }
                    }
                    PictureShape::Stroke {
                        segments,
                        width,
                        colour,
                    } => {
                        let segments: Vec<_> = segments
                            .iter()
                            .map(|[from, to]| [moved(from), moved(to)])
                            .collect();
                        self.lines(&segments, *width, *colour);
                        self.end(Step::InnerPaint);
                    }
                    // A tile holds no text and no pattern.
                    PictureShape::Text { .. } | PictureShape::Pattern { .. } => {}
                }
            }
        }
        self.boxed(around_rings, [0.0; 4]);
        self.end(Step::Unclip);
    }

    fn stroke(&mut self, segments: &[[(f64, f64); 2]], width: f64, colour: [u8; 3]) {
        self.lines(segments, width, colour);
        self.end(Step::Paint);
    }

    /// The triangles of segments with round ends.
    fn lines(&mut self, segments: &[[(f64, f64); 2]], width: f64, colour: [u8; 3]) {
        if !(width > 0.0 && width < FAR) {
            return;
        }
        let colour = rgba(colour, 1.0);
        let half = width / 2.0;
        for &[from, to] in segments {
            if !(whole(from) && whole(to)) {
                continue;
            }
            let along = (to.0 - from.0, to.1 - from.1);
            let length = along.0.hypot(along.1);
            if length > 0.0 {
                let side = (-along.1 / length * half, along.0 / length * half);
                let a = (from.0 + side.0, from.1 + side.1);
                let b = (to.0 + side.0, to.1 + side.1);
                let c = (to.0 - side.0, to.1 - side.1);
                let d = (from.0 - side.0, from.1 - side.1);
                self.triangle([a, b, c], colour);
                self.triangle([a, c, d], colour);
            }
            for end in [from, to] {
                let round = |corner: u32| {
                    let turn = std::f64::consts::TAU * f64::from(corner) / f64::from(END);
                    (end.0 + half * turn.cos(), end.1 + half * turn.sin())
                };
                for corner in 0..END {
                    self.triangle([end, round(corner), round(corner + 1)], colour);
                }
            }
        }
    }
}

/// The box about the places of rings that can be drawn; none when there is none.
type Around = ((f64, f64), (f64, f64));

fn around(rings: &[Vec<(f64, f64)>]) -> Option<Around> {
    let mut points = rings.iter().flatten().filter(|at| whole(**at));
    let &first = points.next()?;
    let (mut low, mut high) = (first, first);
    for &(x, y) in points {
        low = (low.0.min(x), low.1.min(y));
        high = (high.0.max(x), high.1.max(y));
    }
    Some((low, high))
}

/// Twice the area of a triangle.
fn area(a: (f64, f64), b: (f64, f64), c: (f64, f64)) -> f64 {
    ((b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0)).abs()
}

/// Whether a place can be drawn.
fn whole((x, y): (f64, f64)) -> bool {
    x.abs() <= FAR && y.abs() <= FAR
}

fn rgba(colour: [u8; 3], cover: f64) -> [f32; 4] {
    let [r, g, b] = colour.map(|part| f32::from(part) / 255.0);
    #[allow(clippy::cast_possible_truncation)]
    let cover = if cover.is_finite() {
        cover.clamp(0.0, 1.0) as f32
    } else {
        1.0
    };
    [r, g, b, cover]
}

#[cfg(test)]
mod tests;
