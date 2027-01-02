//! The lanes of the time slider (SPEC-0313): which there are, what they read and what they draw.
//! No UI: a screen draws the paths and writes the texts given here.

mod paths;
mod sky;

use engine_api::{
    Amount, Area, ForecastQuality, ForecastRead, ForecastSample, Measure, Position, Sampled,
    Source, SunEvents, TideEvent, TideEventKind, TideKind, TideRead, TideStation, WaterProduct,
    WaterRun, When,
};

use super::{DAY, HOUR, clock};
use paths::Pen;

/// A lane's height in logical pixels.
pub const LANE_HEIGHT: f64 = 44.0;
/// A window this wide has a column for the lanes' names.
const WIDE: f64 = 900.0;
/// That column's width.
const GUTTER: f64 = 188.0;
/// The least distance between two symbols, in logical pixels.
const SYMBOLS_APART: f64 = 70.0;
/// About the distance between two points of a curve.
const POINTS_APART: f64 = 8.0;
/// With points further apart than this, a curve no longer shows each tide.
const TIDE_STEP: i64 = 3 * HOUR;
/// How far a tide or stream station may be, in nautical miles.
const STATION_REACH: f64 = 20.0;
/// Water under this, in knots, is weak: the lane of a stream is shaded.
const WEAK: f64 = 0.5;
/// The least distance between two marked turns, in logical pixels.
const MARKS_APART: f64 = 50.0;
/// How far down the lane the words of a high water are, under its peak.
const UNDER: f64 = 24.0;
/// Those of a low water, over its trough.
const OVER: f64 = 8.0;
/// Those of a slack, among the speeds under the arrows.
const SPEEDS: f64 = 30.0;
/// The room a mark takes on each side of its turn, which no speed enters.
const MARK_ROOM: f64 = 35.0;
/// Metres per second of one knot.
const KNOT: f64 = 1852.0 / 3600.0;
/// Metres of one nautical mile.
const MILE: f64 = 1852.0;
/// A current slower than this, in knots, is slack.
const SLACK: f64 = 0.2;
/// How long after the view time a tide is read again, to say which way it goes.
const LATER: i64 = 10 * MINUTE;
const MINUTE: i64 = 60_000;

const STEPS: [i64; 17] = [
    MINUTE,
    2 * MINUTE,
    5 * MINUTE,
    10 * MINUTE,
    15 * MINUTE,
    30 * MINUTE,
    HOUR,
    2 * HOUR,
    3 * HOUR,
    6 * HOUR,
    12 * HOUR,
    DAY,
    2 * DAY,
    5 * DAY,
    10 * DAY,
    30 * DAY,
    60 * DAY,
];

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
    /// Cloud, rain, snow and fog.
    Sky,
}

impl LaneKind {
    /// Every kind, in the order they are offered.
    pub const ALL: [Self; 5] = [
        Self::Wind,
        Self::Waves,
        Self::Current,
        Self::Tide,
        Self::Sky,
    ];

    /// Its name.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Wind => "Wind",
            Self::Waves => "Waves",
            Self::Current => "Current",
            Self::Tide => "Tide",
            Self::Sky => "Sky",
        }
    }

    /// The ways to draw it, the first of which is the usual one.
    #[must_use]
    pub fn drawings(self) -> &'static [Drawing] {
        match self {
            Self::Wind => &[Drawing::Barbs, Drawing::Curve],
            Self::Waves => &[Drawing::Curve, Drawing::Arrows],
            Self::Current => &[Drawing::Arrows, Drawing::Curve],
            Self::Tide => &[Drawing::Curve],
            Self::Sky => &[Drawing::Icons, Drawing::Curve],
        }
    }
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
    /// Icons of the sky.
    Icons,
}

impl Drawing {
    /// Its name.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Barbs => "Barbs",
            Self::Curve => "Curve",
            Self::Arrows => "Arrows",
            Self::Icons => "Icons",
        }
    }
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
        let mut lanes = Self { shown: Vec::new() };
        for kind in [LaneKind::Wind, LaneKind::Waves, LaneKind::Tide] {
            lanes.toggle(kind);
        }
        lanes
    }

    /// The lanes, in order.
    #[must_use]
    pub fn shown(&self) -> &[(LaneKind, Drawing)] {
        &self.shown
    }

    /// Whether there is a lane of this kind.
    #[must_use]
    pub fn has(&self, kind: LaneKind) -> bool {
        self.shown.iter().any(|(shown, _)| *shown == kind)
    }

    /// Removes the lane, or adds it at the end when it is not there.
    pub fn toggle(&mut self, kind: LaneKind) {
        if self.has(kind) {
            self.shown.retain(|(shown, _)| *shown != kind);
        } else if let Some(&usual) = kind.drawings().first() {
            self.shown.push((kind, usual));
        }
    }

    /// Draws the lane the other way.
    pub fn next_drawing(&mut self, kind: LaneKind) {
        for (shown, drawing) in &mut self.shown {
            if *shown == kind {
                let ways = kind.drawings();
                let here = ways.iter().position(|way| way == drawing).unwrap_or(0);
                if let Some(&next) = ways.get((here + 1) % ways.len()) {
                    *drawing = next;
                }
            }
        }
    }
}

