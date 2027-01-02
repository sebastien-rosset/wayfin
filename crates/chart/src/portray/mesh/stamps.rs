//! Where the symbols of a mesh are stamped (SPEC-0350). The places are on the world, as those of
//! a mesh, so they are worked out once for every view.

use std::collections::HashMap;

use super::*;
use crate::pieces::{Piece, Point, Shape};
use crate::portray::canvas::At;
use crate::portray::instructions::Symbol;
use crate::portray::patterns::Pattern;
use crate::portray::picture::box_size;
use crate::portray::placement::{self, Anchor};

/// One stamp before the mesh has its origin and its order.
pub(super) struct Stamp {
    /// The place on the world, one unit across.
    pub at: At,
    /// Pixels from there, y down.
    pub offset: [f32; 2],
    /// Degrees clockwise.
    pub turn: f32,
    /// A place in the symbols of the styles.
    pub symbol: u32,
    /// As [`engine_api::ChartMeshCorner::from_pixels`].
    pub from_pixels: f32,
}

impl Stamp {
    /// The stamp from so many pixels across the world only.
    pub(super) fn from(self, from_pixels: f32) -> Self {
        Self {
            from_pixels,
            ..self
        }
    }
}

/// What is stamped: the parts of a symbol at its scale, or a text.
pub(super) enum Drawing {
    Symbol(Vec<Part>, f64),
    /// The runs of strokes about the pivot, in millimetres, their width and colour.
    Strokes(Vec<Vec<At>>, f64, String),
    Text(Label),
}

/// The symbols that are placed, by name and scale, and the texts, by all that they look like;
/// none is a symbol that the catalogue lacks.
#[derive(Default)]
pub(super) struct Known {
    symbols: HashMap<(String, u64), Option<u32>>,
    texts: HashMap<String, Option<u32>>,
}

impl Known {
    /// The place of the symbol among those to draw, added when it is new.
    pub(super) fn place(
        &mut self,
        symbol: &Symbol,
        files: &mut Files<Vec<Part>>,
        symbols: &mut Vec<Drawing>,
    ) -> Option<u32> {
        let key = (symbol.name.clone(), symbol.scale.to_bits());
        *self.symbols.entry(key).or_insert_with(|| {
            let parts = files.get(&symbol.name)?.clone();
            let place = u32::try_from(symbols.len()).ok()?;
            symbols.push(Drawing::Symbol(parts, symbol.scale));
            Some(place)
        })
    }

    /// The place of the text among those to draw, added when it is new.
    pub(super) fn text(&mut self, label: &Label, symbols: &mut Vec<Drawing>) -> Option<u32> {
        let looks = format!(
            "{:?}",
            (
                &label.text,
                label.size.to_bits(),
                &label.colour,
                label.across,
                label.down,
                label.face
            )
        );
        *self.texts.entry(looks).or_insert_with(|| {
            let place = u32::try_from(symbols.len()).ok()?;
            symbols.push(Drawing::Text(label.clone()));
            Some(place)
        })
    }
}

/// The patterns that are placed, by name; none is one that the catalogue lacks.
#[derive(Default)]
pub(super) struct Patterns(HashMap<String, Option<u16>>);

impl Patterns {
    /// The place of the pattern among those of the styles, added when it is new.
    pub(super) fn place(
        &mut self,
        name: &str,
        lattices: &mut Files<Pattern>,
        known: &mut Known,
        files: &mut Files<Vec<Part>>,
        styles: &mut Styles,
    ) -> Option<u16> {
        *self.0.entry(name.to_owned()).or_insert_with(|| {
            let pattern = lattices.get(name)?;
            if styles.patterns.len() >= MOST_PATTERNS {
                return None;
            }
            let symbol = Symbol {
                name: pattern.symbol.clone(),
                at: None,
                offset: (0.0, 0.0),
                rotation: 0.0,
                along: false,
                scale: 1.0,
                place: 0.5,
            };
            // Up is up the picture, where y runs down.
            let pixels = |(x, y): At| [x, -y].map(|part| (part * PIXELS_A_MILLIMETRE) as f32);
            let (v1, v2) = (pixels(pattern.v1), pixels(pattern.v2));
            let symbol = known.place(&symbol, files, &mut styles.symbols)?;
            let place = u16::try_from(styles.patterns.len()).ok()?;
            styles.patterns.push(ChartMeshPattern { symbol, v1, v2 });
            Some(place)
        })
    }
}

/// Web Mercator, one unit across, east of 180° west and south of its northern edge.
fn world(longitude: f64, latitude: f64) -> At {
    let latitude = latitude.clamp(-85.05, 85.05).to_radians();
    (
        (longitude + 180.0) / 360.0,
        (1.0 - latitude.tan().asinh() / std::f64::consts::PI) / 2.0,
    )
}

fn on_world(at: Point) -> At {
    let (longitude, latitude) = at.degrees();
    world(longitude, latitude)
}

/// A line or a ring, unbroken where it crosses the 180° meridian.
pub(super) fn run(points: &[Point]) -> Vec<At> {
    let mut last: Option<f64> = None;
    points
        .iter()
        .map(|&point| {
            let (mut x, y) = on_world(point);
            if let Some(last) = last {
                x -= (x - last).round();
            }
            last = Some(x);
            (x, y)
        })
        .collect()
}

