//! The time slider (SPEC-0310): which time a screen looks at, how input changes it, and the marks
//! of its ruler. No UI: a screen draws what this gives.

mod calendar;
pub mod lanes;
pub mod light;
mod marks;

pub use calendar::{clock, date, distance};
use engine_api::offset_label;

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

/// The view time lies this far along the ruler.
pub const PLAYHEAD: f64 = 1.0 / 3.0;
/// No time further than this from now can be chosen.
const REACH: i64 = 366 * DAY;
/// The logical pixels a wheel reports for one notch.
const NOTCH: f64 = 60.0;
/// A time closer to now than this part of the span is now.
const SNAP: i64 = 150;
/// How much further apart, or closer, two fingers get for each change of span.
const PINCH: f64 = 1.5;
/// The least distance between two marks of hours or days, in pixels: a date fits twice.
const APART: f64 = 90.0;
/// The least distance between two marks of months, whose names are three letters.
const MONTHS_APART: f64 = 50.0;

const ZOOMS: [Zoom; 5] = [
    Zoom::Hours6,
    Zoom::Day,
    Zoom::Days3,
    Zoom::Days10,
    Zoom::Year,
];

impl Zoom {
    /// The time from one end of the ruler to the other.
    #[must_use]
    pub fn span(self) -> i64 {
        match self {
            Self::Hours6 => 6 * HOUR,
            Self::Day => DAY,
            Self::Days3 => 3 * DAY,
            Self::Days10 => 10 * DAY,
            Self::Year => 365 * DAY,
        }
    }

    /// How far a step button moves.
    #[must_use]
    pub fn step(self) -> i64 {
        match self {
            Self::Hours6 => HOUR / 4,
            Self::Day => HOUR,
            Self::Days3 => 3 * HOUR,
            Self::Days10 => 12 * HOUR,
            Self::Year => 7 * DAY,
        }
    }

    /// The span in words.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Hours6 => "6 h",
            Self::Day => "1 day",
            Self::Days3 => "3 days",
            Self::Days10 => "10 days",
            Self::Year => "1 year",
        }
    }

    /// The zoom `by` places longer, or shorter when negative, and no further than there is.
    fn moved(self, by: i32) -> Self {
        let here = ZOOMS.iter().position(|zoom| *zoom == self).unwrap_or(0);
        let there = i32::try_from(here)
            .unwrap_or(0)
            .saturating_add(by)
            .clamp(0, 4);
        ZOOMS[usize::try_from(there).unwrap_or(0)]
    }
}

/// What a screen writes and marks for its slider.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Face {
    /// The time now, or that the date is unknown.
    pub now: String,
    /// How far the zone is from UTC now.
    pub zone: String,
    /// The view time's date and time; empty while it is now.
    pub view: String,
    /// How far it is from now, and the same instant in UTC; empty while it is now.
    pub away: String,
    /// The ruler's marks.
    pub ticks: Vec<Tick>,
    /// The time now without the word, for where there is no room for more.
    pub clock: String,
    /// How far the view time is from now; empty when it is now.
    pub distance: String,
}

/// One screen's slider. Every time is `now`, the engine's date, when none is chosen; nothing can be
/// chosen while there is no date.
#[derive(Debug)]
pub struct Timeline {
    /// The time chosen; none follows now.
    chosen: Option<i64>,
    zoom: Zoom,
    open: bool,
    pinned: bool,
    /// The view time where the drag under way started.
    drag: Option<i64>,
    /// The zoom where the pinch under way started.
    pinch: Zoom,
    /// The time chosen before the finger last down, until it is settled.
    before: Option<Option<i64>>,
    /// How far the wheel has turned towards its next notch.
    turned: f64,
}

