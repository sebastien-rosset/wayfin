//! The world map as drawing data.

use engine_api::{ChartPicture, Palette, WorldMap};

use crate::Camera;

/// The map as a camera sees it. `scale` is the screen's pixels for each point of text.
#[must_use]
pub fn world_picture(_map: &WorldMap, _camera: &Camera, _palette: Palette, _scale: f64) -> ChartPicture {
    ChartPicture::default()
}

#[cfg(test)]
mod tests;