/// The times a ruler's lanes are read at.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Times {
    /// The ruler's earlier end.
    pub first: i64,
    /// Its later end.
    pub last: i64,
    /// The view time.
    pub view: i64,
    /// Where symbols are drawn.
    pub symbols: Vec<i64>,
    /// Every time to read, in order and once each.
    pub all: Vec<i64>,
    /// The time between two points of a curve.
    step: i64,
    /// The time between two symbols.
    symbol_step: i64,
}

/// The round times of UTC from `first` to `last`, `step` apart.
fn round(first: i64, last: i64, step: i64) -> impl Iterator<Item = i64> {
    let from = first.div_euclid(step).saturating_mul(step);
    let from = if from < first { from + step } else { from };
    (0_i64..)
        .map(move |n| from.saturating_add(n.saturating_mul(step)))
        .take_while(move |&time| time <= last)
        .take(2_000)
}

impl Times {
    /// The times for a ruler from `first` to `last`, `width` pixels wide, looked at at `view`.
    #[must_use]
    pub fn new(first: i64, last: i64, view: i64, width: f64) -> Self {
        let mut times = Self {
            first,
            last,
            view,
            ..Self::default()
        };
        if !(width.is_finite() && width > 0.0 && last > first) {
            return times;
        }
        // The least round step whose times lie at least `pixels` apart.
        let step = |pixels: f64| {
            #[allow(clippy::cast_precision_loss)]
            let least = (last - first) as f64 * pixels / width;
            #[allow(clippy::cast_precision_loss)]
            let enough = |step: &i64| *step as f64 >= least;
            STEPS.into_iter().find(enough).unwrap_or(60 * DAY)
        };
        times.symbol_step = step(SYMBOLS_APART);
        times.symbols = round(first, last, times.symbol_step).collect();
        times.step = step(POINTS_APART);
        times.all = round(first, last, times.step)
            .chain(times.symbols.iter().copied())
            .chain([first, last, view, view.saturating_add(LATER)])
            .collect();
        times.all.sort_unstable();
        times.all.dedup();
        times
    }

