//! The picture: Web Mercator, north up, drawn on the CPU (ADR-0052).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use geodesy::Position;

use super::arrows::Currents;
use super::canvas::{At, Canvas};
use super::catalogue::{Catalogue, read_text};
use super::host::Portrayed;
use super::instructions::{self, Draw, Label, LineStyle, Place, Symbol};
use super::linestyles::{self, Style};
use super::patterns::{self, Pattern};
use super::placement::{self, Anchor};
use super::scales;
use super::symbols::{self, Part};
use super::thin;
use super::{Colours, Sheet};
use crate::model::Group;
use crate::pieces::{EdgeRef, Point, Shape, Topology};
use crate::query::Stored;
use engine_api::{
    Area, ChartPicture, ChartPictureError, DisplayCategory, MAX_PICTURE_PIXELS, MIN_PICTURE_PIXELS,
    PictureShape,
};

/// Metres in a degree of longitude at the equator.
const METRES_A_DEGREE: f64 = 111_319.49;

/// The pixels of a millimetre of the rules' widths, as on a screen of 96 pixels an inch.
pub(super) const PIXELS_A_MILLIMETRE: f64 = 96.0 / 25.4;
/// The token of the colour where nothing is charted.
const NO_DATA: &str = "NODTA";
/// The pattern over a coarser chart that fills in, enlarged (S-98 C-12.1.3).
const OVERSCALE: &str = "OVERSC01";
/// The line between data of very different scales, in millimetres and colour (S-98 C-12.1.4).
const BOUNDARY_WIDTH: f64 = 0.32;
const BOUNDARY_COLOUR: &str = "CHGRD";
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

    /// Where 0° east on the equator falls, which the lattices of patterns start at.
    pub(super) fn origin(&self) -> At {
        (-self.west * self.scale, self.top * self.scale)
    }

    /// The denominator of the scale at the middle of the picture, on a screen of 96 pixels an
    /// inch.
    pub(super) fn denominator(&self) -> f64 {
        let middle = self.top - f64::from(self.height) / 2.0 / self.scale;
        // The cosine of the latitude of a Mercator northing.
        let shrunk = middle.to_radians().cosh().recip();
        METRES_A_DEGREE * shrunk / self.scale * PIXELS_A_MILLIMETRE * 1000.0
    }

    /// The position of a pixel.
    pub(super) fn position(&self, at: At) -> Option<Position> {
        // A longitude past 180 degrees is brought round.
        let longitude = self.west + at.0 / self.scale;
        let north = self.top - at.1 / self.scale;
        let latitude = north.to_radians().sinh().atan().to_degrees();
        Position::from_degrees(latitude, longitude).ok()
    }

    /// How many pixels a metre on the ground is at a latitude.
    pub(super) fn pixels_a_metre(&self, latitude: f64) -> f64 {
        self.scale / (METRES_A_DEGREE * latitude.to_radians().cos().max(1e-3))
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
    stroke_pixels(picture, &frame.line(line), style, colours)
}

