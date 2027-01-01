//! The lanes of the time slider (SPEC-0311): which there are, what they read and what they draw.
//! No UI: a screen draws the paths and writes the texts given here.

use engine_api::{ForecastRead, ForecastSample, Position, TideRead};

/// A lane's height in logical pixels.
pub const LANE_HEIGHT: f64 = 44.0;

/// What a lane is of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LaneKind {
    /// Wind at 10 m.
    Wind,
    /// Waves.
    Waves,
    /// Current or tidal stream.
    Current,
    /// Height of the tide.
    Tide,
}

/// How a lane is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Drawing {
    /// Wind barbs.
    Barbs,
    /// A curve of the amount.
    Curve,
    /// Arrows.
    Arrows,
}

/// The lanes of one screen, in order.
#[derive(Debug, Clone)]
pub struct Lanes {
    shown: Vec<(LaneKind, Drawing)>,
}

impl Default for Lanes {
    fn default() -> Self {
        Self::new()
    }
}

impl Lanes {
    /// The lanes at start.
    #[must_use]
    pub fn new() -> Self {
        Self { shown: Vec::new() }
    }

    /// The lanes, in order.
    #[must_use]
    pub fn shown(&self) -> &[(LaneKind, Drawing)] {
        &self.shown
    }

    /// Removes the lane, or adds it at the end when it is not there.
    pub fn toggle(&mut self, _kind: LaneKind) {}

    /// Draws the lane the other way.
    pub fn next_drawing(&mut self, _kind: LaneKind) {}
}

/// The times a ruler's lanes are read at.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Times {
    /// The ruler's ends.
    pub first: i64,
    /// Its later end.
    pub last: i64,
    /// The view time.
    pub view: i64,
    /// Where symbols are drawn.
    pub symbols: Vec<i64>,
    /// Every time to read, in order and once each.
    pub all: Vec<i64>,
}

impl Times {
    /// The times for a ruler from `first` to `last`, `width` pixels wide, looked at at `view`.
    #[must_use]
    pub fn new(first: i64, last: i64, view: i64, _width: f64) -> Self {
        Self {
            first,
            last,
            view,
            ..Self::default()
        }
    }
}

/// A tide or stream station and what it predicts.
#[derive(Debug, Clone, PartialEq)]
pub struct Station {
    /// Its name.
    pub name: String,
    /// Nautical miles from the place.
    pub distance: f64,
    /// The direction a stream floods towards, radians from true north; 0 for heights.
    pub flood: f64,
    /// The datum of heights.
    pub datum: Option<String>,
    /// The credit its source requires.
    pub attribution: Option<String>,
    /// One value for each of [`Times::all`].
    pub values: Vec<f64>,
}

/// What was read at a place.
#[derive(Debug, Clone, Default)]
pub struct Data {
    /// For each of [`Times::all`], what each dataset says.
    pub forecasts: Vec<Vec<ForecastSample>>,
    /// The nearest tide station.
    pub tide: Option<Station>,
    /// The nearest stream station.
    pub stream: Option<Station>,
    /// Why the forecasts were not read.
    pub forecasts_unread: Option<String>,
    /// Why the tide stations were not read.
    pub tides_unread: Option<String>,
}

/// Reads what the lanes need at a place.
#[must_use]
pub fn read(
    _forecasts: &dyn ForecastRead,
    _tides: &dyn TideRead,
    _at: Position,
    _times: &Times,
) -> Data {
    Data::default()
}

/// The place the lanes are read at, in words.
#[must_use]
pub fn place(_at: Position) -> String {
    String::new()
}

/// The width of the column that holds the lanes' names in a window `width` logical pixels wide.
#[must_use]
pub fn gutter(_width: f64) -> f64 {
    0.0
}

/// What a screen writes and draws for one lane. Paths are SVG path commands in the lane's own
/// pixels, [`LANE_HEIGHT`] high.
#[derive(Debug, Clone, PartialEq)]
pub struct LaneFace {
    /// What it is of.
    pub kind: LaneKind,
    /// How it is drawn.
    pub drawing: Drawing,
    /// What it is of, in words.
    pub name: &'static str,
    /// The value at the view time.
    pub value: String,
    /// Whose data, and how old or how far.
    pub source: String,
    /// The credit to give.
    pub credit: String,
    /// The curve.
    pub curve: String,
    /// Lines of symbols.
    pub lines: String,
    /// Filled parts of symbols.
    pub fills: String,
    /// What is written under symbols, and where.
    pub numbers: Vec<(f64, String)>,
    /// The parts past the forecast's ends, from and to.
    pub hatched: Vec<(f64, f64)>,
}

/// What to draw of the lanes on a ruler `width` pixels wide, when now is `now`.
#[must_use]
pub fn faces(
    _lanes: &Lanes,
    _data: &Data,
    _times: &Times,
    _now: i64,
    _width: f64,
) -> Vec<LaneFace> {
    Vec::new()
}

#[cfg(test)]
mod tests;