    fn at(&self, time: i64) -> Option<usize> {
        self.all.binary_search(&time).ok()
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
    /// Its turns, in order, from the ruler's start to a day after its end.
    pub events: Vec<TideEvent>,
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
    /// Whether the place is south of the equator, where barbs are feathered the other way.
    pub south: bool,
    /// Why the forecasts were not read.
    pub forecasts_unread: Option<String>,
    /// Why the tide stations were not read.
    pub tides_unread: Option<String>,
    /// The sun's changes at the place over the ruler, for the moon of the sky lane.
    pub sun: Option<SunEvents>,
}

/// The area that holds every place within reach of `at`.
fn around(at: Position) -> Area {
    let (latitude, longitude) = (at.latitude_degrees(), at.longitude_degrees());
    let down = STATION_REACH / 60.0 * 1.1;
    let across = down / latitude.to_radians().cos().max(0.01);
    let wrapped = |degrees: f64| (degrees + 180.0).rem_euclid(360.0) - 180.0;
    let (west, east) = if across >= 180.0 {
        (-180.0, 180.0)
    } else {
        (wrapped(longitude - across), wrapped(longitude + across))
    };
    Area {
        south: (latitude - down).max(-90.0),
        north: (latitude + down).min(90.0),
        west,
        east,
    }
}

/// The nearest station within reach that `wanted` takes, with what it predicts.
fn nearest(
    tides: &dyn TideRead,
    stations: &[TideStation],
    at: Position,
    times: &[When],
    turns: Option<(When, When)>,
    wanted: fn(TideKind) -> bool,
) -> Result<Option<Station>, String> {
    let found = stations
        .iter()
        // A curve needs a station with constants of its own (SPEC-0342).
        .filter(|station| wanted(station.kind) && station.reference.is_none())
        .map(|station| {
            let away = geodesy::geodesic::inverse(at, station.position).distance;
            (away.metres() / MILE, station)
        })
        .filter(|(distance, _)| *distance <= STATION_REACH)
        .min_by(|a, b| a.0.total_cmp(&b.0));
    let Some((distance, station)) = found else {
        return Ok(None);
    };
    let prediction = tides
        .predict(&station.id, times)
        .map_err(|error| error.to_string())?;
    // A station whose turns cannot be given is still drawn.
    let events = turns
        .and_then(|(from, to)| tides.events(&station.id, &from, &to).ok())
        .map_or_else(Vec::new, |found| found.events);
    Ok(Some(Station {
        name: station.name.clone(),
        distance,
        flood: match station.kind {
            TideKind::Stream { flood, .. } => flood,
            TideKind::Height => 0.0,
        },
        datum: station.datum.clone(),
        attribution: station.attribution.clone(),
        values: prediction.values,
        events,
    }))
}

/// Reads what the lanes need at a place.
#[must_use]
pub fn read(
    forecasts: &dyn ForecastRead,
    tides: &dyn TideRead,
    at: Position,
    times: &Times,
) -> Data {
    let mut data = Data {
        south: at.latitude_degrees() < 0.0,
        ..Data::default()
    };
    let instants: Vec<When> = times.all.iter().map(|&time| When::Utc(time)).collect();
    let asked: Vec<(Position, When)> = instants.iter().map(|when| (at, when.clone())).collect();
    match forecasts.sample(&asked) {
        Ok(samples) => data.forecasts = samples,
        Err(error) => data.forecasts_unread = Some(error.to_string()),
    }
    let stations = match tides.stations(around(at)) {
        Ok(stations) => stations,
        Err(error) => {
            data.tides_unread = Some(error.to_string());
            return data;
        }
    };
    // Turns are marked only where a curve shows them, and looked for a day further for the next.
    let turns = (times.step <= TIDE_STEP).then(|| {
        let after = times.last.saturating_add(DAY);
        (When::Utc(times.first), When::Utc(after))
    });
    let height = |kind| matches!(kind, TideKind::Height);
    let stream = |kind| matches!(kind, TideKind::Stream { .. });
    match nearest(tides, &stations, at, &instants, turns.clone(), height) {
        Ok(found) => data.tide = found,
        Err(why) => data.tides_unread = Some(why),
    }
    match nearest(tides, &stations, at, &instants, turns, stream) {
        Ok(found) => data.stream = found,
        Err(why) => data.tides_unread = Some(why),
    }
    data
}

impl Data {
    /// Whether a station turned after `from` and by `to`: what was read for `from` then names a
    /// turn that has passed.
    #[must_use]
    pub fn turned(&self, from: i64, to: i64) -> bool {
        [&self.tide, &self.stream]
            .into_iter()
            .flatten()
            .flat_map(|station| &station.events)
            .any(|event| event.time > from && event.time <= to)
    }
}

/// The place the lanes are read at, in words.
#[must_use]
pub fn place(at: Position) -> String {
    let (latitude, longitude) = (at.latitude_degrees(), at.longitude_degrees());
    format!(
        "Map centre {:.2}° {} {:.2}° {}",
        latitude.abs(),
        if latitude < 0.0 { "S" } else { "N" },
        longitude.abs(),
        if longitude < 0.0 { "W" } else { "E" },
    )
}

/// The width of the column that holds the lanes' names in a window `width` logical pixels wide.
#[must_use]
pub fn gutter(width: f64) -> f64 {
    if width >= WIDE { GUTTER } else { 0.0 }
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
    /// What the forecast does not say and a reader might take it to.
    pub note: String,
    /// The curve.
    pub curve: String,
    /// Lines of symbols.
    pub lines: String,
    /// Filled parts of symbols.
    pub fills: String,
    /// The lines of suns and moons.
    pub sun: String,
    /// Those of rain and snow.
    pub wet: String,
    /// What is written under symbols, and where.
    pub numbers: Vec<(f64, String)>,
    /// The parts past the forecast's ends, from and to.
    pub hatched: Vec<(f64, f64)>,
    /// Lines where the water rises or floods.
    pub up: String,
    /// Lines where it falls or ebbs.
    pub down: String,
    /// The area under a rising curve.
    pub up_fill: String,
    /// The area under a falling one.
    pub down_fill: String,
    /// The turns marked: where, their words and how far down the lane they are written.
    pub marks: Vec<(f64, String, f64)>,
    /// The parts where a stream is weak, from and to.
    pub weak: Vec<(f64, f64)>,
}

impl LaneFace {
    fn empty(kind: LaneKind, drawing: Drawing) -> Self {
        Self {
            kind,
            drawing,
            name: kind.name(),
            value: String::new(),
            source: String::new(),
            credit: String::new(),
            note: String::new(),
            curve: String::new(),
            lines: String::new(),
            fills: String::new(),
            sun: String::new(),
            wet: String::new(),
            numbers: Vec::new(),
            hatched: Vec::new(),
            up: String::new(),
            down: String::new(),
            up_fill: String::new(),
            down_fill: String::new(),
            marks: Vec::new(),
            weak: Vec::new(),
        }
    }
}

/// What to draw of the lanes on a ruler `width` pixels wide, when now is `now`.
#[must_use]
pub fn faces(
    lanes: &Lanes,
    data: &Data,
    times: &Times,
    now: i64,
    width: f64,
    offset: &dyn Fn(i64) -> i32,
) -> Vec<LaneFace> {
    if times.all.is_empty() {
        return Vec::new();
    }
    let ruler = Ruler {
        times,
        width,
        offset,
    };
    lanes
        .shown()
        .iter()
        .map(|&(kind, drawing)| {
            let mut face = LaneFace::empty(kind, drawing);
            match kind {
                LaneKind::Tide => tide(&mut face, data, &ruler),
                LaneKind::Current => {
                    let valued = forecast(&mut face, data, &ruler, now, Measure::Current);
                    // A forecast with nothing on the ruler gives way to a station that has.
                    if !valued {
                        if data.stream.is_some() {
                            face = LaneFace::empty(kind, drawing);
                        }
                        stream(&mut face, data, &ruler);
                    }
                }
                LaneKind::Wind => {
                    forecast(&mut face, data, &ruler, now, Measure::Wind);
                }
                LaneKind::Waves => {
                    forecast(&mut face, data, &ruler, now, Measure::WaveHeight);
                }
                LaneKind::Sky => sky::fill(&mut face, data, &ruler, now),
            }
            face
        })
        .collect()
}

struct Ruler<'a> {
    times: &'a Times,
    width: f64,
    /// Seconds the display zone is ahead of UTC at an instant.
    offset: &'a dyn Fn(i64) -> i32,
}