/// Strokes a line of pixels in a style. Says whether the palette has its colour.
fn stroke_pixels(picture: &mut Canvas, line: &[At], style: &LineStyle, colours: &Colours) -> bool {
    let Some(&colour) = colours.0.get(&style.colour) else {
        return false;
    };
    let pixels = |millimetres: f64| millimetres * PIXELS_A_MILLIMETRE;
    picture.stroke(
        line,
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

/// The files of one kind of the catalogue that have been read; none is one that it does not
/// have or that cannot be read.
pub(super) struct Files<T> {
    directory: PathBuf,
    extension: &'static str,
    reader: fn(&str) -> Result<T, String>,
    read: BTreeMap<String, Option<T>>,
}

impl<T> Files<T> {
    pub(super) fn new(
        directory: &Path,
        extension: &'static str,
        reader: fn(&str) -> Result<T, String>,
    ) -> Self {
        Self {
            directory: directory.to_owned(),
            extension,
            reader,
            read: BTreeMap::new(),
        }
    }

    pub(super) fn get(&mut self, name: &str) -> Option<&T> {
        let (directory, extension, reader) = (&self.directory, self.extension, self.reader);
        self.read
            .entry(name.to_owned())
            .or_insert_with(|| {
                // A name, and not a path to somewhere else.
                let named = name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
                let path = directory.join(format!("{name}.{extension}"));
                let text = named.then(|| read_text(&path));
                text.and_then(|text| reader(&text.ok()?).ok())
            })
            .as_ref()
    }
}

/// The lines of a feature that a style runs along: its edges that are to be drawn, joined where
/// one goes on from the last, or the lines of its pieces when the store has no edges for it.
pub(super) fn lines(feature: &Stored<'_>, topology: &Topology, named: &[u32]) -> Vec<Vec<Point>> {
    let Some(runs) = topology.features.get(&feature.place) else {
        let pieces = feature.pieces.iter().filter(|_| named.is_empty());
        return pieces
            .filter_map(|piece| match &piece.shape {
                Shape::Line(line) => Some(line.clone()),
                _ => None,
            })
            .collect();
    };
    let mut lines: Vec<Vec<Point>> = Vec::new();
    for run in runs {
        let mut open = false;
        for used in run {
            let wanted = !used.masked
                && !used.data_limit
                && (named.is_empty() || named.contains(&used.edge));
            let Some(edge) = topology.edges.get(&used.edge).filter(|_| wanted) else {
                open = false;
                continue;
            };
            let mut edge = edge.clone();
            if used.reversed {
                edge.reverse();
            }
            match lines.last_mut() {
                Some(line) if open && line.last() == edge.first() => {
                    line.extend(edge.into_iter().skip(1));
                }
                _ => lines.push(edge),
            }
            open = true;
        }
    }
    lines
}

/// Draws a line style along the lines of a feature. Says whether anything was drawn, and whether
/// the catalogue lacked a symbol of the style.
fn styled(
    picture: &mut Canvas,
    frame: &Frame,
    lines: &[Vec<Point>],
    style: &Style,
    symbols: &mut Files<Vec<Part>>,
    colours: &Colours,
) -> (bool, bool) {
    let (mut drawn, mut lacking) = (false, false);
    let Some(&colour) = colours.0.get(&style.colour) else {
        return (drawn, lacking);
    };
    for line in lines {
        let laid = linestyles::lay(&frame.line(line), style, PIXELS_A_MILLIMETRE);
        for dash in &laid.dashes {
            picture.stroke(dash, style.width * PIXELS_A_MILLIMETRE, None, colour);
            drawn = true;
        }
        for (name, anchor) in laid.symbols {
            let Some(parts) = symbols.get(name) else {
                lacking = true;
                continue;
            };
            // Its x axis lies along the line.
            let symbol = Symbol {
                name: name.to_owned(),
                at: None,
                offset: (0.0, 0.0),
                rotation: -90.0,
                along: true,
                scale: 1.0,
                place: 0.0,
            };
            drawn |= paint(picture, anchor, &symbol, parts, colours);
        }
    }
    (drawn, lacking)
}

/// Where on a feature its symbol goes.
/// The area of the box about rings; nothing for none.
pub(super) fn box_size(rings: &[Vec<At>]) -> f64 {
    let (mut low, mut high) = ((f64::MAX, f64::MAX), (f64::MIN, f64::MIN));
    for &(x, y) in rings.iter().flatten() {
        low = (low.0.min(x), low.1.min(y));
        high = (high.0.max(x), high.1.max(y));
    }
    (high.0 - low.0).max(0.0) * (high.1 - low.1).max(0.0)
}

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
            // The piece of which most is seen stands for the area, by the box of what is seen.
            Shape::Area(rings) => {
                let picture = (f64::from(frame.width), f64::from(frame.height));
                let rings: Vec<_> = rings
                    .iter()
                    .map(|ring| placement::visible(&frame.line(ring), picture))
                    .collect();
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
        drawn |= paint(picture, anchor, symbol, parts, colours);
    }
    drawn
}

/// The shapes of a symbol about the pivot, upright and at its size.
fn tile(parts: &[Part], colours: &Colours) -> Vec<PictureShape> {
    // A canvas wide enough that nothing of a symbol is cut.
    const MIDDLE: f64 = 8000.0;
    let mut canvas = Canvas::new(16_000, 16_000, [0; 3]);
    let upright = Symbol {
        name: String::new(),
        at: None,
        offset: (0.0, 0.0),
        rotation: 0.0,
        along: false,
        scale: 1.0,
        place: 0.5,
    };
    let anchor = Anchor {
        at: (MIDDLE, MIDDLE),
        heading: 0.0,
    };
    paint(&mut canvas, anchor, &upright, parts, colours);
    let back = |at: &mut At| {
        at.0 -= MIDDLE;
        at.1 -= MIDDLE;
    };
    let mut shapes = canvas.shapes;
    for shape in &mut shapes {
        match shape {
            PictureShape::Fill { rings, .. } => rings.iter_mut().flatten().for_each(back),
            PictureShape::Stroke { segments, .. } => {
                segments.iter_mut().flatten().for_each(back);
            }
            _ => {}
        }
    }
    shapes
}

/// How far a tile reaches from its place, in pixels.
fn reach(tile: &[PictureShape]) -> f64 {
    let far = |at: &At| at.0.abs().max(at.1.abs());
    tile.iter()
        .map(|shape| match shape {
            PictureShape::Fill { rings, .. } => rings.iter().flatten().map(far).fold(0.0, f64::max),
            PictureShape::Stroke {
                segments, width, ..
            } => segments.iter().flatten().map(far).fold(0.0, f64::max) + width / 2.0,
            _ => 0.0,
        })
        .fold(0.0, f64::max)
}

/// Repeats a pattern over the areas of a feature. Says whether there was an area in the
/// picture; none when the pattern cannot be drawn.
fn repeat(
    picture: &mut Canvas,
    frame: &Frame,
    feature: &Stored<'_>,
    name: &str,
    files: &mut Catalogued<'_>,
    colours: &Colours,
) -> Option<bool> {
    let pattern = files.patterns.get(name)?;
    let shapes = tile(files.symbols.get(&pattern.symbol)?, colours);
    // Up is up the picture, where y runs down.
    let pixels = |(x, y): At| (x * PIXELS_A_MILLIMETRE, -y * PIXELS_A_MILLIMETRE);
    let lattice = (pixels(pattern.v1), pixels(pattern.v2));
    let reach = reach(&shapes);
    let size = (f64::from(frame.width), f64::from(frame.height));
    let mut drawn = false;
    for piece in feature.pieces {
        let Shape::Area(rings) = &piece.shape else {
            continue;
        };
        let rings: Vec<_> = rings.iter().map(|ring| frame.line(ring)).collect();
        let (mut low, mut high) = ((f64::MAX, f64::MAX), (f64::MIN, f64::MIN));
        for &(x, y) in rings.iter().flatten() {
            low = (low.0.min(x), low.1.min(y));
            high = (high.0.max(x), high.1.max(y));
        }
        // The part of the box of the area that the picture shows, and the repeats that reach it.
        let low = (low.0.max(0.0) - reach, low.1.max(0.0) - reach);
        let high = (high.0.min(size.0) + reach, high.1.min(size.1) + reach);
        if low.0 > high.0 || low.1 > high.1 {
            continue;
        }
        let places = patterns::places(frame.origin(), lattice, (low, high), files.repeats)?;
        if places.is_empty() {
            continue;
        }
        files.repeats -= places.len();
        picture.pattern(&rings, shapes.clone(), places);
        drawn = true;
    }
    Some(drawn)
}

/// Writes a text wherever the feature has a place for it. Says whether it has one.
fn write(
    picture: &mut Canvas,
    frame: &Frame,
    feature: &Stored<'_>,
    label: &Label,
    colour: [u8; 3],
) -> bool {
    let places: Vec<At> = match &label.ray {
        Some(ray) => (feature.pieces.iter())
            .filter_map(|piece| match piece.shape {
                Shape::Point(at) => ray.line(frame, at).pop(),
                _ => None,
            })
            .collect(),
        None => {
            let middle = Symbol {
                name: String::new(),
                at: label.at,
                offset: (0.0, 0.0),
                rotation: 0.0,
                along: false,
                scale: 1.0,
                place: 0.5,
            };
            let anchors = anchors(frame, feature, &middle);
            anchors.into_iter().map(|anchor| anchor.at).collect()
        }
    };
    let (right, up) = label.offset;
    for &(x, y) in &places {
        picture.text(PictureShape::Text {
            at: (
                x + right * PIXELS_A_MILLIMETRE,
                y - up * PIXELS_A_MILLIMETRE,
            ),
            text: label.text.clone(),
            // A point is 1/72 of an inch.
            size: label.size * 96.0 / 72.0,
            colour,
            across: label.across,
            down: label.down,
            face: label.face,
            turn: label.turn,
        });
    }
    !places.is_empty()
}

/// Draws the parts of a symbol at an anchor.
pub(super) fn paint(
    picture: &mut Canvas,
    anchor: Anchor,
    symbol: &Symbol,
    parts: &[Part],
    colours: &Colours,
) -> bool {
    let mut drawn = false;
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
    drawn
}

/// What of the portrayal a request asks to see.
pub(super) struct Shown {
    /// The layers left out, a bit each.
    pub hidden: u16,
    /// The display category (SPEC-0321).
    pub category: DisplayCategory,
    /// The days the picture is of, each as year, month and day (SPEC-0297).
    pub on: Option<Vec<(u16, u8, u8)>>,
}

/// The files of the catalogue that drawing reads, and what is not to be drawn.
struct Catalogued<'a> {
    shown: Shown,
    /// The least display category of each viewing group of a display mode.
    categories: &'a BTreeMap<i32, DisplayCategory>,
    symbols: Files<Vec<Part>>,
    styles: Files<Style>,
    patterns: Files<Pattern>,
    /// How many more repeats of patterns the picture takes.
    repeats: usize,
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
        // Drawn by `stamp` and `styled`, which need the files of the catalogue.
        Draw::Symbol(..) | Draw::Styled(..) | Draw::Text(..) | Draw::Pattern(..) => {
            return false;
        }
        Draw::Augmented(_, style, figure) => {
            let mut drawn = false;
            for piece in feature.pieces {
                if let Shape::Point(at) = piece.shape {
                    for line in figure.iter().map(|one| one.line(frame, at)) {
                        drawn |= stroke_pixels(picture, &line, style, colours);
                    }
                }
            }
            return drawn;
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

pub(super) fn place(draw: &Draw) -> Place {
    match draw {
        Draw::Fill(place, ..)
        | Draw::Line(place, _)
        | Draw::Edges(place, ..)
        | Draw::Symbol(place, _)
        | Draw::Styled(place, ..)
        | Draw::Augmented(place, ..)
        | Draw::Text(place, _)
        | Draw::Pattern(place, _) => *place,
    }
}

pub(super) fn draw(
    sheets: &[Sheet<'_>],
    frame: &Frame,
    portrayed: &[Portrayed],
    catalogue: &Catalogue,
    currents: Option<Currents>,
    shown: Shown,
) -> Result<ChartPicture, ChartPictureError> {
    let colours = &catalogue.colours;
    let mut files = Catalogued {
        shown,
        categories: &catalogue.categories,
        symbols: Files::new(&catalogue.symbols, "svg", symbols::read),
        styles: Files::new(&catalogue.line_styles, "xml", linestyles::read),
        patterns: Files::new(&catalogue.area_fills, "xml", patterns::read),
        repeats: patterns::MOST_REPEATS,
    };
    let no_data = *colours.0.get(NO_DATA).ok_or_else(|| {
        ChartPictureError::Catalogue("the palette has no colour for no data".to_owned())
    })?;
    let mut picture = Canvas::new(frame.width, frame.height, no_data);

    let mut left_out = BTreeMap::<String, usize>::new();
    let (mut features_drawn, mut rules_failed) = (0, 0);
    let display = frame.denominator();
    let finest = scales::finest_in(frame, sheets);
    for (at, (sheet, portrayed)) in sheets.iter().zip(portrayed).enumerate() {
        // Nothing of a less detailed cell is left where this one covers.
        if at > 0 {
            clear(&mut picture, frame, sheet.features, no_data);
        }
        let bounded = at > 0
            && sheets
                .iter()
                .take(at)
                .any(|under| scales::great_jump(frame, under, sheet));
        features_drawn += draw_sheet(
            &mut picture,
            frame,
            sheet,
            portrayed,
            &mut files,
            colours,
            &mut left_out,
        );
        if bounded {
            bound(&mut picture, frame, sheet, colours);
        }
        if scales::fills_in(sheet.scale, finest, display) {
            for feature in scales::coverage(sheet.features) {
                if repeat(&mut picture, frame, feature, OVERSCALE, &mut files, colours).is_none() {
                    *left_out.entry("AreaFillReference".to_owned()).or_default() += 1;
                }
            }
        }
        rules_failed += portrayed.failed;
    }

    let arrows = match &currents {
        Some(currents) => currents.draw(&mut picture)?,
        None => 0,
    };

    Ok(ChartPicture {
        background: picture.background,
        shapes: picture.shapes,
        width: frame.width,
        height: frame.height,
        features_drawn,
        rules_failed,
        overscale: scales::enlarged(frame, sheets),
        other_day: false,
        arrows,
        issued: Vec::new(),
        left_out,
    })
}

/// Clears the places that a cell says it covers.
fn clear(picture: &mut Canvas, frame: &Frame, features: &[Stored<'_>], colour: [u8; 3]) {
    let covered = scales::coverage(features);
    for piece in covered.flat_map(|feature| feature.pieces) {
        if let Shape::Area(rings) = &piece.shape {
            let rings: Vec<_> = rings.iter().map(|ring| frame.line(ring)).collect();
            picture.fill(&rings, colour, 1.0);
        }
    }
}

/// Draws the line around what a cell covers (S-98 C-12.1.4). The outline follows the edges where
/// the store has them: the pieces of an area have the cuts between them.
fn bound(picture: &mut Canvas, frame: &Frame, sheet: &Sheet<'_>, colours: &Colours) {
    let style = LineStyle {
        dash: None,
        width: BOUNDARY_WIDTH,
        colour: BOUNDARY_COLOUR.to_owned(),
    };
    for feature in scales::coverage(sheet.features) {
        if let Some(runs) = sheet.topology.features.get(&feature.place) {
            for used in runs.iter().flatten() {
                if let Some(line) = sheet.topology.edges.get(&used.edge) {
                    stroke(picture, frame, line, &style, colours);
                }
            }
            continue;
        }
        for piece in feature.pieces {
            let Shape::Area(rings) = &piece.shape else {
                continue;
            };
            for ring in rings {
                let closed: Vec<_> = ring.iter().chain(ring.first()).copied().collect();
                stroke(picture, frame, &closed, &style, colours);
            }
        }
    }
}

/// Draws one cell, and says how many of its features have something in the picture.
fn draw_sheet(
    picture: &mut Canvas,
    frame: &Frame,
    sheet: &Sheet<'_>,
    portrayed: &Portrayed,
    files: &mut Catalogued<'_>,
    colours: &Colours,
    left_out: &mut BTreeMap<String, usize>,
) -> usize {
    let (features, topology) = (sheet.features, sheet.topology);
    let scale = frame.denominator();
    let mut draws = Vec::new();
    for (at, instructions) in portrayed.instructions.iter().enumerate() {
        let Some(instructions) = instructions else {
            continue;
        };
        let read = instructions::read(instructions);
        let on_a_day = |days: &[(u16, u8, u8)]| {
            let mut days = days.iter();
            days.any(|&(year, month, day)| read.in_date(year, month, day))
        };
        if !read.dates.is_empty()
            && files
                .shown
                .on
                .as_deref()
                .is_some_and(|days| !on_a_day(days))
        {
            *left_out.entry("Date".to_owned()).or_default() += 1;
            continue;
        }
        let kept = features
            .get(at)
            .is_some_and(|feature| matches!(feature.class.group(), Group::Mark | Group::Danger));
        if !kept && read.scale_minimum.is_some_and(|minimum| scale > minimum) {
            *left_out.entry("ScaleMinimum".to_owned()).or_default() += 1;
            continue;
        }
        for (name, count) in read.left_out {
            *left_out.entry(name).or_default() += count;
        }
        let mut beyond = false;
        for draw in read.draws {
            let place = place(&draw);
            if place.layers & files.shown.hidden != 0 {
                continue;
            }
            let beyond_category = place.groups.iter().any(|group| {
                let least = files.categories.get(group);
                least.is_some_and(|&least| least > files.shown.category)
            });
            if beyond_category {
                beyond = true;
            } else {
                draws.push((at, draw));
            }
        }
        if beyond {
            *left_out.entry("DisplayCategory".to_owned()).or_default() += 1;
        }
    }
    let crowded = thin::crowded(frame, features, &draws);
    if !crowded.is_empty() {
        *left_out.entry("SoundingOverlap".to_owned()).or_default() += crowded.len();
        draws.retain(|(_, draw)| thin::figure(draw).is_none_or(|at| !crowded.contains(&at)));
    }
    // By plane, then by priority; at the same priority a line lies over a fill, and a symbol
    // over both.
    draws.sort_by_key(|(_, draw)| {
        let place = place(draw);
        let kind = match draw {
            Draw::Fill(..) => 0,
            Draw::Pattern(..) => 1,
            Draw::Line(..) | Draw::Edges(..) | Draw::Styled(..) | Draw::Augmented(..) => 2,
            Draw::Symbol(..) => 3,
            Draw::Text(..) => 4,
        };
        (place.plane, place.priority, kind)
    });
    let mut drawn = vec![false; features.len()];
    for (at, draw) in &draws {
        let Some(feature) = features.get(*at) else {
            continue;
        };
        let done = match draw {
            Draw::Symbol(_, symbol) => {
                let Some(parts) = files.symbols.get(&symbol.name) else {
                    *left_out.entry("PointInstruction".to_owned()).or_default() += 1;
                    continue;
                };
                stamp(picture, frame, feature, symbol, parts, colours)
            }
            Draw::Pattern(_, name) => {
                let Some(done) = repeat(picture, frame, feature, name, files, colours) else {
                    *left_out.entry("AreaFillReference".to_owned()).or_default() += 1;
                    continue;
                };
                done
            }
            Draw::Text(_, label) => {
                let Some(&colour) = colours.0.get(&label.colour) else {
                    *left_out.entry("TextInstruction".to_owned()).or_default() += 1;
                    continue;
                };
                write(picture, frame, feature, label, colour)
            }
            Draw::Styled(_, name, named) => {
                let along = lines(feature, topology, named);
                let done = files.styles.get(name).map(|style| {
                    styled(picture, frame, &along, style, &mut files.symbols, colours)
                });
                if done.is_none_or(|(_, lacking)| lacking) {
                    *left_out.entry("LineInstruction".to_owned()).or_default() += 1;
                }
                done.is_some_and(|(drawn, _)| drawn)
            }
            _ => draw_one(picture, frame, feature, draw, topology, colours),
        };
        if done {
            drawn[*at] = true;
        } else if matches!(draw, Draw::Line(..) | Draw::Styled(..))
            && !topology.features.contains_key(&feature.place)
            && feature
                .pieces
                .iter()
                .any(|piece| matches!(piece.shape, Shape::Area(_)))
        {
            *left_out.entry("AreaBoundary".to_owned()).or_default() += 1;
        }
    }

    drawn.iter().filter(|&&drawn| drawn).count()
}

#[cfg(test)]
mod tests;
