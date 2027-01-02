//! The time zone and the day and night layers as drawing data and words (SPEC-0318).

use engine_api::{
    ChartPicture, Daylight, LightArea, Palette, PictureShape, Position, SunEventKind, ZoneChange,
    ZoneLabel, ZoneMap,
};

use crate::Camera;

/// The words of one label of the zone map.
#[derive(Debug, Clone, PartialEq)]
pub struct ZoneWords {
    /// Where they are written.
    pub at: Position,
    /// The time there.
    pub time: String,
    /// The offset and the difference from the boat's clock.
    pub offset: String,
}

/// The difference of an offset from the boat's clock, in words.
#[must_use]
pub fn difference(_offset: i32, _clock: i32) -> String {
    String::new()
}

/// The words of a label; `at` is the instant, `clock` the boat's offset.
#[must_use]
pub fn words(label: &ZoneLabel, _at: i64, _clock: i32) -> ZoneWords {
    ZoneWords {
        at: label.at,
        time: String::new(),
        offset: String::new(),
    }
}

/// The shapes of the time zone layer.
#[must_use]
pub fn zone_shapes(
    _camera: &Camera,
    _map: &ZoneMap,
    _words: &[ZoneWords],
    _palette: Palette,
    _scale: f64,
) -> Vec<PictureShape> {
    Vec::new()
}

/// The note when no line is in view.
#[must_use]
pub fn everywhere(_camera: &Camera, _map: &ZoneMap) -> Option<String> {
    None
}

/// The shapes of the day and night layer.
#[must_use]
pub fn light_shapes(
    _camera: &Camera,
    _areas: &[LightArea],
    _palette: Palette,
    _scale: f64,
) -> Vec<PictureShape> {
    Vec::new()
}

/// Whether nothing on the screen is darker than day.
#[must_use]
pub fn all_day(_camera: &Camera, _areas: &[LightArea]) -> bool {
    false
}

/// Puts the shapes of the layers over the land and water of a picture and under its names.
pub fn put_over(picture: &mut ChartPicture, shapes: Vec<PictureShape>) {
    let _ = (picture, shapes);
}

/// The lines of the card of a place with the time zone layer on.
#[must_use]
pub fn zone_card(
    _zone: &str,
    _at: i64,
    _offset: i32,
    _clock: i32,
    _change: Option<ZoneChange>,
) -> Vec<String> {
    Vec::new()
}

/// The lines of the card of a place with the day and night layer on; `offset` is the clock's.
#[must_use]
pub fn light_card(
    _light: Daylight,
    _next: Option<(SunEventKind, i64)>,
    _offset: i32,
) -> Vec<String> {
    Vec::new()
}

#[cfg(test)]
mod tests;