impl Ruler<'_> {
    fn x(&self, time: i64) -> f64 {
        #[allow(clippy::cast_precision_loss)]
        let part = (time - self.times.first) as f64 / (self.times.last - self.times.first) as f64;
        part * self.width
    }

    /// The symbols that have a value: where they are and the value.
    fn symbols<T>(&self, at: impl Fn(usize) -> Option<T>) -> Vec<(f64, T)> {
        self.times
            .symbols
            .iter()
            .filter_map(|&time| Some((self.x(time), at(self.times.at(time)?)?)))
            .collect()
    }

    fn point(&self, index: usize, value: f64, low: f64, high: f64) -> (f64, f64) {
        let part = ((value - low) / (high - low)).clamp(0.0, 1.0);
        let time = self
            .times
            .all
            .get(index)
            .copied()
            .unwrap_or(self.times.first);
        (self.x(time), 4.0 + (1.0 - part) * (LANE_HEIGHT - 8.0))
    }

    /// The curve in two colours, each part with the area between it and the height `base`:
    /// the parts that `up` says of two neighbouring values, and the others.
    fn colour(
        &self,
        face: &mut LaneFace,
        (low, high): (f64, f64),
        base: f64,
        at: impl Fn(usize) -> Option<f64>,
        up: impl Fn(f64, f64) -> bool,
    ) {
        let mut lines = [Pen::default(), Pen::default()];
        let mut fills = [Pen::default(), Pen::default()];
        // The part under way: its colour and where it was last.
        let mut run: Option<(usize, (f64, f64))> = None;
        let close = |fills: &mut [Pen; 2], run: Option<(usize, (f64, f64))>| {
            if let Some((colour, last)) = run {
                fills[colour].line_to((last.0, base));
                fills[colour].close();
            }
        };
        for index in 1..self.times.all.len() {
            let (Some(a), Some(b)) = (at(index - 1), at(index)) else {
                close(&mut fills, run.take());
                continue;
            };
            let colour = usize::from(!up(a, b));
            let from = self.point(index - 1, a, low, high);
            let to = self.point(index, b, low, high);
            if run.is_none_or(|(old, _)| old != colour) {
                close(&mut fills, run);
                lines[colour].move_to(from);
                fills[colour].move_to((from.0, base));
                fills[colour].line_to(from);
            }
            lines[colour].line_to(to);
            fills[colour].line_to(to);
            run = Some((colour, to));
        }
        close(&mut fills, run);
        let [first, second] = lines;
        (face.up, face.down) = (first.into_commands(), second.into_commands());
        let [first, second] = fills;
        (face.up_fill, face.down_fill) = (first.into_commands(), second.into_commands());
    }

    /// Marks the turns on the ruler that `words` has a sign for, keeping them apart.
    fn mark(
        &self,
        face: &mut LaneFace,
        events: &[TideEvent],
        words: fn(TideEventKind) -> Option<(&'static str, f64)>,
    ) {
        let mut last = f64::NEG_INFINITY;
        for event in events {
            let Some((sign, down)) = words(event.kind) else {
                continue;
            };
            let x = self.x(event.time);
            if (self.times.first..=self.times.last).contains(&event.time) && x - last >= MARKS_APART
            {
                let time = clock(event.time, (self.offset)(event.time));
                face.marks.push((x, format!("{sign} {time}"), down));
                last = x;
            }
        }
    }

    /// The next turn after the view time that `name` has a word for, as ` · low 18:00`.
    fn next(
        &self,
        events: &[TideEvent],
        name: fn(TideEventKind) -> Option<&'static str>,
    ) -> String {
        events
            .iter()
            .filter(|event| event.time > self.times.view)
            .find_map(|event| {
                let time = clock(event.time, (self.offset)(event.time));
                let name = name(event.kind)?;
                let dot = if name == "◆" { "" } else { " ·" };
                Some(format!("{dot} {name} {time}"))
            })
            .unwrap_or_default()
    }

    /// The parts where `at` is within [`WEAK`] of zero, the value taken as straight between two
    /// samples: a strong flood and a strong ebb still have slack water between them.
    fn weak(&self, at: impl Fn(usize) -> Option<f64>) -> Vec<(f64, f64)> {
        let mut parts: Vec<(f64, f64)> = Vec::new();
        let mut last: Option<(f64, f64)> = None;
        for (index, &time) in self.times.all.iter().enumerate() {
            if !(self.times.first..=self.times.last).contains(&time) {
                continue;
            }
            let here = at(index).map(|value| (self.x(time), value));
            if let (Some((x0, a)), Some((x1, b))) = (last, here) {
                let change = b - a;
                // How far between the two the value is weak.
                let (from, to) = if change == 0.0 {
                    if a.abs() < WEAK {
                        (0.0, 1.0)
                    } else {
                        (1.0, 0.0)
                    }
                } else {
                    let (low, high) = ((-WEAK - a) / change, (WEAK - a) / change);
                    (low.min(high).max(0.0), low.max(high).min(1.0))
                };
                if from < to {
                    let part = (x0 + from * (x1 - x0), x0 + to * (x1 - x0));
                    match parts.last_mut() {
                        Some(before) if part.0 <= before.1 + 0.001 => before.1 = part.1,
                        _ => parts.push(part),
                    }
                }
            }
            last = here;
        }
        parts
    }

    /// The curve of the values from `low` to `high`, broken where there is none.
    fn curve(&self, low: f64, high: f64, at: impl Fn(usize) -> Option<f64>) -> String {
        let mut pen = Pen::default();
        let mut down = false;
        for (index, &time) in self.times.all.iter().enumerate() {
            match at(index) {
                Some(value) => {
                    let part = ((value - low) / (high - low)).clamp(0.0, 1.0);
                    let point = (self.x(time), 4.0 + (1.0 - part) * (LANE_HEIGHT - 8.0));
                    if down {
                        pen.line_to(point);
                    } else {
                        pen.move_to(point);
                    }
                    down = true;
                }
                None => down = false,
            }
        }
        pen.into_commands()
    }
}

