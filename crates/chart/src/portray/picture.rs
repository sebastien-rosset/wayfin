//! The picture: Web Mercator, north up, drawn on the CPU (ADR-0052).

use std::collections::BTreeMap;
use std::path::Path;

use geodesy::Position;

use super::Colours;
use super::canvas::{At, Canvas};
use super::catalogue::{Catalogue, read_text};
use super::host::Portrayed;
use super::instructions::{self, Draw, LineStyle, Place, Symbol};
use super::placement::{self, Anchor};
use super::symbols::{self, Part};
use crate::pieces::{EdgeRef, Point, Shape, Topology};
use crate::query::Stored;
use engine_api::{Area, ChartPicture, ChartPictureError, MAX_PICTURE_PIXELS, MIN_PICTURE_PIXELS};

/// The pixels of a millimetre of the rules' widths, as on a screen of 96 pixels an inch.
const PIXELS_A_MILLIMETRE: f64 = 96.0 / 25.4;
/// The token of the colour where nothing is charted.
const NO_DATA: &str = "NODTA";
/// The latitude at which Web Mercator ends.
const EDGE: f64 = 85.05;

/// Where a position falls in the picture.
#[derive(Debug, Clone, Copy)]
pub(super) struct Frame {
    west: f64,
    top: f64,
    scale: f64,
    pub width: u32,
    pub height: u32,
}

/// Web Mercator, in degrees of longitude.
fn northing(latitude: f64) -> f64 {
    let latitude = latitude.clamp(-EDGE, EDGE).to_radians();
    latitude.tan().asinh().to_degrees()
}

/// The box of all the pieces; a cell across the 180° meridian gives all longitudes.
fn extent(features: &[Stored<'_>]) -> Option<Area> {
    let bounds = features
        .iter()
        .flat_map(|feature| feature.pieces.iter())
        .filter_map(|piece| piece.shape.bounds());
    let [mut west, mut east, mut south, mut north] = [i32::MAX, i32::MIN, i32::MAX, i32::MIN];
    for one in bounds {
        west = west.min(one.west);
        east = east.max(one.east);
        south = south.min(one.south);
        north = north.max(one.north);
    }
    (west <= east).then(|| Area {
        south: f64::from(south) / 1e7,
        north: f64::from(north) / 1e7,
        west: f64::from(west) / 1e7,
        east: f64::from(east) / 1e7,
    })
}

impl Frame {
    pub(super) fn new(
        features: &[Stored<'_>],
        area: Option<&Area>,
        width: u32,
    ) -> Result<Self, ChartPictureError> {
        let area = area
            .copied()
            .or_else(|| extent(features))
            .ok_or(ChartPictureError::Size)?;
        if !(MIN_PICTURE_PIXELS..=MAX_PICTURE_PIXELS).contains(&width) {
            return Err(ChartPictureError::Size);
        }
        // An area across the 180° meridian has its east below its west.
        let mut across = area.east - area.west;
        if across < 0.0 {
            across += 360.0;
        }
        let top = northing(area.north);
        let down = top - northing(area.south);
        let finite = [area.west, area.east, area.south, area.north]
            .iter()
            .all(|number| number.is_finite());
        if !finite || across <= 0.0 || across > 360.0 || down <= 0.0 {
            return Err(ChartPictureError::Size);
        }
        let scale = f64::from(width) / across;
        let height = (down * scale).round();
        if !(1.0..=f64::from(MAX_PICTURE_PIXELS)).contains(&height) {
            return Err(ChartPictureError::Size);
        }
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let height = height as u32;
        Ok(Self {
            west: area.west,
            top,
            scale,
            width,
            height,
        })
    }

    /// The pixel of a position, which may be outside the picture.
    pub(super) fn pixel(&self, at: Point) -> At {
        let (longitude, latitude) = at.degrees();
        // The nearer way round from the western edge.
        let mut east = (longitude - self.west).rem_euclid(360.0);
        if east > 180.0 + f64::from(self.width) / self.scale / 2.0 {
            east -= 360.0;
        }
        (
            east * self.scale,
            (self.top - northing(latitude)) * self.scale,
        )
    }

    fn line(&self, line: &[Point]) -> Vec<At> {
        line.iter().map(|&at| self.pixel(at)).collect()
    }
}

/// Strokes a line in a style. Says whether the palette has its colour.
fn stroke(
    picture: &mut Canvas,
    frame: &Frame,
    line: &[Point],
    style: &LineStyle,
    colours: &Colours,
) -> bool {
    let Some(&colour) = colours.0.get(&style.colour) else {
        return false;
    };
    let pixels = |millimetres: f64| millimetres * PIXELS_A_MILLIMETRE;
    picture.stroke(
        &frame.line(line),
        pixels(style.width),
        style.dash.map(|(on, every)| (pixels(on), pixels(every))),
        colour,
    );
    true
}

/// Strokes the edges of the uses that are to be drawn: not masked, not on the limit of the data.
fn edges<'a>(
    picture: &mut Canvas,
    frame: &Frame,
    uses: impl Iterator<Item = &'a EdgeRef>,
    style: &LineStyle,
    topology: &Topology,
    colours: &Colours,
) -> bool {
    let mut drawn = false;
    for used in uses.filter(|used| !used.masked && !used.data_limit) {
        if let Some(line) = topology.edges.get(&used.edge) {
            drawn |= stroke(picture, frame, line, style, colours);
        }
    }
    drawn
}

/// The symbols read so far; none is one that the catalogue does not have or cannot be read.
struct Symbols<'a> {
    directory: &'a Path,
    read: BTreeMap<String, Option<Vec<Part>>>,
}

