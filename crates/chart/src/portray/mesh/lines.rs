//! The lines of a mesh that are not plain edges (SPEC-0354): the legs and arcs of lights, and the
//! line styles of the catalogue.

use std::collections::HashMap;

use super::stamps::{Drawing, Known, Stamp, on_mesh, run};
use super::*;
use crate::pieces::{Point, Shape};
use crate::portray::augmented::{Augmented, Length};
use crate::portray::canvas::{At, Canvas};
use crate::portray::instructions::Symbol;
use crate::portray::linestyles::Style;
use crate::query::Stored;

/// The metres around the equator.
const EQUATOR: f64 = 111_319.49 * 360.0;
/// A level's line styles are laid at this size of its tiles: between the 1 and 4 times it is
/// shown at.
const LAID_AT: f64 = 2.0;

/// A leg whose length is on the ground, between two places on the world.
pub(super) struct Ray {
    pub key: Key,
    style: LineStyle,
    ends: [At; 2],
    from_pixels: f32,
}

/// An edge or more that a line style runs along, on the world.
pub(super) struct Styled {
    pub key: Key,
    style: Style,
    lines: Vec<Vec<At>>,
    from_pixels: f32,
    /// The place of each symbol of the style that the catalogue has.
    symbols: HashMap<String, u32>,
}

/// Millimetres from the light to the end of a leg, right and up; none for one whose length is on
/// the ground, and for an arc.
pub(super) fn end(ray: &Augmented) -> Option<(f64, f64)> {
    match *ray {
        Augmented::Ray {
            bearing,
            length: Length::Millimetres(long),
        } => {
            let (sin, cos) = bearing.to_radians().sin_cos();
            Some((long * sin, long * cos))
        }
        _ => None,
    }
}

/// The runs of a line about a pivot, in millimetres with y down, cut into its dashes.
fn dashed(line: &[At], dash: Option<(f64, f64)>, width: f64) -> Vec<Vec<At>> {
    // A canvas wide enough that nothing is cut.
    const MIDDLE: f64 = 30_000.0;
    let pixels = |millimetres: f64| millimetres * PIXELS_A_MILLIMETRE;
    let line: Vec<At> = line
        .iter()
        .map(|&(x, y)| (MIDDLE + pixels(x), MIDDLE + pixels(y)))
        .collect();
    let mut canvas = Canvas::new(60_000, 60_000, [0; 3]);
    let dash = dash.map(|(on, every)| (pixels(on), pixels(every)));
    canvas.stroke(&line, pixels(width), dash, [0; 3]);
    let back = |at: At| {
        let millimetres = |pixels: f64| (pixels - MIDDLE) / PIXELS_A_MILLIMETRE;
        (millimetres(at.0), millimetres(at.1))
    };
    canvas
        .shapes
        .iter()
        .flat_map(|shape| match shape {
            engine_api::PictureShape::Stroke { segments, .. } => segments.as_slice(),
            _ => &[],
        })
        .map(|&[from, to]| vec![back(from), back(to)])
        .collect()
}

/// The millimetres of a leg or an arc about its light, y down.
fn figure_of(one: &Augmented) -> Vec<At> {
    match *one {
        Augmented::Ray { .. } => {
            end(one).map_or_else(Vec::new, |(right, up)| vec![(0.0, 0.0), (right, -up)])
        }
        Augmented::Arc {
            centre,
            radius,
            start,
            sweep,
        } => {
            // A piece for every 3 degrees.
            let pieces = (sweep.abs() / 3.0).ceil().max(1.0) as u32;
            (0..=pieces)
                .map(|piece| {
                    let bearing = start + sweep * f64::from(piece) / f64::from(pieces);
                    let (sin, cos) = bearing.to_radians().sin_cos();
                    (centre.0 + radius * sin, -centre.1 - radius * cos)
                })
                .collect()
        }
    }
}

/// The legs and arcs of one instruction about the points of a feature.
pub(super) fn augmented(
    feature: &Stored<'_>,
    key: Key,
    style: &LineStyle,
    figure: &[Augmented],
    from_pixels: f32,
    styles: &mut Styles,
) {
    let runs: Vec<Vec<At>> = figure
        .iter()
        .flat_map(|one| dashed(&figure_of(one), style.dash, style.width))
        .collect();
    let points: Vec<Point> = feature
        .pieces
        .iter()
        .filter_map(|piece| match piece.shape {
            Shape::Point(at) => Some(at),
            _ => None,
        })
        .collect();
    if let Ok(symbol) = u32::try_from(styles.symbols.len())
        && !runs.is_empty()
    {
        let drawing = Drawing::Strokes(runs, style.width, style.colour.clone());
        styles.symbols.push(drawing);
        styles.stamps.extend(points.iter().map(|&point| {
            let stamp = Stamp {
                at: run(&[point])[0],
                offset: [0.0; 2],
                turn: 0.0,
                symbol,
                from_pixels,
            };
            (key, stamp)
        }));
    }
    for one in figure {
        let Augmented::Ray {
            bearing,
            length: Length::Metres(long),
        } = *one
        else {
            continue;
        };
        for &point in &points {
            let from = run(&[point])[0];
            // Web Mercator keeps bearings, and stretches lengths by the latitude.
            let latitude = point.degrees().1.to_radians();
            let length = long / (EQUATOR * latitude.cos().max(1e-3));
            let (sin, cos) = bearing.to_radians().sin_cos();
            let to = (from.0 + length * sin, from.1 - length * cos);
            styles.rays.push(Ray {
                key,
                style: style.clone(),
                ends: [from, to],
                from_pixels,
            });
        }
    }
}