fn compass(radians: f64) -> &'static str {
    const POINTS: [&str; 8] = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"];
    let eighths = (radians / std::f64::consts::FRAC_PI_4)
        .round()
        .rem_euclid(8.0);
    // The cast holds: from 0 to 7.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let eighth = eighths as usize;
    POINTS.get(eighth).copied().unwrap_or("N")
}

fn of(sample: &ForecastSample, measure: Measure) -> Option<&Sampled> {
    sample.values.iter().find(|value| value.measure == measure)
}

/// The dataset a lane takes all its values from: the latest run with a value at the view time,
/// else the latest with one on the ruler, else the latest that has the measure at all.
fn chosen(data: &Data, times: &Times, measure: Measure) -> Option<ForecastSample> {
    let view = times.at(times.view);
    data.forecasts
        .iter()
        .enumerate()
        .flat_map(|(index, samples)| samples.iter().map(move |sample| (index, sample)))
        .filter_map(|(index, sample)| {
            let value = of(sample, measure)?;
            let rank = match value.amount {
                Some(_) if Some(index) == view => 2,
                Some(_) => 1,
                None => 0,
            };
            // Of currents the shallowest, as the chart's arrows take it (SPEC-0277).
            let depth = match &sample.source {
                Source::Water(WaterRun {
                    product: WaterProduct::Current { depth, .. },
                    ..
                }) => *depth,
                _ => 0.0,
            };
            #[allow(clippy::cast_possible_truncation)]
            let shallow = -((depth * 10.0).round() as i64);
            Some(((rank, shallow, sample.source.run(), sample.dataset), sample))
        })
        .max_by_key(|(rank, _)| *rank)
        .map(|(_, sample)| sample.clone())
}