impl Symbols<'_> {
    fn get(&mut self, name: &str) -> Option<&Vec<Part>> {
        let directory = self.directory;
        self.read
            .entry(name.to_owned())
            .or_insert_with(|| {
                // A name, and not a path to somewhere else.
                let named = name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
                let text = named.then(|| read_text(&directory.join(format!("{name}.svg"))));
                text.and_then(|text| symbols::read(&text.ok()?).ok())
            })
            .as_ref()
    }
}

/// Where on a feature its symbol goes.
fn anchors(frame: &Frame, feature: &Stored<'_>, symbol: &Symbol) -> Vec<Anchor> {
    let upright = |at| Anchor { at, heading: 0.0 };
    if let Some((longitude, latitude)) = symbol.at {
        let at = Position::from_degrees(latitude, longitude);
        return at
            .map(|at| upright(frame.pixel(Point::new(at))))
            .into_iter()
            .collect();
    }
    let mut anchors = Vec::new();
    let mut line = Vec::new();
    let mut area: Option<(f64, At)> = None;
    for piece in feature.pieces {
        match &piece.shape {
            Shape::Point(at) => anchors.push(upright(frame.pixel(*at))),
            Shape::Soundings(all) => {
                anchors.extend(all.iter().map(|(at, _)| upright(frame.pixel(*at))));
            }
            // The pieces of one line follow one another.
            Shape::Line(run) => line.extend(frame.line(run)),
            // The largest piece stands for the area.
            Shape::Area(rings) => {
                let Some(size) = piece.shape.bounds() else {
                    continue;
                };
                let size = f64::from(size.east - size.west) * f64::from(size.north - size.south);
                if area.is_none_or(|(largest, _)| size > largest) {
                    let rings: Vec<_> = rings.iter().map(|ring| frame.line(ring)).collect();
                    area = placement::inside(&rings).map(|at| (size, at)).or(area);
                }
            }
        }
    }
    anchors.extend(placement::along(&line, symbol.place));
    anchors.extend(area.map(|(_, at)| upright(at)));
    anchors
}

/// Draws a symbol wherever the feature has a place for it.
fn stamp(
    picture: &mut Canvas,
    frame: &Frame,
    feature: &Stored<'_>,
    symbol: &Symbol,
    parts: &[Part],
    colours: &Colours,
) -> bool {
    let mut drawn = false;
    for anchor in anchors(frame, feature, symbol) {
        let to = placement::placed(symbol, anchor, PIXELS_A_MILLIMETRE);
        for part in parts {
            let runs: Vec<Vec<At>> = part
                .runs
                .iter()
                .map(|run| run.iter().map(|&at| to(at)).collect())
                .collect();
            if let Some((token, cover)) = &part.fill
                && let Some(&colour) = colours.0.get(token)
            {
                picture.fill_soft(&runs, colour, *cover);
                drawn = true;
            }
            if let Some((token, width)) = &part.stroke
                && let Some(&colour) = colours.0.get(token)
            {
                let width = width * symbol.scale * PIXELS_A_MILLIMETRE;
                for run in &runs {
                    picture.stroke(run, width, None, colour);
                }
                drawn = true;
            }
        }
    }
    drawn
}

