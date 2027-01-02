//! Where on the world the screen looks.

use std::f64::consts::PI;

use engine_api::{Area, Position};

/// The latitude at the top and bottom of the square Web Mercator world, in degrees.
const POLEWARD: f64 = 85.051_128_779_806_59;

/// A place in the world square: 0 to 1 from 180° west and from the north edge.
pub(crate) fn world(position: Position) -> (f64, f64) {
    let latitude = position.latitude_degrees().clamp(-POLEWARD, POLEWARD);
    let x = (position.longitude_degrees() + 180.0) / 360.0;
    let y = 0.5 - latitude.to_radians().tan().asinh() / (2.0 * PI);
    (x, y)
}

fn latitude(y: f64) -> f64 {
    ((0.5 - y) * 2.0 * PI).sinh().atan().to_degrees()
}

fn longitude(x: f64) -> f64 {
    x.rem_euclid(1.0) * 360.0 - 180.0
}

/// A view of a Web Mercator world, north up until it is turned.
#[derive(Debug, Clone, PartialEq)]
pub struct Camera {
    /// The middle of the screen in the world square.
    x: f64,
    y: f64,
    /// The pixels that the whole world is across.
    size: f64,
    /// The true direction that is up on the screen, in degrees from 0 to 360.
    bearing: f64,
    width: u32,
    height: u32,
}

impl Camera {
    /// The closest zoom: the pixels that the whole world is across, about 10 m each at the
    /// equator. The world map holds nothing finer.
    pub const CLOSEST: f64 = 4_000_000.0;

    /// As much of the world as fills a screen.
    #[must_use]
    pub fn new(width: u32, height: u32) -> Self {
        let mut camera = Self {
            x: 0.5,
            y: 0.5,
            size: 0.0,
            bearing: 0.0,
            width: 1,
            height: 1,
        };
        camera.resize(width, height);
        camera
    }

    /// The screen's new size; the middle stays.
    pub fn resize(&mut self, width: u32, height: u32) {
        self.width = width.max(1);
        self.height = height.max(1);
        self.settle();
    }

    /// How far the screen reaches across and down the world, in pixels: its own width and height
    /// when north is up, and those of the box around it when it is turned.
    fn reach(&self) -> (f64, f64) {
        let (sin, cos) = self.bearing.to_radians().sin_cos();
        let (width, height) = (f64::from(self.width), f64::from(self.height));
        (
            width * cos.abs() + height * sin.abs(),
            width * sin.abs() + height * cos.abs(),
        )
    }

    /// An offset on the screen as one in the world, both in pixels.
    fn to_world(&self, (dx, dy): (f64, f64)) -> (f64, f64) {
        let (sin, cos) = self.bearing.to_radians().sin_cos();
        (dx * cos - dy * sin, dx * sin + dy * cos)
    }

    /// An offset in the world as one on the screen, both in pixels.
    fn to_screen(&self, (dx, dy): (f64, f64)) -> (f64, f64) {
        let (sin, cos) = self.bearing.to_radians().sin_cos();
        (dx * cos + dy * sin, dy * cos - dx * sin)
    }

    /// Where a point of the screen is from its middle, in the world, in pixels.
    fn off_middle(&self, at: (f64, f64)) -> (f64, f64) {
        self.to_world((
            at.0 - f64::from(self.width) / 2.0,
            at.1 - f64::from(self.height) / 2.0,
        ))
    }

    /// Holds the zoom and the middle within their limits.
    fn settle(&mut self) {
        // No blank beyond the world: it is never narrower or lower than the screen.
        let (across, down) = self.reach();
        let furthest = across.max(down);
        self.size = self.size.clamp(furthest, Self::CLOSEST.max(furthest));
        let half = down / 2.0 / self.size;
        self.y = self.y.clamp(half.min(0.5), (1.0 - half).max(0.5));
        self.x = self.x.rem_euclid(1.0);
    }

    /// Moves the map by pixels, as a finger that drags it.
    pub fn pan(&mut self, dx: f64, dy: f64) {
        if dx.is_finite() && dy.is_finite() {
            let (dx, dy) = self.to_world((dx, dy));
            self.x -= dx / self.size;
            self.y -= dy / self.size;
            self.settle();
        }
    }