fn age(age: i64) -> String {
    let hours = age.max(0) / HOUR;
    if hours < 48 {
        format!("{hours} h old")
    } else {
        format!("{} d old", hours / 24)
    }
}

fn whose(source: &Source) -> String {
    match source {
        Source::Model(model) => match model.centre {
            7 => "NOAA".to_owned(),
            78 => "DWD".to_owned(),
            84 | 85 => "Météo-France".to_owned(),
            98 => "ECMWF".to_owned(),
            other => format!("Centre {other}"),
        },
        Source::Water(water) => water.area.clone(),
    }
}

/// What a lane says when there is no forecast to take.
fn unread(data: &Data) -> String {
    if data.forecasts_unread.is_some() {
        "cannot be read".to_owned()
    } else {
        "no forecast here".to_owned()
    }
}

/// What a lane says when the dataset it took has no value of `measure` at the view time.
fn absent(view: Option<&ForecastSample>, measure: Measure) -> String {
    match view
        .and_then(|sample| of(sample, measure))
        .map(|v| v.quality)
    {
        Some(ForecastQuality::BeyondHorizon) => "past the forecast".to_owned(),
        _ => "no data here".to_owned(),
    }
}

/// Whose the dataset taken is, how old, and the credit it requires.
fn head(face: &mut LaneFace, chosen: &ForecastSample, now: i64) {
    let old = age(now.saturating_sub(chosen.source.run()));
    // The age comes first before an area's name, which may be long enough to be cut.
    face.source = match chosen.source {
        Source::Model(_) => format!("{} · {old}", whose(&chosen.source)),
        Source::Water(_) => format!("{old} · {}", whose(&chosen.source)),
    };
    face.credit = chosen.source.attribution().unwrap_or_default().to_owned();
}

/// Hatches the parts of the ruler past the forecast's ends, by what `sampled` says of each time.
fn hatch_past<'a>(
    face: &mut LaneFace,
    ruler: &Ruler<'_>,
    sampled: impl Fn(usize) -> Option<&'a Sampled>,
) {
    let times = ruler.times;
    let beyond =
        |index: usize| sampled(index).is_some_and(|s| s.quality == ForecastQuality::BeyondHorizon);
    let mut from = None;
    for (index, &time) in times.all.iter().enumerate() {
        let inside = (times.first..=times.last).contains(&time);
        match (beyond(index) && inside, from) {
            (true, None) => from = Some(ruler.x(time)),
            (false, Some(start)) if inside => {
                face.hatched.push((start, ruler.x(time)));
                from = None;
            }
            _ => {}
        }
    }
    if let Some(start) = from {
        face.hatched.push((start, ruler.width));
    }
}

