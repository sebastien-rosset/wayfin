//! A camera with what has been read for it.

use engine_api::{Area, ChartPicture, Palette, WorldMap, WorldMapError, WorldMapRead};

use crate::{Camera, world_picture};

/// A picture to draw.
#[derive(Debug, Clone)]
pub struct View {
    /// The drawing data.
    pub picture: ChartPicture,
    /// The credit to show with it; none where no world map is installed.
    pub credit: Option<String>,
}

#[derive(Debug, Clone)]
struct Read {
    area: Area,
    level: u8,
    map: Option<WorldMap>,
}

/// The map on one screen.
#[derive(Debug, Clone)]
pub struct MapView {
    /// Where it looks.
    pub camera: Camera,
    read: Option<Read>,
}

/// The degrees east from an area's western edge to its eastern one.
fn span(area: &Area) -> f64 {
    if area.west == -180.0 && area.east == 180.0 {
        360.0
    } else {
        (area.east - area.west).rem_euclid(360.0)
    }
}

fn holds(outer: &Area, inner: &Area) -> bool {
    let across = span(outer) >= 360.0
        || (inner.west - outer.west).rem_euclid(360.0) + span(inner) <= span(outer);
    across && outer.south <= inner.south && outer.north >= inner.north
}

/// An area half as wide again on each side, so that a short drag reads nothing.
fn around(area: &Area) -> Area {
    let (across, down) = (span(area) / 2.0, (area.north - area.south) / 2.0);
    let wrapped = |longitude: f64| (longitude + 180.0).rem_euclid(360.0) - 180.0;
    let (west, east) = if span(area) + 2.0 * across >= 360.0 {
        (-180.0, 180.0)
    } else {
        (wrapped(area.west - across), wrapped(area.east + across))
    };
    Area {
        south: (area.south - down).max(-90.0),
        north: (area.north + down).min(90.0),
        west,
        east,
    }
}

impl MapView {
    /// The world on a screen of a size.
    #[must_use]
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            camera: Camera::new(width, height),
            read: None,
        }
    }

    /// What to draw now. `scale` is the screen's pixels for each point of text.
    ///
    /// # Errors
    ///
    /// The map is damaged.
    pub fn draw(
        &mut self,
        map: &impl WorldMapRead,
        palette: Palette,
        scale: f64,
    ) -> Result<View, WorldMapError> {
        let (seen, level) = (self.camera.area(), self.camera.level());
        let read = match self.read.take() {
            Some(read) if read.level == level && holds(&read.area, &seen) => read,
            _ => {
                let area = around(&seen);
                let map = map.world_map(&area, level)?;
                Read { area, level, map }
            }
        };
        let read = self.read.insert(read);
        let empty = WorldMap::default();
        let found = read.map.as_ref();
        Ok(View {
            picture: world_picture(found.unwrap_or(&empty), &self.camera, palette, scale),
            credit: found.map(|map| map.credit.clone()),
        })
    }
}

#[cfg(test)]
mod tests;