    /// Zooms by a factor about a point of the screen, whose place stays there.
    pub fn zoom(&mut self, factor: f64, about: (f64, f64)) {
        if !(factor.is_finite() && factor > 0.0 && about.0.is_finite() && about.1.is_finite()) {
            return;
        }
        let held = self.held(about);
        self.size *= factor;
        self.settle();
        self.hold(held, about);
    }

    /// The point of the world square under a point of the screen.
    fn held(&self, at: (f64, f64)) -> (f64, f64) {
        let from = self.off_middle(at);
        (self.x + from.0 / self.size, self.y + from.1 / self.size)
    }

    /// Moves a point of the world square under a point of the screen, as far as the limits let it.
    fn hold(&mut self, held: (f64, f64), at: (f64, f64)) {
        let from = self.off_middle(at);
        self.x = held.0 - from.0 / self.size;
        self.y = held.1 - from.1 / self.size;
        self.settle();
    }

    /// Turns the map clockwise on the screen about a point of it, whose place stays there. It
    /// zooms in where that is needed to keep the screen full.
    pub fn turn(&mut self, degrees: f64, about: (f64, f64)) {
        if !(degrees.is_finite() && about.0.is_finite() && about.1.is_finite()) {
            return;
        }
        let held = self.held(about);
        // The map going clockwise, what is up lies further anticlockwise.
        let bearing = (self.bearing - degrees).rem_euclid(360.0);
        // A turn to north and back leaves no rounding behind.
        self.bearing = if (bearing - 360.0 * (bearing / 360.0).round()).abs() < 1e-9 {
            0.0
        } else {
            bearing
        };
        self.settle();
        self.hold(held, about);
    }

    /// The true direction that is up on the screen, in degrees: 0 when north is up.
    #[must_use]
    pub fn bearing(&self) -> f64 {
        self.bearing
    }

    /// The pixels that the whole world is across.
    #[must_use]
    pub fn size(&self) -> f64 {
        self.size
    }

    /// The screen's width and height in pixels.
    #[must_use]
    pub fn screen_size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// Where a point of the world square is on the screen, some whole turns of the world east.
    pub(crate) fn on_screen(&self, (x, y): (f64, f64), turns: f64) -> (f64, f64) {
        let (dx, dy) = self.to_screen(((x + turns - self.x) * self.size, (y - self.y) * self.size));
        (
            dx + f64::from(self.width) / 2.0,
            dy + f64::from(self.height) / 2.0,
        )
    }

    /// Where a place is on the screen: the turn of the world nearest the middle.
    #[must_use]
    pub fn screen(&self, position: Position) -> (f64, f64) {
        let at = world(position);
        self.on_screen(at, -(at.0 - self.x).round())
    }

    /// The place at a point of the screen; none above or below the world.
    #[must_use]
    pub fn position(&self, at: (f64, f64)) -> Option<Position> {
        let (x, y) = self.held(at);
        if !(0.0..=1.0).contains(&y) {
            return None;
        }
        Position::from_degrees(latitude(y), longitude(x)).ok()
    }

    /// What the screen shows.
    #[must_use]
    pub fn area(&self) -> Area {
        let (across, down) = self.reach();
        let (across, down) = (across / 2.0 / self.size, down / 2.0 / self.size);
        let (west, east) = if across >= 0.5 {
            (-180.0, 180.0)
        } else {
            (longitude(self.x - across), longitude(self.x + across))
        };
        Area {
            south: latitude((self.y + down).min(1.0)),
            north: latitude((self.y - down).max(0.0)),
            west,
            east,
        }
    }

    /// The world map's level for this zoom: the coarsest whose coast, within 0.05° or 0.005°
    /// (SPEC-0286), is within a pixel.
    #[must_use]
    pub fn level(&self) -> u8 {
        if self.size <= 7_200.0 {
            0
        } else if self.size <= 72_000.0 {
            1
        } else {
            2
        }
    }
}

#[cfg(test)]
mod tests;
