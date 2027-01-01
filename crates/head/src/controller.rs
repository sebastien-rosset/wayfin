//! What input does to the map, apart from any toolkit.

use engine_api::{ChartPicture, Palette, WorldMapRead};
use mapview::MapView;

/// The zoom of one notch of a wheel.
const NOTCH: f64 = 1.25;

/// What the screen is to show.
pub(crate) struct Frame {
    /// The map's drawing data; none when the map cannot be read.
    pub picture: Option<ChartPicture>,
    /// The credit to give with it.
    pub credit: String,
    /// Why there is no map; empty when there is one.
    pub note: String,
}

/// The map and the gesture under way.
pub(crate) struct Controller {
    pub view: MapView,
    /// Where a drag was last.
    drag: Option<(f64, f64)>,
    /// The fingers' scale and middle at the last step of a pinch.
    pinch: (f64, Option<(f64, f64)>),
}

impl Controller {
    pub(crate) fn new() -> Self {
        Self {
            view: MapView::new(1, 1),
            drag: None,
            pinch: (1.0, None),
        }
    }

    /// Takes the screen's size; whether it changed.
    pub(crate) fn resize(&mut self, width: u32, height: u32) -> bool {
        let changed = self.view.camera.screen_size() != (width, height);
        if changed {
            self.view.camera.resize(width, height);
        }
        changed
    }

    pub(crate) fn press(&mut self, at: (f64, f64)) {
        self.drag = Some(at);
    }

    pub(crate) fn drag(&mut self, at: (f64, f64)) {
        if let Some(from) = self.drag.replace(at) {
            self.view.camera.pan(at.0 - from.0, at.1 - from.1);
        } else {
            self.drag = None;
        }
    }

    pub(crate) fn release(&mut self) {
        self.drag = None;
    }

    pub(crate) fn wheel(&mut self, notches: f64, at: (f64, f64)) {
        self.view.camera.zoom(NOTCH.powf(notches), at);
    }

    pub(crate) fn pinch_start(&mut self) {
        self.drag = None;
        self.pinch = (1.0, None);
    }

    /// `scale` is how far apart the fingers are, over how far they began.
    pub(crate) fn pinch(&mut self, scale: f64, middle: (f64, f64)) {
        if let Some(from) = self.pinch.1 {
            self.view.camera.pan(middle.0 - from.0, middle.1 - from.1);
        }
        self.view.camera.zoom(scale / self.pinch.0, middle);
        if scale.is_finite() && scale > 0.0 {
            self.pinch = (scale, Some(middle));
        }
    }

    pub(crate) fn frame(&mut self, map: &impl WorldMapRead, scale: f64) -> Frame {
        match self.view.draw(map, Palette::Day, scale) {
            Ok(view) => Frame {
                picture: Some(view.picture),
                note: if view.credit.is_some() {
                    String::new()
                } else {
                    "No world map is installed".to_owned()
                },
                credit: view.credit.unwrap_or_default(),
            },
            Err(error) => Frame {
                picture: None,
                credit: String::new(),
                note: error.to_string(),
            },
        }
    }
}

#[cfg(test)]
mod tests;