impl Default for Timeline {
    fn default() -> Self {
        Self {
            chosen: None,
            zoom: Zoom::default(),
            open: true,
            pinned: false,
            drag: None,
            pinch: Zoom::default(),
            before: None,
            turned: 0.0,
        }
    }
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
        self.chosen.is_none()
    }

    /// Whether the slider is unfolded.
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Whether the slider is kept unfolded.
    #[must_use]
    pub fn is_pinned(&self) -> bool {
        self.pinned
    }

    /// The view time.
    #[must_use]
    pub fn view(&self, now: i64) -> i64 {
        self.chosen.unwrap_or(now)
    }

    /// Returns to now.
    pub fn go_live(&mut self) {
        self.chosen = None;
        self.drag = None;
        self.before = None;
    }

    fn choose(&mut self, time: i64, now: i64) {
        let time = time.clamp(now.saturating_sub(REACH), now.saturating_add(REACH));
        let close = time.abs_diff(now) <= (self.zoom.span() / SNAP).unsigned_abs();
        self.chosen = (!close).then_some(time);
    }

    /// The time that `pixels` of a ruler `width` pixels wide stand for; none for a ruler or a
    /// distance that is no number.
    fn duration(&self, pixels: f64, width: f64) -> Option<i64> {
        let part = pixels / width;
        // The cast holds: a part this small is far inside what an i64 counts.
        #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
        let time = (part.clamp(-1e6, 1e6) * self.zoom.span() as f64).round() as i64;
        (width > 0.0 && part.is_finite()).then_some(time)
    }

    /// Ends the drag.
    pub fn release(&mut self) {
        self.drag = None;
    }

    /// What was done to the time by the finger last down is kept: no pinch follows it now.
    pub fn settle(&mut self) {
        self.before = None;
    }

    /// Turns a wheel by `delta` logical pixels, away from the user to show a shorter span.
    pub fn wheel(&mut self, delta: f64) {
        if !delta.is_finite() {
            return;
        }
        // A turn back starts from nothing.
        if delta * self.turned < 0.0 {
            self.turned = 0.0;
        }
        self.turned += delta;
        if self.turned >= NOTCH {
            self.zoom_in();
            self.turned = 0.0;
        } else if self.turned <= -NOTCH {
            self.zoom_out();
            self.turned = 0.0;
        }
    }

    /// Starts a drag of the ruler.
    pub fn press(&mut self, now: Option<i64>) {
        self.drag = now.map(|now| self.view(now));
        self.before = Some(self.chosen);
    }

    /// Drags the ruler, `dx` pixels from where the drag started, on a ruler `width` pixels wide.
    pub fn drag(&mut self, dx: f64, width: f64, now: Option<i64>) {
        if let (Some(from), Some(now), Some(moved)) = (self.drag, now, self.duration(dx, width)) {
            self.choose(from.saturating_sub(moved), now);
        }
    }

    /// Chooses the time under `x` of a ruler `width` pixels wide.
    pub fn tap(&mut self, x: f64, width: f64, now: Option<i64>) {
        if let (Some(now), Some(ahead)) = (now, self.duration(x - width * PLAYHEAD, width)) {
            self.choose(self.view(now).saturating_add(ahead), now);
        }
    }

    /// Moves by the step of the zoom, later or earlier.
    pub fn step(&mut self, later: bool, now: Option<i64>) {
        if let Some(now) = now {
            self.before = None;
            let step = self.zoom.step();
            let step = if later { step } else { -step };
            // A step is never lost to the snap to now: it is longer than that reaches.
            self.choose(self.view(now).saturating_add(step), now);
        }
    }

    /// Shows a shorter span.
    pub fn zoom_in(&mut self) {
        self.zoom = self.zoom.moved(-1);
    }

    /// Shows a longer span.
    pub fn zoom_out(&mut self) {
        self.zoom = self.zoom.moved(1);
    }

    /// Starts a pinch.
    pub fn pinch_start(&mut self) {
        self.pinch = self.zoom;
        self.drag = None;
        // The first finger of a pinch may have come down on the ruler, which is no tap.
        if let Some(chosen) = self.before.take() {
            self.chosen = chosen;
        }
    }

    /// `ratio` is how far apart the fingers are, over how far they began.
    pub fn pinch(&mut self, ratio: f64) {
        if ratio.is_finite() && ratio > 0.0 {
            // Fingers apart show a shorter span. Five spans: four changes at most.
            #[allow(clippy::cast_possible_truncation)]
            let changes = (ratio.ln() / PINCH.ln()).clamp(-4.0, 4.0).trunc() as i32;
            self.zoom = self.pinch.moved(-changes);
        }
    }

    /// Unfolds the slider.
    pub fn unfold(&mut self) {
        self.open = true;
    }

    /// Folds it to a pill.
    pub fn fold(&mut self) {
        self.open = false;
        self.drag = None;
    }

    /// Keeps it unfolded, or no longer.
    pub fn toggle_pin(&mut self) {
        self.pinned = !self.pinned;
    }

    /// Nothing has touched the slider for [`IDLE_SECONDS`].
    pub fn idle(&mut self) {
        if self.is_live() && !self.pinned && self.drag.is_none() {
            self.open = false;
        }
    }

    /// The times the lanes of a ruler `width` pixels wide are read at; none without a date.
    #[must_use]
    pub fn times(&self, width: f64, now: Option<i64>) -> Option<lanes::Times> {
        let view = self.view(now?);
        let span = self.zoom.span();
        let first = view.saturating_sub(span / 3);
        Some(lanes::Times::new(
            first,
            first.saturating_add(span),
            view,
            width,
        ))
    }

    /// What to write and mark on a ruler `width` pixels wide, in a zone `offset` seconds ahead
    /// of UTC at each instant.
    #[must_use]
    pub fn face(&self, width: f64, now: Option<i64>, offset: &dyn Fn(i64) -> i32) -> Face {
        let Some(now) = now else {
            return Face {
                now: "Date unknown".to_owned(),
                clock: "Date unknown".to_owned(),
                ..Face::default()
            };
        };
        let mut face = Face {
            now: format!("Now {}", clock(now, offset(now))),
            clock: clock(now, offset(now)),
            zone: offset_label(offset(now)),
            ticks: self.ruler(width, now, offset),
            ..Face::default()
        };
        if let Some(view) = self.chosen {
            face.view = format!("{} {}", date(view, offset(view)), clock(view, offset(view)));
            face.distance = distance(view, now);
            face.away = format!("{} · {} UTC", distance(view, now), clock(view, 0));
        }
        face
    }

    /// The marks of a ruler `width` pixels wide, in a zone `offset` seconds ahead of UTC at each
    /// instant.
    #[must_use]
    pub fn ruler(&self, width: f64, now: i64, offset: &dyn Fn(i64) -> i32) -> Vec<Tick> {
        if !(width.is_finite() && width > 0.0) {
            return Vec::new();
        }
        let span = self.zoom.span();
        #[allow(clippy::cast_precision_loss)]
        let scale = width / span as f64;
        // The ends of the ruler: the view time lies a third along it.
        let first = self.view(now).saturating_sub(span / 3);
        let last = first.saturating_add(span);
        #[allow(clippy::cast_precision_loss)]
        let x = |time: i64| time.saturating_sub(first) as f64 * scale;
        marks::marks(first, last, scale, offset)
            .into_iter()
            .map(|(time, label, major)| Tick {
                x: x(time),
                label,
                major,
            })
            .collect()
    }
}

/// How long without input before the slider folds by itself.
pub const IDLE_SECONDS: u64 = 8;

#[cfg(test)]
mod tests;
