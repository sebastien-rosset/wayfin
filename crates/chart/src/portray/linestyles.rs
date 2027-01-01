//! The line styles of the catalogue (SPEC-0274): a pen, and the dashes and symbols that repeat
//! along a line.

use std::cell::RefCell;

use super::canvas::At;
use super::catalogue::{attribute, walk};
use super::placement::Anchor;

/// The shortest interval, in millimetres: a shorter one would not be seen, and would be stepped
/// along a line without end.
const SHORTEST: f64 = 0.5;

/// The longest length read, in millimetres.
const LONGEST: f64 = 1000.0;

/// The most intervals along one line.
const MOST_INTERVALS: u32 = 10_000;

/// A line style, in millimetres.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Style {
    pub interval: f64,
    pub width: f64,
    pub colour: String,
    /// The start and length of each dash of an interval.
    pub dashes: Vec<(f64, f64)>,
    /// The name and position of each symbol of an interval.
    pub symbols: Vec<(String, f64)>,
}

/// Reads a line style that is not composite.
pub(super) fn read(xml: &str) -> Result<Style, String> {
    #[derive(Default)]
    struct Found {
        root: Option<String>,
        interval: Option<f64>,
        width: Option<f64>,
        colour: Option<String>,
        starts: Vec<f64>,
        lengths: Vec<f64>,
        references: Vec<String>,
        positions: Vec<f64>,
    }
    let found = RefCell::new(Found::default());
    let length = |text: &str| {
        let number = text.trim().parse::<f64>().ok();
        number.filter(|n| (-LONGEST..=LONGEST).contains(n))
    };
    walk(
        xml,
        |name, element| {
            let mut found = found.borrow_mut();
            found.root.get_or_insert_with(|| name.to_owned());
            match name {
                "pen" => found.width = attribute(element, "width")?.and_then(|w| length(&w)),
                "symbol" => {
                    let reference = attribute(element, "reference")?;
                    found.references.extend(reference);
                }
                _ => {}
            }
            Ok(())
        },
        |name, text| {
            let mut found = found.borrow_mut();
            match name {
                "intervalLength" => found.interval = length(text),
                "color" => found.colour = Some(text.trim().to_owned()),
                "start" => found.starts.extend(length(text)),
                "length" => found.lengths.extend(length(text)),
                "position" => found.positions.extend(length(text)),
                _ => {}
            }
        },
    )?;
    let found = found.into_inner();
    if found.root.as_deref() != Some("lineStyle") {
        return Err("not a line style that is drawn".to_owned());
    }
    if found.starts.len() != found.lengths.len() || found.references.len() != found.positions.len()
    {
        return Err("a dash or a symbol is incomplete".to_owned());
    }
    Ok(Style {
        interval: found
            .interval
            .filter(|&interval| interval >= SHORTEST)
            .ok_or("no interval")?,
        width: found.width.filter(|&width| width > 0.0).ok_or("no pen")?,
        colour: found.colour.ok_or("no colour")?,
        // A negative length runs back from the start.
        dashes: (found.starts.into_iter())
            .zip(found.lengths)
            .map(|(start, length)| (start + length.min(0.0), length.abs()))
            .collect(),
        symbols: found.references.into_iter().zip(found.positions).collect(),
    })
}

/// A line style laid along one line, in pixels.
#[derive(Debug, Default)]
pub(super) struct Laid<'a> {
    /// The parts of the line that the pen draws.
    pub dashes: Vec<Vec<At>>,
    /// Where each symbol goes.
    pub symbols: Vec<(&'a str, Anchor)>,
}

/// A line with the distance of each of its positions from its start.
struct Measured<'a> {
    line: &'a [At],
    distances: Vec<f64>,
}

impl Measured<'_> {
    fn length(&self) -> f64 {
        self.distances.last().copied().unwrap_or(0.0)
    }

    /// The segment that holds a distance, and the position there.
    fn at(&self, distance: f64) -> Option<(usize, Anchor)> {
        let after = self.distances.partition_point(|&d| d < distance);
        let end = after.clamp(1, self.line.len().checked_sub(1)?);
        let (a, b) = (*self.line.get(end - 1)?, *self.line.get(end)?);
        let (from, to) = (*self.distances.get(end - 1)?, *self.distances.get(end)?);
        let share = if to > from {
            ((distance - from) / (to - from)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let anchor = Anchor {
            at: (a.0 + (b.0 - a.0) * share, a.1 + (b.1 - a.1) * share),
            heading: (b.0 - a.0).atan2(a.1 - b.1).to_degrees(),
        };
        Some((end, anchor))
    }

    /// The part of the line between two distances.
    fn part(&self, from: f64, to: f64) -> Option<Vec<At>> {
        let (first, start) = self.at(from)?;
        let (last, end) = self.at(to)?;
        let mut part = vec![start.at];
        part.extend_from_slice(self.line.get(first..last)?);
        part.push(end.at);
        Some(part)
    }
}

/// Lays a style along a line of pixels.
pub(super) fn lay<'a>(line: &[At], style: &'a Style, pixels_a_millimetre: f64) -> Laid<'a> {
    let mut laid = Laid::default();
    let mut total = 0.0;
    let mut distances = Vec::with_capacity(line.len());
    for (at, position) in line.iter().enumerate() {
        if let Some(before) = at.checked_sub(1).and_then(|at| line.get(at)) {
            total += (position.0 - before.0).hypot(position.1 - before.1);
        }
        distances.push(total);
    }
    let line = Measured { line, distances };
    if line.length() <= 0.0 {
        return laid;
    }
    if style.dashes.is_empty() && style.symbols.is_empty() {
        laid.dashes.push(line.line.to_vec());
        return laid;
    }
    let every = style.interval * pixels_a_millimetre;
    for interval in 0..MOST_INTERVALS {
        let begin = f64::from(interval) * every;
        if begin >= line.length() {
            break;
        }
        for &(start, length) in &style.dashes {
            let from = begin + start * pixels_a_millimetre;
            let to = (from + length * pixels_a_millimetre).min(line.length());
            if from < to {
                laid.dashes.extend(line.part(from, to));
            }
        }
        for (name, position) in &style.symbols {
            let distance = begin + position * pixels_a_millimetre;
            if distance <= line.length()
                && let Some((_, anchor)) = line.at(distance)
            {
                laid.symbols.push((name, anchor));
            }
        }
    }
    laid
}

#[cfg(test)]
mod tests;
