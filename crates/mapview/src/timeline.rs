//! The time slider (SPEC-0310): which time a screen looks at, how input changes it, and the marks
//! of its ruler. No UI: a screen draws what this gives.

mod calendar;

pub use calendar::{clock, date, distance};

/// An hour, in the milliseconds every time here is counted in (since 1970 UTC).
pub const HOUR: i64 = 3_600_000;
/// A day.
pub const DAY: i64 = 24 * HOUR;

/// How long a span the ruler shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Zoom {
    /// Six hours.
    Hours6,
    /// One day.
    #[default]
    Day,
    /// Three days.
    Days3,
    /// Ten days.
    Days10,
    /// One year.
    Year,
}

/// A mark of the ruler.
#[derive(Debug, Clone, PartialEq)]
pub struct Tick {
    /// Where, in the ruler's pixels from its left.
    pub x: f64,
    /// What is written under it.
    pub label: String,
    /// Whether it starts a day, or a year on the year span.
    pub major: bool,
}

/// One screen's slider. Every time is `now`, the engine's date, when none is chosen; nothing can be
/// chosen while there is no date.
#[derive(Debug, Default)]
pub struct Timeline {
    zoom: Zoom,
}

impl Timeline {
    /// A slider that follows now, open, on a span of one day.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The span shown.
    #[must_use]
    pub fn zoom(&self) -> Zoom {
        self.zoom
    }

    /// Whether the view time is now.
    #[must_use]
    pub fn is_live(&self) -> bool {
        true
    }

    /// Whether the slider is unfolded.
    #[must_use]
    pub fn is_open(&self) -> bool {
        true
    }

    /// Whether the slider is kept unfolded.
    #[must_use]
    pub fn is_pinned(&self) -> bool {
        false
    }

    /// The view time.
    #[must_use]
    pub fn view(&self, now: i64) -> i64 {
        now
    }

    /// Returns to now.
    pub fn go_live(&mut self) {}

    /// Starts a drag of the ruler.
    pub fn press(&mut self, _now: Option<i64>) {}

    /// Drags the ruler, `dx` pixels from where the drag started, on a ruler `width` pixels wide.
    pub fn drag(&mut self, _dx: f64, _width: f64, _now: Option<i64>) {}

    /// Chooses the time under `x` of a ruler `width` pixels wide.
    pub fn tap(&mut self, _x: f64, _width: f64, _now: Option<i64>) {}

    /// Moves by the step of the zoom, later or earlier.
    pub fn step(&mut self, _later: bool, _now: Option<i64>) {}

    /// Shows a shorter span.
    pub fn zoom_in(&mut self) {}

    /// Shows a longer span.
    pub fn zoom_out(&mut self) {}

    /// Starts a pinch.
    pub fn pinch_start(&mut self) {}

    /// `ratio` is how far apart the fingers are, over how far they began.
    pub fn pinch(&mut self, _ratio: f64) {}

    /// Unfolds the slider.
    pub fn unfold(&mut self) {}

    /// Folds it to a pill.
    pub fn fold(&mut self) {}

    /// Keeps it unfolded, or no longer.
    pub fn toggle_pin(&mut self) {}

    /// Nothing has touched the slider for [`IDLE_SECONDS`].
    pub fn idle(&mut self) {}

    /// The marks of a ruler `width` pixels wide, in a zone `offset` seconds ahead of UTC at each
    /// instant.
    #[must_use]
    pub fn ruler(&self, _width: f64, _now: i64, _offset: &dyn Fn(i64) -> i32) -> Vec<Tick> {
        Vec::new()
    }
}

/// How long without input before the slider folds by itself.
pub const IDLE_SECONDS: u64 = 8;

#[cfg(test)]
mod tests;
