//! What input does to the map, apart from any toolkit.

use engine_api::{ChartPicture, Palette, Position, WorldMapRead};
use mapview::MapView;

/// The zoom of one notch of a wheel.
const NOTCH: f64 = 1.25;

/// How far a finger may move, in pixels, and still tap.
const SLIP: f64 = 12.0;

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
    /// Whether the map's credit lies over the map. It does at start, and folds away.
    pub credit_shown: bool,
    /// Where a drag was last.
    drag: Option<(f64, f64)>,
    /// Where the press under way began, while it can still be a tap or a hold.
    pressed: Option<(f64, f64)>,
    /// Whether two fingers are, or were a moment ago, on the map.
    pinching: bool,
    pinch: Pinch,
    /// Whether the toolkit compounds the scale it reports for a pinch. Slint 1.19 multiplies it
    /// at each step by one plus the change of the fingers' ratio, which is right for a trackpad
    /// on macOS, whose steps are relative, and not for fingers on a screen.
    compounded: bool,
}

/// A pinch at its last step.
#[derive(Clone, Copy)]
struct Pinch {
    /// What the toolkit reported.
    reported: f64,
    /// How far apart the fingers were, over how far they began.
    ratio: f64,
    middle: Option<(f64, f64)>,
}

const NO_PINCH: Pinch = Pinch {
    reported: 1.0,
    ratio: 1.0,
    middle: None,
};

impl Controller {
    pub(crate) fn new() -> Self {
        Self {
            view: MapView::new(1, 1),
            credit_shown: true,
            drag: None,
            pressed: None,
            pinching: false,
            pinch: NO_PINCH,
            compounded: !cfg!(target_os = "macos"),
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

    /// The place at the middle of the screen; none above or below the world.
    pub(crate) fn middle(&self) -> Option<Position> {
        let (width, height) = self.view.camera.screen_size();
        let middle = (f64::from(width) / 2.0, f64::from(height) / 2.0);
        self.view.camera.position(middle)
    }

    pub(crate) fn hide_credit(&mut self) {
        self.credit_shown = false;
    }

    pub(crate) fn press(&mut self, at: (f64, f64)) {
        self.hide_credit();
        self.drag = Some(at);
        // A finger of a pinch is neither a tap nor a hold.
        self.pressed = (!self.pinching).then_some(at);
    }

    pub(crate) fn drag(&mut self, at: (f64, f64)) {
        if self
            .pressed
            .is_some_and(|from| (at.0 - from.0).hypot(at.1 - from.1) > SLIP)
        {
            self.pressed = None;
        }
        if let Some(from) = self.drag.replace(at) {
            self.view.camera.pan(at.0 - from.0, at.1 - from.1);
        } else {
            self.drag = None;
        }
    }

    /// Ends a press; where it was, when it was a tap.
    pub(crate) fn release(&mut self) -> Option<(f64, f64)> {
        self.drag = None;
        self.pressed.take()
    }

    /// A press that has rested long enough; where it is, when the finger has not moved. It is
    /// then no tap.
    pub(crate) fn hold(&mut self) -> Option<(f64, f64)> {
        self.pressed.take()
    }

    pub(crate) fn wheel(&mut self, notches: f64, at: (f64, f64)) {
        self.hide_credit();
        self.view.camera.zoom(NOTCH.powf(notches), at);
    }

    pub(crate) fn pinch_start(&mut self) {
        self.hide_credit();
        self.drag = None;
        self.pressed = None;
        self.pinching = true;
        self.pinch = NO_PINCH;
    }

    /// The pinch is over, and the fingers have had the time to leave.
    pub(crate) fn pinch_end(&mut self) {
        self.pinching = false;
    }

    /// `reported` is the toolkit's scale of the gesture so far.
    pub(crate) fn pinch(&mut self, reported: f64, middle: (f64, f64)) {
        if !(reported.is_finite() && reported > 0.0) {
            return;
        }
        self.pressed = None;
        let last = self.pinch;
        let ratio = if self.compounded {
            last.ratio + reported / last.reported - 1.0
        } else {
            reported
        };
        if let Some(from) = last.middle {
            self.view.camera.pan(middle.0 - from.0, middle.1 - from.1);
        }
        if ratio > 0.0 {
            self.view.camera.zoom(ratio / last.ratio, middle);
            self.pinch = Pinch {
                reported,
                ratio,
                middle: Some(middle),
            };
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
