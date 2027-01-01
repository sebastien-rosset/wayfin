//! The stream as arrows of the S-111 portrayal catalogue (SPEC-0277).

use engine_api::{ChartCurrents, ChartPictureError, Palette, Position};

use super::canvas::{At, Canvas};
use super::catalogue::{Colours, colours_of, read_text};
use super::instructions::Symbol;
use super::picture::{Files, Frame, paint};
use super::placement::Anchor;
use super::symbols::{self, Part};

/// Pixels between arrows.
const SPACING: u32 = 80;

/// Knots in a metre a second.
const KNOTS: f64 = 3600.0 / 1852.0;

/// The stream at a place.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Arrow {
    /// Metres a second.
    pub speed: f64,
    /// The direction the water goes, in radians clockwise from true north.
    pub towards: f64,
}

/// Says the stream at each place asked, in their order; none where there is no value.
pub type Flow<'a> = dyn Fn(&[Position]) -> Result<Vec<Option<Arrow>>, String> + 'a;

/// The symbol and its size for a speed in metres a second, by the S-111 speed bands.
fn band(speed: f64) -> (&'static str, f64) {
    let knots = speed * KNOTS;
    // The lower limit of each band above the first, a little low so that a speed on a limit is
    // not lost below it in the change of units.
    let above = |limit: f64| knots >= limit - 1e-9;
    let by_speed = 0.2 * knots;
    match () {
        () if above(13.0) => ("SCAROW09", 2.6),
        () if above(10.0) => ("SCAROW08", by_speed),
        () if above(7.0) => ("SCAROW07", by_speed),
        () if above(5.0) => ("SCAROW06", by_speed),
        () if above(3.0) => ("SCAROW05", by_speed),
        () if above(2.0) => ("SCAROW04", by_speed),
        () if above(1.0) => ("SCAROW03", 0.4),
        () if above(0.5) => ("SCAROW02", 0.4),
        () => ("SCAROW01", 0.4),
    }
}

/// The pixels that arrows are drawn at.
fn places(width: u32, height: u32) -> Vec<At> {
    let steps = |length: u32| {
        (SPACING / 2..length)
            .step_by(SPACING as usize)
            .map(f64::from)
    };
    steps(height)
        .flat_map(|y| steps(width).map(move |x| (x, y)))
        .collect()
}

/// The arrows of a picture, asked for and ready to draw.
pub(super) struct Currents {
    found: Vec<(At, Arrow)>,
    parts: Vec<(&'static str, Vec<Part>)>,
    colours: Colours,
}

impl Currents {
    /// Reads the catalogue and asks for the stream at the places of a frame.
    pub(super) fn open(
        asked: &ChartCurrents,
        palette: Palette,
        flow: &Flow<'_>,
        frame: &Frame,
    ) -> Result<Self, ChartPictureError> {
        let profile = asked
            .catalogue
            .join("ColorProfiles")
            .join("colorProfile.xml");
        let colours = read_text(&profile)
            .and_then(|text| colours_of(&text, palette))
            .map_err(ChartPictureError::Catalogue)?;
        let (pixels, positions): (Vec<At>, Vec<Position>) = places(frame.width, frame.height)
            .into_iter()
            .filter_map(|at| frame.position(at).map(|position| (at, position)))
            .unzip();
        let answers = flow(&positions).map_err(ChartPictureError::Forecast)?;
        let found: Vec<(At, Arrow)> = pixels
            .into_iter()
            .zip(answers)
            .filter_map(|(at, arrow)| Some((at, arrow?)))
            .filter(|(_, arrow)| arrow.speed.is_finite() && arrow.towards.is_finite())
            .collect();
        let mut files = Files::new(&asked.catalogue.join("Symbols"), "svg", symbols::read);
        let mut parts: Vec<(&str, Vec<Part>)> = Vec::new();
        for (_, arrow) in &found {
            let (name, _) = band(arrow.speed);
            if parts.iter().all(|(read, _)| *read != name) {
                // A current left out would read as slack water.
                let symbol = files
                    .get(name)
                    .ok_or_else(|| ChartPictureError::Catalogue(format!("no symbol {name}")))?;
                parts.push((name, symbol.clone()));
            }
        }
        Ok(Self {
            found,
            parts,
            colours,
        })
    }

    /// Draws the arrows, and says how many.
    pub(super) fn draw(&self, picture: &mut Canvas) -> Result<usize, ChartPictureError> {
        for &(at, arrow) in &self.found {
            let (name, scale) = band(arrow.speed);
            let symbol = Symbol {
                name: name.to_owned(),
                at: None,
                offset: (0.0, 0.0),
                rotation: arrow.towards.to_degrees(),
                along: false,
                scale,
                place: 0.0,
            };
            let parts = self.parts.iter().find(|(read, _)| *read == name);
            let anchor = Anchor { at, heading: 0.0 };
            let drawn = parts
                .is_some_and(|(_, parts)| paint(picture, anchor, &symbol, parts, &self.colours));
            if !drawn {
                return Err(ChartPictureError::Catalogue(format!(
                    "no colour for the symbol {name}"
                )));
            }
        }
        Ok(self.found.len())
    }
}

#[cfg(test)]
mod tests;
