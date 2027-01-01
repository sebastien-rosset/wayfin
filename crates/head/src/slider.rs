//! Ties the time slider's screen to its logic in `mapview` and to the engine's local time.

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

use engine_api::{DisplayZone, LocalTimes};
use mapview::timeline::{IDLE_SECONDS, Timeline};
use slint::{ComponentHandle as _, Timer, TimerMode};

use crate::ui::{Mark, Screen};

/// How often now is read again.
const TICK: Duration = Duration::from_secs(1);
/// How many ticks between two readings of the display zone, which may open the library. An offset
/// that changes with daylight saving time needs no new reading.
const ZONE_TICKS: u32 = 60;

/// The slider of one window.
struct Slider<T> {
    timeline: Timeline,
    /// None when the data directory cannot be read: then there is no date to show.
    times: Option<T>,
    /// The zone shown, read once a second: reading it may open the library.
    zone: Option<DisplayZone>,
    now: Option<i64>,
}

impl<T: LocalTimes> Slider<T> {
    fn read_zone(&mut self) {
        self.zone = self.times.as_ref().map(LocalTimes::display_zone);
    }

    fn read(&mut self) {
        self.now = self.times.as_ref().and_then(LocalTimes::now);
    }

    fn show(&self, screen: &Screen) {
        let offset = |at: i64| {
            let Some(zone) = &self.zone else { return 0 };
            match (&zone.zone, &self.times) {
                (Some(name), Some(times)) => times.offset_of(name, at).unwrap_or(0),
                _ => zone.offset.unwrap_or(0),
            }
        };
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
        screen.set_slider_marks(slint::ModelRc::new(slint::VecModel::from(marks)));
        screen.set_slider_open(self.timeline.is_open());
        screen.set_slider_pinned(self.timeline.is_pinned());
        screen.set_slider_live(self.timeline.is_live() || self.now.is_none());
        screen.set_slider_known(self.now.is_some());
        screen.set_slider_now(face.now.into());
        screen.set_slider_zone(face.zone.into());
        screen.set_slider_view(face.view.into());
        screen.set_slider_away(face.away.into());
        screen.set_slider_span(self.timeline.zoom().label().into());
    }
}

/// The timers of a slider, which must live as long as its window.
pub(crate) struct Timers {
    _tick: Rc<Timer>,
    _idle: Rc<Timer>,
}

/// Connects the slider of `screen` to the local time of a data directory.
pub(crate) fn wire(screen: &Screen, data: &Path) -> Timers {
    // A new installation has no data directory yet, and the local time is read from one.
    let _ = std::fs::create_dir_all(data);
    let mut slider = Slider {
        timeline: Timeline::new(),
        times: engine::local_times(data).ok(),
        zone: None,
        now: None,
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
            idle.start(
                TimerMode::SingleShot,
                Duration::from_secs(IDLE_SECONDS),
                move || {
                    let Some(screen) = weak.upgrade() else { return };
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

    // A new width wants new marks, which is no input of the user's.
    let (weak, shared) = (screen.as_weak(), slider.clone());
    screen.on_slider_resized(move || {
        if let Some(screen) = weak.upgrade() {
            shared.borrow().show(&screen);
        }
    });
    slider.borrow().show(screen);

    let tick = Rc::new(Timer::default());
    let weak = screen.as_weak();
    let mut ticks = 0;
    tick.start(TimerMode::Repeated, TICK, move || {
        if let Some(screen) = weak.upgrade() {
            let mut slider = slider.borrow_mut();
            ticks = (ticks + 1) % ZONE_TICKS;
            if ticks == 0 {
                slider.read_zone();
            }
            slider.read();
            slider.show(&screen);
        }
    });
    Timers {
        _tick: tick,
        _idle: idle,
    }
}
