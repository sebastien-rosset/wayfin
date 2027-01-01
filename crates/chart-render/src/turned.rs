//! Turned texts as fills of their outlines (SPEC-0298): the text pipeline draws upright only.

use std::borrow::Cow;

use engine_api::{ChartPicture, PictureShape};
use glyphon::SwashCache;
use glyphon::cosmic_text::Command;

use crate::text::{Laid, fonts, lay};

/// The straight pieces a curve of a letter is cut into.
const PIECES: u8 = 6;

/// The picture with every turned text as the fill of its letters; itself when it has none.
pub(crate) fn outlined(picture: &ChartPicture) -> Cow<'_, ChartPicture> {
    let is_turned = |shape: &PictureShape| matches!(shape, PictureShape::Text { turn, .. } if turn % 360.0 != 0.0);
    if !picture.shapes.iter().any(is_turned) {
        return Cow::Borrowed(picture);
    }
    let mut fonts = fonts();
    let mut swash = SwashCache::new();
    let mut picture = picture.clone();
    for shape in &mut picture.shapes {
        if !is_turned(shape) {
            continue;
        }
        let PictureShape::Text {
            at, colour, turn, ..
        } = *shape
        else {
            continue;
        };
        let rings = lay(&mut fonts, shape)
            .map(|laid| rings(&laid, &mut fonts, &mut swash, at, turn.to_radians()))
            .unwrap_or_default();
        *shape = PictureShape::Fill {
            rings,
            colour,
            cover: 1.0,
            soft: true,
        };
    }
    Cow::Owned(picture)
}

/// The outlines of the letters of a laid out text, turned clockwise about a place.
fn rings(
    laid: &Laid,
    fonts: &mut glyphon::FontSystem,
    swash: &mut SwashCache,
    about: (f64, f64),
    turn: f64,
) -> Vec<Vec<(f64, f64)>> {
    let (sin, cos) = turn.sin_cos();
    let turned = |(x, y): (f32, f32)| {
        let (dx, dy) = (f64::from(x) - about.0, f64::from(y) - about.1);
        (about.0 + dx * cos - dy * sin, about.1 + dx * sin + dy * cos)
    };
    let mut rings = Vec::new();
    for line in laid.buffer.layout_runs() {
        for glyph in line.glyphs {
            let place = glyph.physical((laid.left, laid.top + line.line_y), 1.0);
            let Some(outline) = swash.get_outline_commands(fonts, place.cache_key) else {
                continue;
            };
            // The outline has its foot at the place, with up as positive.
            #[allow(clippy::cast_precision_loss)]
            let (left, foot) = (place.x as f32, place.y as f32);
            let at = |x: f32, y: f32| (left + x, foot - y);
            let mut ring: Vec<(f32, f32)> = Vec::new();
            let mut close = |ring: &mut Vec<(f32, f32)>| {
                if ring.len() > 2 {
                    rings.push(ring.iter().map(|&one| turned(one)).collect());
                }
                ring.clear();
            };
            for command in outline {
                let from = ring.last().copied().unwrap_or_default();
                match *command {
                    Command::MoveTo(to) => {
                        close(&mut ring);
                        ring.push(at(to.x, to.y));
                    }
                    Command::LineTo(to) => ring.push(at(to.x, to.y)),
                    Command::QuadTo(control, to) => {
                        let (control, to) = (at(control.x, control.y), at(to.x, to.y));
                        ring.extend(curve(|t| {
                            mix(mix(from, control, t), mix(control, to, t), t)
                        }));
                    }
                    Command::CurveTo(first, second, to) => {
                        let (first, second) = (at(first.x, first.y), at(second.x, second.y));
                        let to = at(to.x, to.y);
                        ring.extend(curve(|t| {
                            let (a, b) = (mix(from, first, t), mix(first, second, t));
                            mix(mix(a, b, t), mix(b, mix(second, to, t), t), t)
                        }));
                    }
                    Command::Close => close(&mut ring),
                }
            }
            close(&mut ring);
        }
    }
    rings
}

fn mix((ax, ay): (f32, f32), (bx, by): (f32, f32), t: f32) -> (f32, f32) {
    (ax + (bx - ax) * t, ay + (by - ay) * t)
}

/// The points along a curve after its start.
fn curve(at: impl Fn(f32) -> (f32, f32)) -> impl Iterator<Item = (f32, f32)> {
    (1..=PIECES).map(move |piece| at(f32::from(piece) / f32::from(PIECES)))
}