/// Fills a lane from the forecasts; whether the dataset taken has a value on the ruler.
fn forecast(
    face: &mut LaneFace,
    data: &Data,
    ruler: &Ruler<'_>,
    now: i64,
    measure: Measure,
) -> bool {
    let times = ruler.times;
    let Some(chosen) = chosen(data, times, measure) else {
        face.value = unread(data);
        return false;
    };
    let sampled = |index: usize, measure: Measure| {
        let samples = data.forecasts.get(index)?;
        of(
            samples.iter().find(|s| s.dataset == chosen.dataset)?,
            measure,
        )
        .copied()
    };
    let borrowed = |index: usize| {
        let samples = data.forecasts.get(index)?;
        of(
            samples.iter().find(|s| s.dataset == chosen.dataset)?,
            measure,
        )
    };
    let amount = |index: usize, measure: Measure| sampled(index, measure)?.amount;
    let first_of =
        |index: usize, measures: [Measure; 3]| measures.into_iter().find_map(|m| amount(index, m));
    // The speed or height, and the direction a symbol is turned to.
    let main = |index: usize| -> Option<(f64, Option<f64>)> {
        match amount(index, measure)? {
            Amount::Wind { speed, from } => Some((speed / KNOT, Some(from))),
            Amount::Current { speed, towards } => Some((speed / KNOT, Some(towards))),
            Amount::Number(height) => {
                let from = first_of(
                    index,
                    [
                        Measure::PrimaryWaveDirection,
                        Measure::MeanWaveDirection,
                        Measure::PrimaryWaveDirection,
                    ],
                );
                let travels = match from {
                    Some(Amount::From(from)) => Some(from + std::f64::consts::PI),
                    _ => None,
                };
                Some((height, travels))
            }
            Amount::From(_) | Amount::Precipitation(_) => None,
        }
    };

    head(face, &chosen, now);

    let view = times.at(times.view);
    face.value = match view.and_then(|v| main(v).map(|main| (v, main))) {
        Some((_, (speed, Some(from)))) if measure == Measure::Wind => {
            format!("{speed:.0} kn · {}", compass(from))
        }
        Some((_, (speed, Some(towards)))) if measure == Measure::Current => {
            if speed < SLACK {
                "slack".to_owned()
            } else {
                format!("{speed:.1} kn {}", compass(towards))
            }
        }
        Some((v, (height, _))) => {
            let period = first_of(
                v,
                [
                    Measure::PrimaryWavePeriod,
                    Measure::MeanWavePeriod,
                    Measure::PeakWavePeriod,
                ],
            );
            match period {
                Some(Amount::Number(period)) => format!("{height:.1} m · {period:.0} s"),
                _ => format!("{height:.1} m"),
            }
        }
        None => {
            let own = view.and_then(|v| data.forecasts.get(v));
            let own = own.and_then(|all| all.iter().find(|s| s.dataset == chosen.dataset));
            absent(own, measure)
        }
    };

    hatch_past(face, ruler, borrowed);

    let valued = (0..times.all.len()).any(|index| {
        (times.first..=times.last).contains(&times.all[index]) && main(index).is_some()
    });
    // Arrows of a current further apart than the tide turns would skip turns.
    let skips = measure == Measure::Current && times.symbol_step > TIDE_STEP;
    if skips && times.step > TIDE_STEP {
        return valued;
    }
    if face.drawing == Drawing::Curve || skips {
        let value = |index: usize| main(index).map(|(value, _)| value);
        let least = match measure {
            Measure::Wind => 20.0,
            Measure::Current => 1.0,
            _ => 2.0,
        };
        let high = (0..times.all.len()).filter_map(value).fold(least, f64::max);
        face.curve = ruler.curve(0.0, high, value);
        return valued;
    }
    let mut lines = Pen::default();
    let mut fills = Pen::default();
    for (x, (value, turned)) in ruler.symbols(main) {
        let number = match measure {
            Measure::Wind => {
                if let Some(from) = turned {
                    paths::barb(&mut lines, &mut fills, x, from, value, data.south);
                }
                format!("{value:.0}")
            }
            Measure::Current if value < SLACK => {
                paths::diamond(&mut lines, x);
                "slack".to_owned()
            }
            _ => {
                if let Some(towards) = turned {
                    paths::arrow(&mut lines, x, towards);
                }
                format!("{value:.1}")
            }
        };
        face.numbers.push((x, number));
    }
    face.lines = lines.into_commands();
    face.fills = fills.into_commands();
    valued
}

/// How far, above which datum and where. The name comes last: it is what a narrow column cuts.
fn station_source(station: &Station) -> String {
    let mut source = format!("{:.0} nm", station.distance);
    for part in station.datum.iter().chain([&station.name]) {
        source.push_str(" · ");
        source.push_str(part);
    }
    source
}

fn no_station(data: &Data) -> String {
    if data.tides_unread.is_some() {
        "cannot be read".to_owned()
    } else {
        "no station within 20 nm".to_owned()
    }
}

