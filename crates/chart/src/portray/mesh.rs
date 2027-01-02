//! The tiles of a cell with the fills and lines of the rules, for a renderer to keep (SPEC-0323).

use std::collections::{BTreeMap, BTreeSet, HashMap};

use engine_api::{
    ChartMesh, ChartMeshCorner, ChartMeshLevel, ChartMeshLine, ChartMeshPattern, ChartMeshShape,
    ChartMeshStamp, ChartMeshSymbol, ChartMeshText, ChartPictureError, ChartPictureRequest,
    MOST_PATTERNS, TILE_UNITS,
};

use super::Sheet;
use super::catalogue::Catalogue;
use super::instructions::{self, Draw, Label, LineStyle, Place, Symbol};
use super::linestyles;
use super::patterns;
use super::picture::{Files, PIXELS_A_MILLIMETRE, place as placed};
use super::symbols::{self, Part};
use crate::model::{Class, Group};
use crate::tiles::{Address, Tile};

/// The token of the colour where nothing is charted.
const NO_DATA: &str = "NODTA";
/// The most colours of a mesh, which a renderer holds as shader inputs.
const MOST_COLOURS: usize = 256;

mod lines;
mod stamps;

/// The order of a drawing: by plane, then by priority, then by kind.
type Key = (u8, i32, u8);

/// The kinds of drawing of one priority, each over those before it: fills, patterns, lines,
/// symbols and texts.
const PATTERN: u8 = 1;
const LINE: u8 = 2;
const SYMBOL: u8 = 3;
const TEXT: u8 = 4;

fn key(place: Place, line: bool) -> Key {
    (
        place.plane as u8,
        place.priority,
        if line { LINE } else { 0 },
    )
}

struct Fill {
    key: Key,
    token: String,
    cover: f64,
    from_pixels: f32,
}

/// The fills of each feature, by its place, and the lines of each edge.
#[derive(Default)]
struct Styles {
    fills: HashMap<u32, Vec<Fill>>,
    edges: HashMap<u32, Vec<(Key, LineStyle, f32)>>,
    /// The symbols that are stamped, each at its scale, and their stamps.
    symbols: Vec<stamps::Drawing>,
    stamps: Vec<(Key, stamps::Stamp)>,
    /// The patterns, and those of each feature, by its place.
    patterns: Vec<ChartMeshPattern>,
    /// The legs whose length is on the ground, and the edges that a line style runs along.
    rays: Vec<lines::Ray>,
    styled: Vec<lines::Styled>,
    patterned: HashMap<u32, Vec<(Key, u16, f32)>>,
}

/// The colours in the order they are first asked for.
struct Table<'a> {
    palette: &'a BTreeMap<String, [u8; 3]>,
    colours: Vec<[u8; 4]>,
    places: HashMap<(String, u8), u16>,
}

impl Table<'_> {
    fn place(&mut self, token: &str, cover: f64) -> Option<u16> {
        let cover = (cover.clamp(0.0, 1.0) * 255.0).round() as u8;
        if let Some(&place) = self.places.get(&(token.to_owned(), cover)) {
            return Some(place);
        }
        let &[r, g, b] = self.palette.get(token)?;
        if self.colours.len() >= MOST_COLOURS {
            return None;
        }
        let place = u16::try_from(self.colours.len()).ok()?;
        self.colours.push([r, g, b, cover]);
        self.places.insert((token.to_owned(), cover), place);
        Some(place)
    }
}

