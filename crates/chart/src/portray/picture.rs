//! The picture: Web Mercator, north up, drawn on the CPU (ADR-0052).

use std::collections::BTreeMap;

use super::Colours;
use super::canvas::{At, Canvas};
use super::host::Portrayed;
use super::instructions::{self, Draw, LineStyle, Place};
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
        Draw::Fill(place, ..) | Draw::Line(place, _) | Draw::Edges(place, ..) => *place,
    }
}

pub(super) fn draw(
    features: &[Stored<'_>],
    topology: &Topology,
    frame: &Frame,
    portrayed: &Portrayed,
    colours: &Colours,
) -> Result<ChartPicture, ChartPictureError> {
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
    // By plane, then by priority; a line lies over a fill of the same priority.
    draws.sort_by_key(|(_, draw)| {
        let place = place(draw);
        (place.plane, place.priority, !matches!(draw, Draw::Fill(..)))
    });
    let mut drawn = vec![false; features.len()];
    for (at, draw) in &draws {
        let Some(feature) = features.get(*at) else {
            continue;
        };
        if draw_one(&mut picture, frame, feature, draw, topology, colours) {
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