/// Draws one instruction on one feature. Says whether there was anything to draw it on.
fn draw_one(
    picture: &mut Canvas,
    frame: &Frame,
    feature: &Stored<'_>,
    draw: &Draw,
    topology: &Topology,
    colours: &Colours,
) -> bool {
    // The outline of an area cannot be drawn from its pieces, which have the cuts between
    // them, so lines follow the edges where the store has them.
    let runs = topology.features.get(&feature.place);
    match draw {
        Draw::Edges(_, style, named) => {
            let uses = runs.into_iter().flatten().flatten();
            let uses = uses.filter(|used| named.contains(&used.edge));
            return edges(picture, frame, uses, style, topology, colours);
        }
        Draw::Line(_, style) => {
            if let Some(runs) = runs {
                let uses = runs.iter().flatten();
                return edges(picture, frame, uses, style, topology, colours);
            }
        }
        // Drawn by `stamp`, which needs the symbol.
        Draw::Symbol(..) => return false,
        Draw::Fill(..) => {}
    }
    let mut drawn = false;
    for piece in feature.pieces {
        match (draw, &piece.shape) {
            (Draw::Fill(_, token, transparency), Shape::Area(rings)) => {
                if let Some(&colour) = colours.0.get(token) {
                    let rings: Vec<_> = rings.iter().map(|ring| frame.line(ring)).collect();
                    picture.fill(&rings, colour, 1.0 - transparency);
                    drawn = true;
                }
            }
            (Draw::Line(_, style), Shape::Line(line)) => {
                drawn |= stroke(picture, frame, line, style, colours);
            }
            _ => {}
        }
    }
    drawn
}

fn place(draw: &Draw) -> Place {
    match draw {
        Draw::Fill(place, ..)
        | Draw::Line(place, _)
        | Draw::Edges(place, ..)
        | Draw::Symbol(place, _) => *place,
    }
}

pub(super) fn draw(
    features: &[Stored<'_>],
    topology: &Topology,
    frame: &Frame,
    portrayed: &Portrayed,
    catalogue: &Catalogue,
) -> Result<ChartPicture, ChartPictureError> {
    let colours = &catalogue.colours;
    let mut symbols = Symbols {
        directory: &catalogue.symbols,
        read: BTreeMap::new(),
    };
    let no_data = colours.0.get(NO_DATA).ok_or_else(|| {
        ChartPictureError::Catalogue("the palette has no colour for no data".to_owned())
    })?;
    let mut picture = Canvas::new(frame.width, frame.height, *no_data);

    let mut left_out = BTreeMap::<String, usize>::new();
    let mut draws = Vec::new();
    for (at, instructions) in portrayed.instructions.iter().enumerate() {
        let Some(instructions) = instructions else {
            continue;
        };
        let read = instructions::read(instructions);
        for (name, count) in read.left_out {
            *left_out.entry(name).or_default() += count;
        }
        draws.extend(read.draws.into_iter().map(|draw| (at, draw)));
    }
    // By plane, then by priority; at the same priority a line lies over a fill, and a symbol
    // over both.
    draws.sort_by_key(|(_, draw)| {
        let place = place(draw);
        let kind = match draw {
            Draw::Fill(..) => 0,
            Draw::Line(..) | Draw::Edges(..) => 1,
            Draw::Symbol(..) => 2,
        };
        (place.plane, place.priority, kind)
    });
    let mut drawn = vec![false; features.len()];
    for (at, draw) in &draws {
        let Some(feature) = features.get(*at) else {
            continue;
        };
        let done = if let Draw::Symbol(_, symbol) = draw {
            let Some(parts) = symbols.get(&symbol.name) else {
                *left_out.entry("PointInstruction".to_owned()).or_default() += 1;
                continue;
            };
            stamp(&mut picture, frame, feature, symbol, parts, colours)
        } else {
            draw_one(&mut picture, frame, feature, draw, topology, colours)
        };
        if done {
            drawn[*at] = true;
        } else if matches!(draw, Draw::Line(..))
            && !topology.features.contains_key(&feature.place)
            && feature
                .pieces
                .iter()
                .any(|piece| matches!(piece.shape, Shape::Area(_)))
        {
            *left_out.entry("AreaBoundary".to_owned()).or_default() += 1;
        }
    }

    let png = picture
        .png()
        .map_err(|why| ChartPictureError::Catalogue(why.to_string()))?;
    Ok(ChartPicture {
        png,
        width: frame.width,
        height: frame.height,
        features_drawn: drawn.iter().filter(|&&drawn| drawn).count(),
        rules_failed: portrayed.failed,
        left_out,
    })
}

#[cfg(test)]
mod tests;