/// Where on a feature its symbol goes, as in a picture (SPEC-0295), by the whole of its areas.
fn anchors(pieces: &[Piece], symbol: &Symbol) -> Vec<Anchor> {
    let upright = |at| Anchor { at, heading: 0.0 };
    if let Some((longitude, latitude)) = symbol.at {
        return vec![upright(world(longitude, latitude))];
    }
    let mut anchors = Vec::new();
    let mut line = Vec::new();
    let mut area: Option<(f64, At)> = None;
    for piece in pieces {
        match &piece.shape {
            Shape::Point(at) => anchors.push(upright(on_world(*at))),
            Shape::Soundings(all) => {
                anchors.extend(all.iter().map(|(at, _)| upright(on_world(*at))));
            }
            // The pieces of one line follow one another.
            Shape::Line(points) => line.extend(run(points)),
            Shape::Area(rings) => {
                let rings: Vec<_> = rings.iter().map(|ring| run(ring)).collect();
                let size = box_size(&rings);
                if size > 0.0 && area.is_none_or(|(largest, _)| size > largest) {
                    area = placement::inside(&rings).map(|at| (size, at)).or(area);
                }
            }
        }
    }
    anchors.extend(placement::along(&line, symbol.place));
    anchors.extend(area.map(|(_, at)| upright(at)));
    anchors
}

/// The stamps of one instruction on one feature, of the symbol at `place`.
pub(super) fn stamps(
    pieces: &[Piece],
    symbol: &Symbol,
    place: u32,
) -> impl Iterator<Item = Stamp> + use<> {
    let (right, up) = symbol.offset;
    let offset = [right, -up].map(|millimetres| (millimetres * PIXELS_A_MILLIMETRE) as f32);
    let (rotation, along) = (symbol.rotation, symbol.along);
    anchors(pieces, symbol).into_iter().map(move |anchor| {
        let turn = rotation + if along { anchor.heading } else { 0.0 };
        Stamp {
            at: anchor.at,
            offset,
            turn: turn.rem_euclid(360.0) as f32,
            symbol: place,
            from_pixels: 0.0,
        }
    })
}

/// The pixels of a run in millimetres, so many times its size.
fn pixels_of(run: &[At], scale: f64) -> Vec<[f32; 2]> {
    let size = PIXELS_A_MILLIMETRE * scale;
    let pixels = |&(x, y): &At| [(x * size) as f32, (y * size) as f32];
    run.iter().map(pixels).collect()
}

/// The shapes of a symbol about its pivot, in pixels.
fn shapes(parts: &[Part], scale: f64, table: &mut Table<'_>) -> Vec<ChartMeshShape> {
    let size = PIXELS_A_MILLIMETRE * scale;
    let mut shapes = Vec::new();
    for part in parts {
        let runs: Vec<_> = part.runs.iter().map(|run| pixels_of(run, scale)).collect();
        if let Some((token, cover)) = &part.fill
            && let Some(colour) = table.place(token, *cover)
        {
            shapes.push(ChartMeshShape {
                runs: runs.clone(),
                width: 0.0,
                colour,
            });
        }
        if let Some((token, width)) = &part.stroke
            && let Some(colour) = table.place(token, 1.0)
        {
            shapes.push(ChartMeshShape {
                runs,
                width: (width * size) as f32,
                colour,
            });
        }
    }
    shapes
}

/// A stamp on the mesh, whose origin is the north-west corner of its bounds.
pub(super) fn on_mesh(mesh: &ChartMesh, stamp: &Stamp, rank: u16) -> ChartMeshStamp {
    let [west, north, ..] = mesh.bounds;
    // The nearer way round from the origin.
    let east = stamp.at.0 - west;
    let east = east - east.round();
    ChartMeshStamp {
        at: [east as f32, (stamp.at.1 - north) as f32],
        offset: stamp.offset,
        turn: stamp.turn,
        symbol: stamp.symbol,
        rank,
        from_pixels: stamp.from_pixels,
    }
}

/// Puts the symbols and their stamps in the mesh, whose bounds are set.
pub(super) fn build(
    mesh: &mut ChartMesh,
    styles: &Styles,
    ranks: &HashMap<Key, u16>,
    table: &mut Table<'_>,
) {
    mesh.symbols = styles
        .symbols
        .iter()
        .map(|drawing| match drawing {
            Drawing::Symbol(parts, scale) => ChartMeshSymbol {
                shapes: shapes(parts, *scale, table),
                text: None,
            },
            Drawing::Strokes(runs, width, colour) => ChartMeshSymbol {
                shapes: table
                    .place(colour, 1.0)
                    .map(|colour| ChartMeshShape {
                        runs: runs.iter().map(|run| pixels_of(run, 1.0)).collect(),
                        width: (width * PIXELS_A_MILLIMETRE) as f32,
                        colour,
                    })
                    .into_iter()
                    .collect(),
                text: None,
            },
            Drawing::Text(label) => ChartMeshSymbol {
                shapes: Vec::new(),
                text: table.place(&label.colour, 1.0).map(|colour| ChartMeshText {
                    text: label.text.clone(),
                    // A point is 1/72 of an inch.
                    size: (label.size * 96.0 / 72.0) as f32,
                    colour,
                    across: label.across,
                    down: label.down,
                    face: label.face,
                }),
            },
        })
        .collect();
    mesh.patterns.clone_from(&styles.patterns);
    let [west, north, ..] = mesh.bounds;
    mesh.stamp_origin = [west, north];
    mesh.stamps = styles
        .stamps
        .iter()
        .filter_map(|(key, stamp)| Some(on_mesh(mesh, stamp, *ranks.get(key)?)))
        .collect();
    mesh.stamps.sort_by_key(|stamp| stamp.rank);
}

#[cfg(test)]
mod tests;
