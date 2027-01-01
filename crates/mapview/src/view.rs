//! A camera with what has been read for it.

use engine_api::{ChartPicture, Palette, WorldMapError, WorldMapRead};

use crate::Camera;

/// A picture to draw.
#[derive(Debug, Clone)]
pub struct View {
    /// The drawing data.
    pub picture: ChartPicture,
    /// The credit to show with it.
    pub credit: Option<String>,
}

/// The map on one screen.
#[derive(Debug, Clone)]
pub struct MapView {
    /// Where it looks.
    pub camera: Camera,
}

impl MapView {
    /// The world on a screen of a size.
    #[must_use]
    pub fn new(width: u32, height: u32) -> Self {
        Self { camera: Camera::new(width, height) }
    }

    /// What to draw now.
    ///
    /// # Errors
    ///
    /// The map is damaged.
    pub fn draw(
        &mut self,
        _map: &impl WorldMapRead,
        _palette: Palette,
        _scale: f64,
    ) -> Result<View, WorldMapError> {
        Ok(View { picture: ChartPicture::default(), credit: None })
    }
}

#[cfg(test)]
mod tests;