fn tide(face: &mut LaneFace, data: &Data, ruler: &Ruler<'_>) {
    let Some(station) = &data.tide else {
        face.value = no_station(data);
        return;
    };
    let times = ruler.times;
    let value = |index: usize| station.values.get(index).copied().filter(|v| v.is_finite());
    face.source = station_source(station);
    face.credit = station.attribution.clone().unwrap_or_default();
    let now = times.at(times.view).and_then(value);
    let later = times.at(times.view.saturating_add(LATER)).and_then(value);
    if let (Some(now), Some(later)) = (now, later) {
        // The next turn says which way the water goes, right up to it.
        let turn = station.events.iter().find_map(|event| match event.kind {
            _ if event.time <= times.view => None,
            TideEventKind::High => Some(true),
            TideEventKind::Low => Some(false),
            _ => None,
        });
        let way = if turn.unwrap_or(later >= now) {
            "rising"
        } else {
            "falling"
        };
        let next = ruler.next(&station.events, |kind| match kind {
            TideEventKind::High => Some("high"),
            TideEventKind::Low => Some("low"),
            _ => None,
        });
        face.value = format!("{now:.1} m {way}{next}");
    }
    if times.step > TIDE_STEP {
        return;
    }
    let all = || (0..times.all.len()).filter_map(value);
    let low = all().fold(f64::INFINITY, f64::min);
    let high = all().fold(f64::NEG_INFINITY, f64::max);
    // A range of at least half a metre, so that a still water looks still.
    let more = (0.5 - (high - low)).max(0.0) / 2.0;
    let range = (low - more, high + more);
    face.curve = ruler.curve(range.0, range.1, value);
    ruler.colour(face, range, LANE_HEIGHT, value, |a, b| b >= a);
    ruler.mark(face, &station.events, |kind| match kind {
        TideEventKind::High => Some(("▲", UNDER)),
        TideEventKind::Low => Some(("▼", OVER)),
        _ => None,
    });
}

fn stream(face: &mut LaneFace, data: &Data, ruler: &Ruler<'_>) {
    let Some(station) = &data.stream else {
        // The forecasts have nothing either, which the value says already.
        if data.tides_unread.is_some() {
            face.value = no_station(data);
        }
        return;
    };
    let times = ruler.times;
    let knots = |index: usize| {
        let value = station.values.get(index).copied()?;
        value.is_finite().then_some(value / KNOT)
    };
    face.source = station_source(station);
    face.credit = station.attribution.clone().unwrap_or_default();
    face.hatched.clear();
    if let Some(speed) = times.at(times.view).and_then(knots) {
        face.value = if speed.abs() < SLACK {
            "slack".to_owned()
        } else {
            let way = if speed > 0.0 { "flood" } else { "ebb" };
            format!("{:.1} kn {way}", speed.abs())
        };
        face.value += &ruler.next(&station.events, |kind| match kind {
            TideEventKind::Slack => Some("◆"),
            _ => None,
        });
    }
    let fine = times.step <= TIDE_STEP;
    if fine {
        ruler.mark(face, &station.events, |kind| match kind {
            TideEventKind::Slack => Some(("◆", SPEEDS)),
            _ => None,
        });
        face.weak = ruler.weak(knots);
    }
    if face.drawing == Drawing::Curve || times.symbol_step > TIDE_STEP {
        if times.step <= TIDE_STEP {
            let most = (0..times.all.len())
                .filter_map(knots)
                .fold(1.0, |most, knots| f64::max(most, knots.abs()));
            face.curve = ruler.curve(-most, most, knots);
            // The middle of the lane is slack.
            ruler.colour(face, (-most, most), LANE_HEIGHT / 2.0, knots, |a, b| {
                a + b >= 0.0
            });
        }
        return;
    }
    let mut lines = Pen::default();
    let [mut up, mut down] = [Pen::default(), Pen::default()];
    // A mark says more than the speed it would cross; the arrows are above it.
    let marked: Vec<f64> = face.marks.iter().map(|mark| mark.0).collect();
    let clear = |x: f64| marked.iter().all(|mark| (x - mark).abs() >= MARK_ROOM);
    for (x, speed) in ruler.symbols(knots) {
        if speed.abs() < SLACK {
            paths::diamond(&mut lines, x);
            if clear(x) {
                face.numbers.push((x, "slack".to_owned()));
            }
        } else {
            let back = if speed < 0.0 {
                std::f64::consts::PI
            } else {
                0.0
            };
            paths::arrow(&mut lines, x, station.flood + back);
            if fine {
                let colour = if speed < 0.0 { &mut down } else { &mut up };
                paths::arrow(colour, x, station.flood + back);
            }
            if clear(x) {
                face.numbers.push((x, format!("{:.1}", speed.abs())));
            }
        }
    }
    face.lines = lines.into_commands();
    face.up = up.into_commands();
    face.down = down.into_commands();
}

#[cfg(test)]
mod tests;