/// One instruction of a line style, and whether the catalogue lacks a symbol of the style.
pub(super) fn styled(
    key: Key,
    style: &Style,
    along: &[Vec<Point>],
    from_pixels: f32,
    known: &mut Known,
    files: &mut Files<Vec<Part>>,
    symbols: &mut Vec<Drawing>,
) -> (Styled, bool) {
    let mut placed = HashMap::new();
    let mut lacking = false;
    for (name, _) in &style.symbols {
        let symbol = Symbol {
            name: name.clone(),
            at: None,
            offset: (0.0, 0.0),
            rotation: 0.0,
            along: true,
            scale: 1.0,
            place: 0.0,
        };
        match known.place(&symbol, files, symbols) {
            Some(place) => {
                placed.insert(name.clone(), place);
            }
            None => lacking = true,
        }
    }
    let styled = Styled {
        key,
        style: style.clone(),
        lines: along.iter().map(|line| run(line)).collect(),
        from_pixels,
        symbols: placed,
    };
    (styled, lacking)
}

/// A solid segment of a level, whose units are so many to the world from its origin.
fn segment(
    level: &ChartMeshLevel,
    [from, to]: [At; 2],
    (width, dash): (f64, Option<(f64, f64)>),
    (colour, rank, from_pixels): (u16, u16, f32),
) -> ChartMeshLine {
    let units = f64::from(1_u32 << level.zoom.min(30)) * TILE_UNITS;
    let on = |(x, y): At| {
        let east = x - level.origin[0];
        let east = east - east.round();
        [
            (east * units) as f32,
            ((y - level.origin[1]) * units) as f32,
        ]
    };
    let pixels = |millimetres: f64| (millimetres * PIXELS_A_MILLIMETRE) as f32;
    ChartMeshLine {
        from: on(from),
        to: on(to),
        along: 0.0,
        width: pixels(width),
        dash: dash.map_or([0.0; 2], |(dash, whole)| [pixels(dash), pixels(whole)]),
        colour,
        rank,
        from_pixels,
    }
}

/// Puts the legs on the ground and the line styles in the levels of the mesh, whose bounds and
/// origins are set.
pub(super) fn build(
    mesh: &mut ChartMesh,
    styles: &Styles,
    ranks: &HashMap<Key, u16>,
    table: &mut Table<'_>,
) {
    let mut levels = std::mem::take(&mut mesh.levels);
    for level in &mut levels {
        for ray in &styles.rays {
            let (Some(&rank), Some(colour)) =
                (ranks.get(&ray.key), table.place(&ray.style.colour, 1.0))
            else {
                continue;
            };
            let look = (colour, rank, ray.from_pixels);
            let line = segment(level, ray.ends, (ray.style.width, ray.style.dash), look);
            level.lines.push(line);
        }
        // The pixels across the world that the styles are laid at.
        let across = 256.0 * LAID_AT * f64::from(1_u32 << level.zoom.min(30));
        for styled in &styles.styled {
            let (Some(&rank), Some(colour)) = (
                ranks.get(&styled.key),
                table.place(&styled.style.colour, 1.0),
            ) else {
                continue;
            };
            let look = (colour, rank, styled.from_pixels);
            for line in &styled.lines {
                let pixels: Vec<At> = line
                    .iter()
                    .map(|&(x, y)| (x * across, y * across))
                    .collect();
                let laid = linestyles::lay(&pixels, &styled.style, PIXELS_A_MILLIMETRE);
                let world = |(x, y): At| (x / across, y / across);
                for dash in &laid.dashes {
                    for pair in dash.windows(2) {
                        let ends = [world(pair[0]), world(pair[1])];
                        let line = segment(level, ends, (styled.style.width, None), look);
                        level.lines.push(line);
                    }
                }
                for (name, anchor) in laid.symbols {
                    let Some(&symbol) = styled.symbols.get(name) else {
                        continue;
                    };
                    // Its x axis lies along the line.
                    let stamp = Stamp {
                        at: world(anchor.at),
                        offset: [0.0; 2],
                        turn: (anchor.heading - 90.0).rem_euclid(360.0) as f32,
                        symbol,
                        from_pixels: styled.from_pixels,
                    };
                    let stamp = on_mesh(mesh, &stamp, rank);
                    level.stamps.push(stamp);
                }
            }
        }
        level.lines.sort_by_key(|line| line.rank);
        level.stamps.sort_by_key(|stamp| stamp.rank);
    }
    mesh.levels = levels;
}

#[cfg(test)]
mod tests;
