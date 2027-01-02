//! Ties the time slider's screen to its logic in `mapview` and to the engine's local time.

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

use engine_api::{
    DisplayZone, ForecastRead, LocalTimes, Position, SunEvents, SunTimes, TideRead, When, Zone,
};
use mapview::timeline::lanes::{self, Data, LaneKind, Lanes, Times};
use mapview::timeline::light::{self, Light};
use mapview::timeline::{DAY, IDLE_SECONDS, Timeline};
use slint::{ComponentHandle as _, Timer, TimerMode};

use crate::layers::Clock;
use crate::ui::{Band, Label, Lane, Mark, Screen, Shade, Turn};

/// How often now is read again.
const TICK: Duration = Duration::from_secs(1);
/// How many ticks between two readings of the display zone, which may open the library. An offset
/// that changes with daylight saving time needs no new reading.
const ZONE_TICKS: u32 = 60;

/// How long the map must rest before the lanes are read at its new middle.
const REST: Duration = Duration::from_millis(300);
/// How many ticks before what the lanes read is read again, for what was downloaded since.
const DATA_TICKS: u32 = 60;

/// What the lanes were last read for.
struct Read {
    at: Position,
    times: Times,
    data: Data,
}

/// The sun's changes last asked for: where, from when and for how long.
struct Sun {
    at: Position,
    from: i64,
    to: i64,
    events: Option<SunEvents>,
}

/// The slider of one window.
struct Slider<T> {
    timeline: Timeline,
    /// None when the data directory cannot be read: then there is no date to show.
    times: Option<T>,
    /// The zone shown, read once a second: reading it may open the library.
    zone: Option<DisplayZone>,
    now: Option<i64>,
    lanes: Lanes,
    /// The middle of the map.
    at: Option<Position>,
    forecasts: Option<Box<dyn ForecastRead>>,
    tides: Option<Box<dyn TideRead>>,
    read: Option<Read>,
    sun_times: Box<dyn SunTimes>,
    sun: Option<Sun>,
    /// Told the instant shown, each time the slider is shown.
    viewed: Rc<dyn Fn(Option<i64>)>,
    /// Whether the display zone has been changed since it was read.
    reread: bool,
}

impl<T: LocalTimes> Slider<T> {
    fn read_zone(&mut self) {
        self.zone = self.times.as_ref().map(LocalTimes::display_zone);
    }

    /// Seconds the zone shown is ahead of UTC at an instant.
    fn offset(&self, at: i64) -> i32 {
        let Some(zone) = &self.zone else { return 0 };
        match (&zone.zone, &self.times) {
            (Some(name), Some(times)) => times
                .time_in(&Zone::Named(name.clone()), &When::Utc(at))
                .map_or(0, |local| local.offset),
            _ => zone.offset.unwrap_or(0),
        }
    }

    fn read(&mut self) {
        self.now = self.times.as_ref().and_then(LocalTimes::now);
    }

    /// What the lanes draw now, reading it when the place or the times have changed.
    fn lanes(&mut self, width: f64) -> Vec<lanes::LaneFace> {
        let (Some(now), Some(at)) = (self.now, self.at) else {
            return Vec::new();
        };
        if !self.timeline.is_open() || self.lanes.shown().is_empty() {
            return Vec::new();
        }
        let Some(times) = self.timeline.times(width, Some(now)) else {
            return Vec::new();
        };
        // While it is now the view time moves each second: the lanes are read once a minute.
        let moved = |old: &Read| {
            old.at != at
                || old.times.symbols != times.symbols
                || old.times.all.len() != times.all.len()
                || old.times.view.abs_diff(times.view) >= 60_000
                || old.data.turned(old.times.view, times.view)
        };
        if self.read.as_ref().is_none_or(moved) {
            let mut data = match (&self.forecasts, &self.tides) {
                (Some(forecasts), Some(tides)) => {
                    lanes::read(forecasts.as_ref(), tides.as_ref(), at, &times)
                }
                _ => Data {
                    forecasts_unread: Some(String::new()),
                    tides_unread: Some(String::new()),
                    ..Data::default()
                },
            };
            let (first, last) = (When::Utc(times.first), When::Utc(times.last));
            data.sun = self.sun_times.sun_events(at, &first, &last).ok();
            self.read = Some(Read { at, times, data });
        }
        self.read.as_ref().map_or_else(Vec::new, |read| {
            lanes::faces(&self.lanes, &read.data, &read.times, now, width, &|at| {
                self.offset(at)
            })
        })
    }