/// The cell of `sheet`, whose tiles are `tiles`, filled and lined as the rules say with the
/// settings of `request`; `at` is the time that dated features are judged by.
///
/// # Errors
///
/// The catalogue cannot be read, or the rules cannot run.
pub fn mesh_cell(
    sheet: &Sheet<'_>,
    tiles: &BTreeMap<Address, Tile>,
    request: &ChartPictureRequest,
    at: Option<i64>,
) -> Result<ChartMesh, ChartPictureError> {
    let catalogue = Catalogue::open(&request.catalogue, request.palette)
        .map_err(ChartPictureError::Catalogue)?;
    let portrayed = super::host::portray(sheet.features, sheet.topology, &catalogue, request)?;
    let days = at.and_then(|from| super::days(request, from));
    let hidden = request
        .hidden
        .iter()
        .fold(0, |all, &layer| all | instructions::bit(layer));

    let mut left_out = BTreeMap::<String, usize>::new();
    let mut count = |name: &str, by: usize| *left_out.entry(name.to_owned()).or_default() += by;
    let mut styles = Styles::default();
    let directory = request.catalogue.join("Symbols");
    let mut files = Files::new(&directory, "svg", symbols::read);
    let mut known = stamps::Known::default();
    let lattices = request.catalogue.join("AreaFills");
    let mut lattices = Files::new(&lattices, "xml", patterns::read);
    let mut placed_patterns = stamps::Patterns::default();
    let line_styles = request.catalogue.join("LineStyles");
    let mut line_styles = Files::new(&line_styles, "xml", linestyles::read);
    let shrunk = shrunk(tiles);
    for (feature, said) in sheet.features.iter().zip(&portrayed.instructions) {
        let Some(said) = said else {
            continue;
        };
        let read = instructions::read(said);
        let there = |days: &[(u16, u8, u8)]| days.iter().any(|&(y, m, d)| read.in_date(y, m, d));
        if !read.dates.is_empty() && days.as_deref().is_some_and(|days| !there(days)) {
            count("Date", 1);
            continue;
        }
        for (name, &by) in &read.left_out {
            count(name, by);
        }
        let Ok(place) = u32::try_from(feature.place) else {
            continue;
        };
        let from_pixels = from_pixels(feature.class, read.scale_minimum, shrunk);
        // The edges of the feature that are drawn: not those masked or on the limit of the data.
        let own = || {
            let runs = sheet.topology.features.get(&feature.place);
            runs.into_iter()
                .flatten()
                .flatten()
                .filter(|used| !used.masked && !used.data_limit)
                .map(|used| used.edge)
                .collect::<BTreeSet<u32>>()
        };
        let mut beyond = false;
        for draw in read.draws {
            let shown = placed(&draw);
            if shown.layers & hidden != 0 {
                continue;
            }
            let least = shown
                .groups
                .iter()
                .filter_map(|g| catalogue.categories.get(g));
            if least.into_iter().any(|&least| least > request.category) {
                beyond = true;
                continue;
            }
            match draw {
                Draw::Fill(at, token, transparency) => {
                    styles.fills.entry(place).or_default().push(Fill {
                        key: key(at, false),
                        token,
                        cover: 1.0 - transparency,
                        from_pixels,
                    });
                }
                Draw::Line(at, style) => {
                    for edge in own() {
                        let lines = styles.edges.entry(edge).or_default();
                        lines.push((key(at, true), style.clone(), from_pixels));
                    }
                }
                Draw::Edges(at, style, named) => {
                    let own = own();
                    for edge in named.into_iter().filter(|edge| own.contains(edge)) {
                        let lines = styles.edges.entry(edge).or_default();
                        lines.push((key(at, true), style.clone(), from_pixels));
                    }
                }
                Draw::Symbol(at, symbol) => {
                    let Some(shown) = known.place(&symbol, &mut files, &mut styles.symbols) else {
                        count("PointInstruction", 1);
                        continue;
                    };
                    let key = (at.plane as u8, at.priority, SYMBOL);
                    let stamps = stamps::stamps(feature.pieces, &symbol, shown);
                    let stamps = stamps.map(|stamp| stamp.from(from_pixels));
                    styles.stamps.extend(stamps.map(|stamp| (key, stamp)));
                }
                Draw::Text(at, label) => {
                    // A text at the end of a leg goes where the leg ends, when that is on
                    // the screen.
                    let end = label.ray.map(|ray| lines::end(&ray));
                    let shown = (end != Some(None))
                        .then(|| known.text(&label, &mut styles.symbols))
                        .flatten();
                    let Some(shown) = shown else {
                        count("TextInstruction", 1);
                        continue;
                    };
                    let middle = Symbol {
                        name: String::new(),
                        at: label.at,
                        // From the light to the end of the leg, and on from there.
                        offset: {
                            let (right, up) = end.flatten().unwrap_or_default();
                            (label.offset.0 + right, label.offset.1 + up)
                        },
                        rotation: label.turn,
                        along: false,
                        scale: 1.0,
                        place: 0.5,
                    };
                    let key = (at.plane as u8, at.priority, TEXT);
                    let stamps = stamps::stamps(feature.pieces, &middle, shown);
                    let stamps = stamps.map(|stamp| stamp.from(from_pixels));
                    styles.stamps.extend(stamps.map(|stamp| (key, stamp)));
                }
                Draw::Pattern(at, name) => {
                    let shown = placed_patterns.place(
                        &name,
                        &mut lattices,
                        &mut known,
                        &mut files,
                        &mut styles,
                    );
                    let Some(shown) = shown else {
                        count("AreaFillReference", 1);
                        continue;
                    };
                    let key = (at.plane as u8, at.priority, PATTERN);
                    styles
                        .patterned
                        .entry(place)
                        .or_default()
                        .push((key, shown, from_pixels));
                }
                Draw::Styled(at, name, named) => {
                    let Some(style) = line_styles.get(&name) else {
                        count("LineInstruction", 1);
                        continue;
                    };
                    let along = super::picture::lines(feature, sheet.topology, &named);
                    let key = key(at, true);
                    let styled = lines::styled(
                        key,
                        style,
                        &along,
                        from_pixels,
                        &mut known,
                        &mut files,
                        &mut styles.symbols,
                    );
                    let (styled, lacking) = styled;
                    if lacking {
                        count("LineInstruction", 1);
                    }
                    styles.styled.push(styled);
                }
                Draw::Augmented(at, style, figure) => {
                    let key = key(at, true);
                    lines::augmented(feature, key, &style, &figure, from_pixels, &mut styles);
                }
            }
        }
        if beyond {
            count("DisplayCategory", 1);
        }
    }
    let background = *catalogue.colours.0.get(NO_DATA).ok_or_else(|| {
        ChartPictureError::Catalogue("the palette has no colour for no data".to_owned())
    })?;
    let mut mesh = built(tiles, &styles, &catalogue.colours.0);
    mesh.background = background;
    mesh.left_out = left_out;
    Ok(mesh)
}

