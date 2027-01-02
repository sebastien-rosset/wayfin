//! Portrayal by the IHO rules, and a picture of what they say (SPEC-0270, ADR-0052).
//!
//! The rules are Lua, read from a catalogue directory that the caller names. They give drawing
//! instructions for each feature; [`instructions`] reads them and the picture draws the area
//! fills, simple lines and point symbols. Everything else is counted and left out, so a picture is
//! **not for navigation**: it is not a navigation display.

mod arrows;
mod augmented;
mod canvas;
mod catalogue;
mod host;
pub mod instructions;
mod linestyles;
mod mesh;
mod patterns;
mod picture;
mod placement;
mod scales;
mod symbols;
mod thin;
mod types;

#[cfg(test)]
mod tests;

pub use arrows::{Arrow, Flow};
pub use catalogue::Colours;
pub use mesh::mesh_cell;

use engine_api::{ChartPicture, ChartPictureError, ChartPictureRequest, When, utc_text};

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
    let _ = catalogue::categories_of(&text);
    let _ = crate::pieces::decode_runs(bytes);
    let _ = symbols::read(&text);
    let _ = linestyles::read(&text);
}

/// One cell to draw.
#[derive(Debug, Clone, Copy)]
pub struct Sheet<'a> {
    /// Its name.
    pub cell: &'a str,
    /// The denominator of its compilation scale, when it says it.
    pub scale: Option<u32>,
    /// Its features, as the store gives them.
    pub features: &'a [Stored<'a>],
    /// The edges they share.
    pub topology: &'a Topology,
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
    let sheet = Sheet {
        cell: request.cells.first().map_or("", String::as_str),
        scale: None,
        features,
        topology,
    };
    // This crate has no zone rules: a time that needs them leaves nothing out, as none does.
    let local = match request.at {
        Some(When::Utc(millis)) => Some(millis),
        _ => None,
    };
    draw_cells(&[sheet], request, local, None)
}

/// Draws several cells in one picture, over one another: on top is the one that suits the scale of
/// the picture best (SPEC-0276, SPEC-0299).
///
/// `local` is the local time where the chart is, as milliseconds since 1970 on the clocks there:
/// its day is the one that dated features are judged by (SPEC-0297). The store knows no time
/// zones, so the caller converts. None leaves no feature out for its date.
///
/// # Errors
///
/// As for [`draw`].
pub fn draw_cells(
    sheets: &[Sheet<'_>],
    request: &ChartPictureRequest,
    local: Option<i64>,
    flow: Option<&Flow<'_>>,
) -> Result<ChartPicture, ChartPictureError> {
    let mut sheets = sheets.to_vec();
    sheets.sort_by_key(|sheet| sheet.cell);
    let all: Vec<Stored<'_>> = sheets
        .iter()
        .flat_map(|sheet| sheet.features.iter().copied())
        .collect();
    // Before the rules run: a request that cannot be drawn costs nothing.
    let frame = picture::Frame::new(&all, request.area.as_ref(), request.width)?;
    // The one that suits the scale of the picture best is drawn last, on top (SPEC-0299).
    scales::order(&mut sheets, frame.denominator());
    let catalogue = catalogue::Catalogue::open(&request.catalogue, request.palette)
        .map_err(ChartPictureError::Catalogue)?;
    let portrayed = sheets
        .iter()
        .map(|sheet| host::portray(sheet.features, sheet.topology, &catalogue, request))
        .collect::<Result<Vec<_>, _>>()?;
    let currents = request.currents.as_ref().zip(flow);
    let currents = currents
        .map(|(asked, flow)| arrows::Currents::open(asked, request.palette, flow, &frame))
        .transpose()?;
    let hidden = request
        .hidden
        .iter()
        .fold(0, |all, &layer| all | instructions::bit(layer));
    let on = local.and_then(|from| days(request, from));
    let shown = picture::Shown {
        hidden,
        category: request.category,
        on,
    };
    picture::draw(&sheets, &frame, &portrayed, &catalogue, currents, shown)
}

/// The most days of a range that are looked at: after a year every season has come round.
const MOST_DAYS: i64 = 400;
const DAY_MILLIS: i64 = 86_400_000;

/// The first and last day of the picture, as the clocks at the chart show them: `from` is that of
/// the request's time, and a range is as long there as it is in UTC.
fn days(request: &ChartPictureRequest, from: i64) -> Option<Vec<(u16, u8, u8)>> {
    let more = match (&request.at, &request.until) {
        (Some(When::Utc(at)), Some(When::Utc(until))) => until.saturating_sub(*at).max(0),
        _ => 0,
    };
    let whole = |time: i64| time.div_euclid(DAY_MILLIS);
    let (first, last) = (whole(from), whole(from.saturating_add(more)));
    (first..=last.min(first.saturating_add(MOST_DAYS)))
        .map(|day| day_of(day.saturating_mul(DAY_MILLIS)))
        .collect()
}

/// The year, month and day of a time in milliseconds since 1970 UTC.
fn day_of(at: i64) -> Option<(u16, u8, u8)> {
    let text = utc_text(at);
    let part = |from, to| text.get(from..to);
    Some((
        part(0, 4)?.parse().ok()?,
        part(5, 7)?.parse().ok()?,
        part(8, 10)?.parse().ok()?,
    ))
}