    fn show_lanes(&mut self, screen: &Screen) {
        let width = f64::from(screen.get_slider_ruler_width());
        let faces = self.lanes(width);
        let mut credits: Vec<&str> = faces
            .iter()
            .map(|face| face.credit.as_str())
            .filter(|credit| !credit.is_empty())
            .collect();
        credits.sort_unstable();
        credits.dedup();
        // One line for each on a narrow window, where two do not fit on one.
        let lines = credits.len().max(1);
        screen.set_slider_credit_lines(i32::try_from(lines).unwrap_or(1));
        screen.set_slider_credits(credits.join("\n").into());
        screen.set_slider_place(self.at.map_or_else(String::new, lanes::place).into());
        let offered: Vec<bool> = LaneKind::ALL.map(|kind| self.lanes.has(kind)).to_vec();
        screen.set_slider_offered(model(offered));
        let ways: Vec<slint::SharedString> = LaneKind::ALL
            .map(|kind| {
                let shown = self.lanes.shown().iter().find(|(shown, _)| *shown == kind);
                match shown {
                    Some((_, drawing)) if kind.drawings().len() > 1 => drawing.name().into(),
                    _ => slint::SharedString::new(),
                }
            })
            .to_vec();
        screen.set_slider_ways(model(ways));
        screen.set_slider_lanes(model(faces.into_iter().map(drawn).collect()));
        let window = screen.window();
        let across = f64::from(window.size().width) / f64::from(window.scale_factor());
        let gutter = if self.lanes.shown().is_empty() {
            0.0
        } else {
            lanes::gutter(across)
        };
        #[allow(clippy::cast_possible_truncation)]
        screen.set_slider_gutter(gutter as f32);
    }

    /// The shades of the ruler at the middle of the map.
    fn shades(&mut self, width: f64) -> Vec<light::Shade> {
        let (Some(at), true) = (self.at, self.timeline.is_open()) else {
            return Vec::new();
        };
        let Some(times) = self.timeline.times(width, self.now) else {
            return Vec::new();
        };
        if times.last - times.first > light::LONGEST {
            return Vec::new();
        }
        // Whole days around the ruler, so that a drag seldom asks again.
        let from = times.first.div_euclid(DAY).saturating_sub(1) * DAY;
        let to = (times.last.div_euclid(DAY) + 2) * DAY;
        let held = |sun: &Sun| sun.at == at && sun.from == from && sun.to == to;
        if !self.sun.as_ref().is_some_and(held) {
            let events = self
                .sun_times
                .sun_events(at, &When::Utc(from), &When::Utc(to))
                .ok();
            self.sun = Some(Sun {
                at,
                from,
                to,
                events,
            });
        }
        let events = self.sun.as_ref().and_then(|sun| sun.events.as_ref());
        events.map_or_else(Vec::new, |events| {
            light::shades(events, times.first, times.last, width)
        })
    }

    #[allow(clippy::cast_possible_truncation)]
    fn show_light(&mut self, screen: &Screen) {
        let shades = self.shades(f64::from(screen.get_slider_ruler_width()));
        let shades = shades.into_iter().map(|shade| Shade {
            from: shade.from as f32,
            to: shade.to as f32,
            light: match shade.light {
                Light::Night => 0,
                Light::Dawn => 1,
                Light::Day => 2,
                Light::Dusk => 3,
                Light::Twilight => 4,
            },
        });
        screen.set_slider_shades(model(shades.collect()));
    }

    fn show(&mut self, screen: &Screen) {
        if std::mem::take(&mut self.reread) {
            self.read_zone();
        }
        let width = f64::from(screen.get_slider_ruler_width());
        let times = self.timeline.times(width, self.now);
        (self.viewed)(times.map(|times| times.view).or(self.now));
        self.show_lanes(screen);
        self.show_light(screen);
        let offset = |at| self.offset(at);
        let width = f64::from(screen.get_slider_ruler_width());
        let face = self.timeline.face(width, self.now, &offset);
        #[allow(clippy::cast_possible_truncation)]
        let marks: Vec<Mark> = face
            .ticks
            .into_iter()
            .map(|tick| Mark {
                x: tick.x as f32,
                label: tick.label.into(),
                major: tick.major,
            })
            .collect();
        screen.set_slider_marks(model(marks));
        screen.set_slider_open(self.timeline.is_open());
        screen.set_slider_pinned(self.timeline.is_pinned());
        screen.set_slider_live(self.timeline.is_live() || self.now.is_none());
        screen.set_slider_known(self.now.is_some());
        screen.set_slider_now(face.now.into());
        screen.set_slider_zone(face.zone.into());
        screen.set_slider_clock(face.clock.into());
        screen.set_slider_distance(face.distance.into());
        screen.set_slider_view(face.view.into());
        screen.set_slider_away(face.away.into());
        screen.set_slider_span(self.timeline.zoom().label().into());
    }
}

fn model<T: Clone + 'static>(items: Vec<T>) -> slint::ModelRc<T> {
    slint::ModelRc::new(slint::VecModel::from(items))
}