/// The cosine of the latitude at the middle of the tiles: how much shorter a degree of
/// longitude is there than at the equator.
fn shrunk(tiles: &BTreeMap<Address, Tile>) -> f64 {
    let middle = |at: &Address| (f64::from(at.y) + 0.5) / f64::from(1_u32 << at.zoom.min(30));
    let sum: f64 = tiles.keys().map(middle).sum();
    let y = sum / tiles.len().max(1) as f64;
    (std::f64::consts::PI * (1.0 - 2.0 * y)).cosh().recip()
}

/// The pixels across the world of the view at a scale, whose denominator this is, on a screen of
/// 96 pixels an inch; zero for none.
fn from_pixels(class: Class, minimum: Option<f64>, shrunk: f64) -> f32 {
    const EQUATOR: f64 = 111_319.49 * 360.0;
    // A view at the minimum itself shows the feature, whatever the rounding.
    // Marks and dangers are never left out by scale.
    let kept = matches!(class.group(), Group::Mark | Group::Danger);
    minimum.filter(|_| !kept).map_or(0.0, |denominator| {
        (EQUATOR * shrunk * PIXELS_A_MILLIMETRE * 1000.0 / denominator * 0.999) as f32
    })
}

/// The geometry of the tiles with the styles.
fn built(
    tiles: &BTreeMap<Address, Tile>,
    styles: &Styles,
    palette: &BTreeMap<String, [u8; 3]>,
) -> ChartMesh {
    // Every order that is used, to number them.
    let keys: BTreeSet<Key> = styles
        .fills
        .values()
        .flatten()
        .map(|fill| fill.key)
        .chain(styles.edges.values().flatten().map(|line| line.0))
        .chain(styles.stamps.iter().map(|stamp| stamp.0))
        .chain(styles.patterned.values().flatten().map(|one| one.0))
        .chain(styles.rays.iter().map(|one| one.key))
        .chain(styles.styled.iter().map(|one| one.key))
        .collect();
    let ranks: HashMap<Key, u16> = keys.into_iter().zip(0..=u16::MAX).collect();
    let mut table = Table {
        palette,
        colours: Vec::new(),
        places: HashMap::new(),
    };
    let mut mesh = ChartMesh::default();
    let mut zooms: Vec<u8> = tiles.keys().map(|at| at.zoom).collect();
    zooms.dedup();
    let mut bounds: Option<[f64; 4]> = None;
    for &zoom in zooms.iter().rev() {
        let side = 1_i64 << zoom;
        let here = || tiles.iter().filter(move |(at, _)| at.zoom == zoom);
        // A cell across 180° has columns at both ends: those at the low end go past the high one.
        let columns = here().map(|(at, _)| i64::from(at.x));
        let across = columns.clone().max().unwrap_or(0) - columns.min().unwrap_or(0) > side / 2;
        let column = |x: u32| {
            let x = i64::from(x);
            if across && x < side / 2 { x + side } else { x }
        };
        let west = here().map(|(at, _)| column(at.x)).min().unwrap_or(0);
        let north = here().map(|(at, _)| i64::from(at.y)).min().unwrap_or(0);
        let mut level = ChartMeshLevel {
            zoom,
            origin: [west as f64 / side as f64, north as f64 / side as f64],
            ..ChartMeshLevel::default()
        };
        let unit = 1.0 / (side as f64 * TILE_UNITS);
        // The areas, each with its order, to draw them by it.
        let mut areas: Vec<(u16, bool, Vec<u32>)> = Vec::new();
        let mut patterned: Vec<(u16, Vec<ChartMeshCorner>)> = Vec::new();
        for (address, tile) in here() {
            let shift = [
                (column(address.x) - west) as f64 * TILE_UNITS,
                (i64::from(address.y) - north) as f64 * TILE_UNITS,
            ];
            let on = |[x, y]: [i16; 2]| {
                [
                    (shift[0] + f64::from(x)) as f32,
                    (shift[1] + f64::from(y)) as f32,
                ]
            };
            let mut reach = |at: [f32; 2]| {
                let x = level.origin[0] + f64::from(at[0]) * unit;
                let y = level.origin[1] + f64::from(at[1]) * unit;
                let [w, n, e, s] = bounds.unwrap_or([x, y, x, y]);
                bounds = Some([w.min(x), n.min(y), e.max(x), s.max(y)]);
            };
            for area in &tile.areas {
                for fill in styles.fills.get(&area.feature).into_iter().flatten() {
                    let (Some(&rank), Some(colour)) =
                        (ranks.get(&fill.key), table.place(&fill.token, fill.cover))
                    else {
                        continue;
                    };
                    let Ok(first) = u32::try_from(level.corners.len()) else {
                        continue;
                    };
                    level.corners.extend(area.corners.iter().map(|&corner| {
                        let at = on(corner);
                        reach(at);
                        ChartMeshCorner {
                            at,
                            colour,
                            rank,
                            from_pixels: fill.from_pixels,
                        }
                    }));
                    let triangles = area.triangles.iter().map(|&i| first + i).collect();
                    areas.push((rank, fill.cover >= 1.0, triangles));
                }
                for (key, pattern, from_pixels) in
                    styles.patterned.get(&area.feature).into_iter().flatten()
                {
                    let Some(&rank) = ranks.get(key) else {
                        continue;
                    };
                    let corners = area.triangles.iter().filter_map(|&i| {
                        let at = on(*area.corners.get(i as usize)?);
                        reach(at);
                        Some(ChartMeshCorner {
                            at,
                            colour: *pattern,
                            rank,
                            from_pixels: *from_pixels,
                        })
                    });
                    patterned.push((rank, corners.collect()));
                }
            }
            for line in &tile.lines {
                for (key, style, from_pixels) in styles.edges.get(&line.edge).into_iter().flatten()
                {
                    let (Some(&rank), Some(colour)) =
                        (ranks.get(key), table.place(&style.colour, 1.0))
                    else {
                        continue;
                    };
                    let pixels = |millimetres: f64| (millimetres * PIXELS_A_MILLIMETRE) as f32;
                    let dash = style
                        .dash
                        .map_or([0.0; 2], |(dash, whole)| [pixels(dash), pixels(whole)]);
                    let mut along = line.along;
                    for pair in line.places.windows(2) {
                        let (from, to) = (on(pair[0]), on(pair[1]));
                        reach(from);
                        reach(to);
                        level.lines.push(ChartMeshLine {
                            from,
                            to,
                            along,
                            width: pixels(style.width),
                            dash,
                            colour,
                            rank,
                            from_pixels: *from_pixels,
                        });
                        along += (to[0] - from[0]).hypot(to[1] - from[1]);
                    }
                }
            }
        }
        areas.sort_by_key(|area| area.0);
        for (_, opaque, triangles) in areas {
            if opaque {
                level.opaque.extend(triangles);
            } else {
                level.translucent.extend(triangles);
            }
        }
        level.lines.sort_by_key(|line| line.rank);
        patterned.sort_by_key(|one| one.0);
        level.patterned = patterned.into_iter().flat_map(|one| one.1).collect();
        mesh.levels.push(level);
    }
    mesh.bounds = bounds.unwrap_or_default();
    stamps::build(&mut mesh, styles, &ranks, &mut table);
    lines::build(&mut mesh, styles, &ranks, &mut table);
    mesh.colours = table.colours;
    mesh
}

#[cfg(test)]
mod tests;
