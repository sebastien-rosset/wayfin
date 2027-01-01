//! Where on the world the screen looks.

use engine_api::{Area, Position};

/// A view of a Web Mercator world.
#[derive(Debug, Clone, PartialEq)]
pub struct Camera;

impl Camera {
    /// The closest zoom: the pixels that the whole world is across.
    pub const CLOSEST: f64 = 4_000_000.0;

    /// As much of the world as fills a screen.
    #[must_use]
    pub fn new(_width: u32, _height: u32) -> Self {
        Self
    }
    /// The screen's new size.
    pub fn resize(&mut self, _width: u32, _height: u32) {}
    /// Moves the map by pixels.
    pub fn pan(&mut self, _dx: f64, _dy: f64) {}
    /// Zooms about a point of the screen.
    pub fn zoom(&mut self, _factor: f64, _about: (f64, f64)) {}
    /// The pixels that the whole world is across.
    #[must_use]
    pub fn size(&self) -> f64 {
        0.0
    }
    /// The screen's size.
    #[must_use]
    pub fn screen_size(&self) -> (u32, u32) {
        (0, 0)
    }
    /// Where a place is on the screen.
    #[must_use]
    pub fn screen(&self, _position: Position) -> (f64, f64) {
        (0.0, 0.0)
    }
    /// The place at a point of the screen.
    #[must_use]
    pub fn position(&self, _at: (f64, f64)) -> Option<Position> {
        None
    }
    /// What the screen shows.
    #[must_use]
    pub fn area(&self) -> Area {
        Area { south: 0.0, north: 0.0, west: 0.0, east: 0.0 }
    }
    /// The world map's level for this zoom.
    #[must_use]
    pub fn level(&self) -> u8 {
        0
    }
}

#[cfg(test)]
mod tests;