/// Diagonal lines over a lane's height and `width` pixels.
fn hatch(width: f64) -> String {
    let mut commands = String::new();
    let mut x = -lanes::LANE_HEIGHT;
    while x < width {
        let (top, end) = (x + lanes::LANE_HEIGHT, lanes::LANE_HEIGHT);
        commands.push_str(&format!("M{x:.0} {end:.0} L{top:.0} 0 "));
        x += 8.0;
    }
    commands
}

/// A lane as the screen takes it.
#[allow(clippy::cast_possible_truncation)]
fn drawn(face: lanes::LaneFace) -> Lane {
    let drawing = if face.kind.drawings().len() > 1 {
        face.drawing.name()
    } else {
        ""
    };
    let numbers = face.numbers.into_iter().map(|(x, text)| Label {
        x: x as f32,
        text: text.into(),
    });
    let hatched = face.hatched.into_iter().map(|(from, to)| Band {
        from: from as f32,
        to: to as f32,
        hatch: hatch(to - from).into(),
    });
    let kind = LaneKind::ALL.iter().position(|kind| *kind == face.kind);
    let marks = face.marks.into_iter().map(|(x, text, y)| Turn {
        x: x as f32,
        text: text.into(),
        y: y as f32,
    });
    let weak = face.weak.into_iter().map(|(from, to)| Band {
        from: from as f32,
        to: to as f32,
        hatch: slint::SharedString::new(),
    });
    Lane {
        up: face.up.into(),
        down: face.down.into(),
        up_fill: face.up_fill.into(),
        down_fill: face.down_fill.into(),
        marks: model(marks.collect()),
        weak: model(weak.collect()),
        kind: kind.and_then(|at| i32::try_from(at).ok()).unwrap_or(0),
        name: face.name.into(),
        value: face.value.into(),
        source: face.source.into(),
        note: face.note.into(),
        drawing: drawing.into(),
        curve: face.curve.into(),
        lines: face.lines.into(),
        fills: face.fills.into(),
        sun: face.sun.into(),
        wet: face.wet.into(),
        numbers: model(numbers.collect()),
        hatched: model(hatched.collect()),
    }
}

/// Told the middle of the map when it may have moved.
pub(crate) type Looker = Rc<dyn Fn(Option<Position>)>;

/// The timers of a slider, which must live as long as its window.
pub(crate) struct Timers {
    zone_changed: Rc<dyn Fn()>,
    _tick: Rc<Timer>,
    _idle: Rc<Timer>,
    looker: Looker,
}

impl Timers {
    /// What to call when the display zone has been changed.
    pub(crate) fn zone_changed(&self) -> Rc<dyn Fn()> {
        self.zone_changed.clone()
    }

    /// What to tell the middle of the map.
    pub(crate) fn looker(&self) -> Looker {
        self.looker.clone()
    }
}

