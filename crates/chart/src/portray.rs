//! Portrayal by the IHO rules, and a picture of what they say (SPEC-0270, ADR-0052).
//!
//! The rules are Lua, read from a catalogue directory that the caller names. They give drawing
//! instructions for each feature; [`instructions`] reads them and the picture draws the area
//! fills, simple lines and point symbols. Everything else is counted and left out, so a picture is
//! **not for navigation**: it shows no text or area pattern.

mod canvas;
mod catalogue;
mod host;
pub mod instructions;
mod linestyles;
mod picture;
mod placement;
mod symbols;
mod types;

#[cfg(test)]
mod tests;

pub use catalogue::Colours;

use engine_api::{ChartPicture, ChartPictureError, ChartPictureRequest};

use crate::pieces::Topology;
use crate::query::Stored;

/// Reads any bytes as drawing instructions and as the files of a catalogue, for the fuzz target.
#[doc(hidden)]
pub fn fuzz_portray(bytes: &[u8]) {
    let text = String::from_utf8_lossy(bytes);
    let _ = instructions::read(&text);
    for palette in [
        engine_api::Palette::Day,
        engine_api::Palette::Dusk,
        engine_api::Palette::Night,
    ] {
        let _ = catalogue::colours_of(&text, palette);
    }
    let _ = catalogue::parameters_of(&text);
    let _ = crate::pieces::decode_runs(bytes);
    let _ = symbols::read(&text);
    let _ = linestyles::read(&text);
}

/// Draws the features of one cell, as the store gives them, with the edges they share.
///
/// # Errors
///
/// The catalogue cannot be read, the rules fail or go on too long, or the size is out of range.
pub fn draw(
    features: &[Stored<'_>],
    topology: &Topology,
    request: &ChartPictureRequest,
) -> Result<ChartPicture, ChartPictureError> {
    // Before the rules run: a request that cannot be drawn costs nothing.
    let frame = picture::Frame::new(features, request.area.as_ref(), request.width)?;
    let catalogue = catalogue::Catalogue::open(&request.catalogue, request.palette)
        .map_err(ChartPictureError::Catalogue)?;
    let portrayed = host::portray(features, topology, &catalogue, request)?;
    picture::draw(features, topology, &frame, &portrayed, &catalogue)
}
