//! The point symbols of the catalogue: the small part of SVG that they are written in.
//!
//! Positions are in millimetres from the pivot, x to the right and y down. A colour is a token of
//! the colour profile, given by the class: `fCHBLK` fills, `sCHBLK` strokes.

use quick_xml::events::BytesStart;

use super::catalogue::{attribute, walk};

/// A position in millimetres from the pivot.
pub(super) type At = (f64, f64);

/// The sides of the polygon that a circle is drawn as.
const SIDES: u32 = 32;
/// The farthest from the pivot that a symbol may reach, in millimetres.
const FAR: f64 = 1000.0;

/// One element of a symbol.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Part {
    /// Its runs of positions; a closed run ends where it starts.
    pub runs: Vec<Vec<At>>,
    /// The token it is filled with, and how much it covers from 0 to 1.
    pub fill: Option<(String, f64)>,
    /// The token it is stroked with, and the width in millimetres.
    pub stroke: Option<(String, f64)>,
}

/// The elements of a symbol, in the order they are drawn. Elements that only say where the symbol
/// is (class `layout`) are left out.
pub(super) fn read(svg: &str) -> Result<Vec<Part>, String> {
    let mut parts = Vec::new();
    walk(
        svg,
        |name, element| {
            if matches!(name, "path" | "circle" | "rect") {
                parts.extend(part(name, element)?);
            }
            Ok(())
        },
        |_, _| {},
    )?;
    Ok(parts)
}

fn number(text: &str) -> Result<f64, String> {
    text.trim()
        .parse()
        .ok()
        .filter(|number: &f64| number.abs() <= FAR)
        .ok_or_else(|| format!("{text} is not a length"))
}

fn part(name: &str, element: &BytesStart<'_>) -> Result<Option<Part>, String> {
    let class = attribute(element, "class")?.unwrap_or_default();
    if class.split_whitespace().any(|one| one == "layout") {
        return Ok(None);
    }
    let value = |name: &str| match attribute(element, name)? {
        Some(text) => number(&text),
        None => Ok(0.0),
    };
    let runs = match name {
        "path" => path(&attribute(element, "d")?.unwrap_or_default())?,
        "circle" => vec![circle(value("cx")?, value("cy")?, value("r")?)],
        _ => {
            let (x, y) = (value("x")?, value("y")?);
            let (right, bottom) = (x + value("width")?, y + value("height")?);
            vec![vec![
                (x, y),
                (right, y),
                (right, bottom),
                (x, bottom),
                (x, y),
            ]]
        }
    };
    let opacity = match attribute(element, "fill-opacity")? {
        Some(text) => number(&text)?.clamp(0.0, 1.0),
        None => 1.0,
    };
    // A token follows the letter that says what it is for.
    let token = |letter: char| {
        class
            .split_whitespace()
            .filter_map(|one| one.strip_prefix(letter))
            .find(|token| token.len() == 5 && token.bytes().all(|b| !b.is_ascii_lowercase()))
            .map(str::to_owned)
    };
    Ok(Some(Part {
        runs,
        fill: token('f').map(|token| (token, opacity)),
        stroke: match token('s') {
            Some(token) => Some((token, value("stroke-width")?)),
            None => None,
        },
    }))
}

fn circle(x: f64, y: f64, radius: f64) -> Vec<At> {
    (0..=SIDES)
        .map(|side| {
            let angle = f64::from(side % SIDES) / f64::from(SIDES) * std::f64::consts::TAU;
            (x + radius * angle.cos(), y + radius * angle.sin())
        })
        .collect()
}

/// The data of a path, of which the symbols use moves, lines and closing, all absolute.
fn path(data: &str) -> Result<Vec<Vec<At>>, String> {
    let mut runs: Vec<Vec<At>> = Vec::new();
    let spaced = data
        .replace('M', " M ")
        .replace('L', " L ")
        .replace('Z', " Z ");
    let mut words = spaced
        .split(|c: char| c == ',' || c.is_whitespace())
        .filter(|word| !word.is_empty());
    let mut moving = false;
    while let Some(word) = words.next() {
        match word {
            "M" => moving = true,
            "L" => moving = false,
            "Z" => {
                if let Some(run) = runs.last_mut()
                    && let Some(&first) = run.first()
                {
                    run.push(first);
                }
            }
            x => {
                let y = words.next().ok_or("a position without its y")?;
                let at = (number(x)?, number(y)?);
                match runs.last_mut() {
                    Some(run) if !moving => run.push(at),
                    _ => runs.push(vec![at]),
                }
                // Positions that follow a move are lines.
                moving = false;
            }
        }
    }
    Ok(runs)
}

#[cfg(test)]
mod tests;