/// Connects the slider of `screen` to the local time of a data directory.
pub(crate) fn wire(
    screen: &Screen,
    data: &Path,
    clock: Option<Clock>,
    viewed: Rc<dyn Fn(Option<i64>)>,
) -> Timers {
    let mut slider = Slider {
        timeline: Timeline::new(),
        times: clock,
        viewed,
        reread: false,
        zone: None,
        now: None,
        lanes: Lanes::new(),
        at: None,
        forecasts: engine::forecasts(data)
            .ok()
            .map(|store| Box::new(store) as Box<dyn ForecastRead>),
        tides: engine::tides(data)
            .ok()
            .map(|store| Box::new(store) as Box<dyn TideRead>),
        read: None,
        sun_times: Box::new(engine::sun_times(data)),
        sun: None,
    };
    slider.read();
    slider.read_zone();
    let slider = Rc::new(RefCell::new(slider));
    let idle = Rc::new(Timer::default());

    // Folds the slider when nothing has touched it for a while.
    let rest = {
        let (weak, slider, idle) = (screen.as_weak(), slider.clone(), idle.clone());
        move || {
            let (weak, slider) = (weak.clone(), slider.clone());
            // Repeated, so that a slider kept open by the list of lanes folds once it closes.
            idle.start(
                TimerMode::Repeated,
                Duration::from_secs(IDLE_SECONDS),
                move || {
                    let Some(screen) = weak.upgrade() else { return };
                    // Not while the lanes are being chosen.
                    if screen.get_slider_sheet() {
                        return;
                    }
                    let mut slider = slider.borrow_mut();
                    slider.timeline.idle();
                    slider.show(&screen);
                },
            );
        }
    };
    rest();

    // Each input changes the slider, shows it and starts the rest again.
    let input = || {
        let (weak, slider, rest) = (screen.as_weak(), slider.clone(), rest.clone());
        move |change: &dyn Fn(&mut Timeline, f64, Option<i64>)| {
            let Some(screen) = weak.upgrade() else { return };
            let mut slider = slider.borrow_mut();
            let width = f64::from(screen.get_slider_ruler_width());
            let now = slider.now;
            change(&mut slider.timeline, width, now);
            slider.show(&screen);
            rest();
        }
    };
    let on = input();
    screen.on_slider_go_live(move || on(&|time, _, _| time.go_live()));
    let on = input();
    screen.on_slider_step(move |later| on(&|time, _, now| time.step(later, now)));
    let on = input();
    screen.on_slider_zoom(move |shorter| {
        on(&|time, _, _| {
            if shorter {
                time.zoom_in();
            } else {
                time.zoom_out();
            }
        });
    });
    let on = input();
    screen.on_slider_fold(move |fold| {
        on(&|time, _, _| {
            if fold {
                time.fold();
            } else {
                time.unfold();
            }
        });
    });
    let on = input();
    screen.on_slider_pin(move || on(&|time, _, _| time.toggle_pin()));
    let on = input();
    screen.on_slider_ruler_pressed(move || on(&|time, _, now| time.press(now)));
    let on = input();
    screen.on_slider_ruler_dragged(move |dx| {
        on(&|time, width, now| time.drag(f64::from(dx), width, now));
    });
    let on = input();
    screen.on_slider_ruler_released(move || on(&|time, _, _| time.release()));
    let on = input();
    screen.on_slider_ruler_tapped(move |x| {
        on(&|time, width, now| time.tap(f64::from(x), width, now));
    });
    let on = input();
    screen.on_slider_wheeled(move |delta| on(&|time, _, _| time.wheel(f64::from(delta))));
    let on = input();
    screen.on_slider_ruler_settled(move || on(&|time, _, _| time.settle()));
    let on = input();
    screen.on_slider_pinch_started(move || on(&|time, _, _| time.pinch_start()));
    let on = input();
    screen.on_slider_pinched(move |ratio| on(&|time, _, _| time.pinch(f64::from(ratio))));

    let on = input();
    let chosen = slider.clone();
    screen.on_slider_lane_toggled(move |index| {
        let kind = usize::try_from(index)
            .ok()
            .and_then(|index| LaneKind::ALL.get(index));
        if let Some(&kind) = kind {
            chosen.borrow_mut().lanes.toggle(kind);
            on(&|_, _, _| {});
        }
    });
    let on = input();
    let chosen = slider.clone();
    screen.on_slider_lane_redrawn(move |index| {
        let kind = usize::try_from(index)
            .ok()
            .and_then(|index| LaneKind::ALL.get(index));
        if let Some(&kind) = kind {
            chosen.borrow_mut().lanes.next_drawing(kind);
            on(&|_, _, _| {});
        }
    });

    // The map's middle is taken once it has rested there.
    let looker: Looker = {
        let (weak, slider) = (screen.as_weak(), slider.clone());
        let (rest, seen) = (Timer::default(), RefCell::new(None));
        Rc::new(move |at| {
            if *seen.borrow() == at {
                return;
            }
            *seen.borrow_mut() = at;
            let (weak, slider) = (weak.clone(), slider.clone());
            rest.start(TimerMode::SingleShot, REST, move || {
                let mut slider = slider.borrow_mut();
                slider.at = at;
                if let Some(screen) = weak.upgrade() {
                    slider.show(&screen);
                }
            });
        })
    };

    // A new width wants new marks, which is no input of the user's.
    let (weak, shared) = (screen.as_weak(), slider.clone());
    screen.on_slider_resized(move || {
        if let Some(screen) = weak.upgrade() {
            shared.borrow_mut().show(&screen);
        }
    });
    slider.borrow_mut().show(screen);

    let zone_changed: Rc<dyn Fn()> = {
        let (weak, slider) = (screen.as_weak(), slider.clone());
        Rc::new(move || {
            let mut slider = slider.borrow_mut();
            slider.reread = true;
            if let Some(screen) = weak.upgrade() {
                slider.show(&screen);
            }
        })
    };
    let tick = Rc::new(Timer::default());
    let weak = screen.as_weak();
    let mut ticks = 0;
    let mut data_ticks = 0;
    tick.start(TimerMode::Repeated, TICK, move || {
        if let Some(screen) = weak.upgrade() {
            let mut slider = slider.borrow_mut();
            ticks = (ticks + 1) % ZONE_TICKS;
            if ticks == 0 {
                slider.read_zone();
            }
            slider.read();
            data_ticks = (data_ticks + 1) % DATA_TICKS;
            if data_ticks == 0 {
                slider.read = None;
            }
            slider.show(&screen);
        }
    });
    Timers {
        zone_changed,
        _tick: tick,
        _idle: idle,
        looker,
    }
}
