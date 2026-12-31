//! The active course (SPEC-0143): from the course, the position and the time to what is shown for the
//! leg, when the boat arrives and what comes next. Pure.

use std::borrow::Cow;
use std::time::Duration;

use engine_api::{
    ActiveCourse, Condition, CoursePoint, CourseRefused, DateSource, Details, EngineDate,
    FollowedRoute, Id, Identity, LegMargins, LegMethod, LegValues, MagneticLeg, Monotonic, Origin,
    Priority, Route, RoutePoint, Saved, SavedCourse, SavedRoute, SteerTo, Subject,
};
use geodesy::{Angle, Leg, LegKind, Position, geodesic, rhumb_line};

use crate::alerts::{Alerts, Raise};
use crate::date::CLOSE;

/// The kind of the caution for an arrival.
pub const ARRIVAL: &str = "navigation.arrival";

/// The kind of the warning for a boat farther off its leg than the leg allows.
pub const OFF_COURSE: &str = "navigation.off-course";

/// How long a boat is beyond the limit before the warning, and within it before it ends.
pub const OFF_COURSE_DELAY: Duration = Duration::from_secs(10);

/// The producer of it.
pub const ORIGIN: Origin = Origin::Engine(Cow::Borrowed("course"));

/// The radius that counts as arrived where a leg says none, in metres: 0.1 nmi.
pub const DEFAULT_ARRIVAL_RADIUS: f64 = 185.2;

/// A cross-track distance below this is on the leg, in metres.
const ON_THE_LEG: f64 = 0.5;

/// Where the boat is now, from values that are fresh.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fix {
    /// The position.
    pub position: Position,
    /// Speed over ground, in metres a second.
    pub speed: Option<f64>,
    /// Course over ground, true.
    pub course: Option<Angle>,
    /// The variation at the boat, radians, east positive (SPEC-0148), when a fresh one is known.
    pub variation: Option<f64>,
}

/// A point of the course, with the settings of the leg that ends there.
#[derive(Debug, Clone)]
pub(crate) struct Stop {
    pub(crate) point: CoursePoint,
    pub(crate) method: LegMethod,
    pub(crate) radius: Option<f64>,
    pub(crate) cross_track_limit: Option<f64>,
    pub(crate) margins: Option<LegMargins>,
}

#[derive(Debug, Clone)]
struct Followed {
    id: Id,
    name: String,
    revision: u64,
    reversed: bool,
    differs: bool,
    /// When it was activated (SPEC-0158), in milliseconds since 1970.
    activated: Option<i64>,
    /// Set while that time is not confirmed by satellite time.
    pending: Option<Pending>,
}

/// An activation of this run whose time is not yet confirmed.
#[derive(Debug, Clone, Copy)]
struct Pending {
    at: Monotonic,
    /// No date has been looked at since: the computer's clock may be recorded.
    fresh: bool,
}

#[derive(Debug, Clone)]
struct State {
    /// In the order followed; a go to has one.
    stops: Vec<Stop>,
    route: Option<Followed>,
    index: usize,
    leg_start: Position,
    arrived: bool,
    restored: bool,
    /// An earlier fix of this leg was short of the line through its end.
    short: bool,
    /// The radius does not count until the boat has been outside it: the skipper chose this point.
    held: bool,
    /// Since when the boat has been beyond the leg's limit, without a break.
    off_since: Option<Monotonic>,
    /// Since when it has been within it, without a break.
    on_since: Option<Monotonic>,
}

impl State {
    fn new(stops: Vec<Stop>, route: Option<Followed>, index: usize, leg_start: Position) -> Self {
        Self {
            stops,
            route,
            index,
            leg_start,
            arrived: false,
            restored: false,
            short: false,
            held: false,
            off_since: None,
            on_since: None,
        }
    }
}

/// The points of a route in the order followed, each with the settings of the leg that ends there.
pub(crate) fn stops(route: &Route, reversed: bool) -> Vec<Stop> {
    let n = route.points.len();
    (0..n)
        .filter_map(|i| {
            let at = if reversed { n - 1 - i } else { i };
            let point = route.points.get(at)?;
            // Reversed, the leg that ends here is the one that ended at the point left behind.
            let (leg, margins) = match (reversed, i) {
                (_, 0) => (engine_api::Leg::default(), None),
                (false, _) => (point.leg, point.margins.clone()),
                (true, _) => {
                    let left = route.points.get(at + 1)?;
                    (left.leg, left.margins.clone())
                }
            };
            Some(Stop {
                point: CoursePoint {
                    position: point.position,
                    name: point.name.clone(),
                },
                method: leg.method,
                radius: leg.arrival_radius,
                cross_track_limit: leg.cross_track_limit,
                margins,
            })
        })
        .collect()
}

fn identity(kind: &'static str) -> Identity {
    Identity {
        kind: kind.into(),
        subject: Subject::OwnVessel,
        origin: ORIGIN,
    }
}

/// Ends what was said of the leg that is left.
fn end_leg(alerts: &mut Alerts, at: Monotonic) {
    alerts.end(&identity(ARRIVAL), at);
    alerts.end(&identity(OFF_COURSE), at);
}

fn leg(from: Position, to: Position, method: LegMethod) -> Leg {
    let kind = match method {
        LegMethod::Rhumb => LegKind::RhumbLine,
        LegMethod::GreatCircle => LegKind::Geodesic,
    };
    Leg::new(kind, from, to)
}

/// The distance and bearing from `from` to `to` along this kind of path.
pub(crate) fn range(from: Position, to: Position, method: LegMethod) -> (f64, Angle) {
    match method {
        LegMethod::Rhumb => {
            let found = rhumb_line::inverse(from, to);
            (found.distance.metres(), found.course)
        }
        LegMethod::GreatCircle => {
            let found = geodesic::inverse(from, to);
            (found.distance.metres(), found.initial_azimuth)
        }
    }
}

/// The direction of the leg `along` metres from its start.
fn track(leg: &Leg, method: LegMethod, along: f64) -> Angle {
    let (length, start) = range(leg.start(), leg.end(), method);
    let along = along.clamp(0.0, length);
    if method == LegMethod::Rhumb || along <= 0.0 {
        return start;
    }
    geodesic::direct(leg.start(), start, geodesy::Distance::from_metres(along))
        .map_or(start, |direct| direct.final_azimuth)
}

/// A direction from true north, 0 up to 360 degrees.
fn direction(angle: Angle) -> Angle {
    Angle::from_radians(angle.radians().rem_euclid(std::f64::consts::TAU))
}

fn values(leg: &Leg, method: LegMethod, fix: Fix) -> LegValues {
    let (distance, bearing) = range(fix.position, leg.end(), method);
    let offsets = leg.offsets(fix.position);
    let off = offsets.cross_track.metres();
    // Positive is to starboard of the leg, so the way back is to port.
    let steer = if off.abs() < ON_THE_LEG {
        None
    } else if off > 0.0 {
        Some(SteerTo::Port)
    } else {
        Some(SteerTo::Starboard)
    };
    let closing_speed = fix
        .speed
        .zip(fix.course)
        .map(|(speed, course)| speed * (course.radians() - bearing.radians()).cos());
    let time_to_go = closing_speed
        .filter(|closing| *closing > 0.0)
        .map(|closing| distance / closing);
    let bearing = direction(bearing);
    let track = direction(track(leg, method, offsets.along_track.metres()));
    let magnetic = fix.variation.map(|variation| MagneticLeg {
        variation: Angle::from_radians(variation),
        bearing: direction(Angle::from_radians(bearing.radians() - variation)),
        track: direction(Angle::from_radians(track.radians() - variation)),
    });
    LegValues {
        distance,
        bearing,
        track,
        cross_track: off.abs(),
        steer,
        closing_speed,
        time_to_go,
        magnetic,
    }
}

/// The course and what is remembered of it between ticks.
#[derive(Debug, Clone, Default)]
pub struct Navigator {
    state: Option<State>,
    /// The saved course could not be read, so whether there is one is not known.
    unreadable: bool,
}

impl Navigator {
    /// Says that the saved course cannot be read.
    pub fn cannot_read(&mut self) {
        self.unreadable = true;
    }

    /// Goes to a point, from where the boat is.
    pub fn go_to(
        &mut self,
        to: CoursePoint,
        from: Option<Position>,
        alerts: &mut Alerts,
        at: Monotonic,
    ) -> Result<(), CourseRefused> {
        let from = from.ok_or(CourseRefused::NoPosition)?;
        let stop = Stop {
            point: to,
            method: LegMethod::Rhumb,
            radius: None,
            cross_track_limit: None,
            margins: None,
        };
        end_leg(alerts, at);
        self.state = Some(State::new(vec![stop], None, 0, from));
        Ok(())
    }

    /// Follows a copy of this revision of the route, to `first` in the order followed.
    pub fn follow(
        &mut self,
        route: &Saved<Route>,
        reversed: bool,
        first: usize,
        from: Option<Position>,
        alerts: &mut Alerts,
        at: Monotonic,
    ) -> Result<(), CourseRefused> {
        if first >= route.data.points.len() {
            return Err(CourseRefused::NoSuchPoint);
        }
        let from = from.ok_or(CourseRefused::NoPosition)?;
        end_leg(alerts, at);
        self.replace(route, reversed, first, from)?;
        if let Some(followed) = self.followed() {
            followed.pending = Some(Pending { at, fresh: true });
        }
        Ok(())
    }

    /// Takes a copy of the route as the course, leaving the alerts as they are.
    fn replace(
        &mut self,
        route: &Saved<Route>,
        reversed: bool,
        first: usize,
        from: Position,
    ) -> Result<(), CourseRefused> {
        let stops = stops(&route.data, reversed);
        if first >= stops.len() {
            return Err(CourseRefused::NoSuchPoint);
        }
        let followed = Followed {
            id: route.id.clone(),
            name: route.data.name.clone(),
            revision: route.revision,
            reversed,
            differs: false,
            activated: None,
            pending: None,
        };
        self.state = Some(State::new(stops, Some(followed), first, from));
        Ok(())
    }

    /// Moves to the next point of the route, or to the one before.
    pub fn step_point(
        &mut self,
        forward: bool,
        from: Option<Position>,
        alerts: &mut Alerts,
        at: Monotonic,
    ) -> Result<(), CourseRefused> {
        let state = self.state.as_mut().filter(|state| state.route.is_some());
        let state = state.ok_or(CourseRefused::NotFollowing)?;
        let index = if forward {
            Some(state.index + 1).filter(|index| *index < state.stops.len())
        } else {
            state.index.checked_sub(1)
        };
        let index = index.ok_or(CourseRefused::NoSuchPoint)?;
        let before = index.checked_sub(1).and_then(|i| state.stops.get(i));
        let start = before.map(|stop| stop.point.position).or(from);
        state.leg_start = start.ok_or(CourseRefused::NoPosition)?;
        state.index = index;
        state.arrived = false;
        state.restored = false;
        state.short = false;
        state.held = true;
        state.off_since = None;
        state.on_since = None;
        end_leg(alerts, at);
        Ok(())
    }

    /// Copies the saved route again, keeping the point the boat is going to.
    pub fn apply_changes(
        &mut self,
        route: &Saved<Route>,
        from: Option<Position>,
        alerts: &mut Alerts,
        at: Monotonic,
    ) -> Result<(), CourseRefused> {
        let state = self.state.as_ref().ok_or(CourseRefused::NotFollowing)?;
        let followed = state.route.as_ref().filter(|f| f.id == route.id);
        let followed = followed.ok_or(CourseRefused::NotFollowing)?;
        let (reversed, activated, pending) =
            (followed.reversed, followed.activated, followed.pending);
        let from = from.ok_or(CourseRefused::NoPosition)?;
        let now = state.stops.get(state.index).map(|stop| &stop.point);
        let new = stops(&route.data, reversed);
        // Of two points alike, the one nearest in number.
        let index = new
            .iter()
            .enumerate()
            .filter(|(_, stop)| Some(&stop.point) == now)
            .map(|(i, _)| i)
            .min_by_key(|i| i.abs_diff(state.index))
            .unwrap_or_else(|| state.index.min(new.len().saturating_sub(1)));
        let start = index
            .checked_sub(1)
            .and_then(|i| new.get(i))
            .map_or(from, |stop| stop.point.position);
        // The same place is still the same arrival.
        let place = |stop: Option<&Stop>| stop.map(|stop| stop.point.position);
        let kept = (place(new.get(index)) == place(state.stops.get(state.index))).then_some((
            state.arrived,
            state.short,
            state.held,
        ));
        // A leg to the same place may still be another leg to be off.
        let line = |from: Position, stop: Option<&Stop>| {
            stop.map(|stop| (from, stop.method, stop.cross_track_limit))
        };
        let same_line =
            line(state.leg_start, state.stops.get(state.index)) == line(start, new.get(index));
        if kept.is_some() {
            if !same_line {
                alerts.end(&identity(OFF_COURSE), at);
            }
            self.replace(route, reversed, index, start)?;
        } else {
            self.follow(route, reversed, index, Some(start), alerts, at)?;
        }
        if let (Some((arrived, short, held)), Some(state)) = (kept, self.state.as_mut()) {
            state.arrived = arrived;
            state.short = short;
            state.held = held;
        }
        // The same activation, wherever the point has moved to.
        if let Some(followed) = self.followed() {
            followed.activated = activated;
            followed.pending = pending;
        }
        Ok(())
    }

    /// What is to be saved of the course.
    pub fn saved(&self) -> Option<SavedCourse> {
        let state = self.state.as_ref()?;
        Some(SavedCourse {
            points: state
                .stops
                .iter()
                .map(|stop| RoutePoint {
                    extras: Default::default(),
                    position: stop.point.position,
                    name: stop.point.name.clone(),
                    waypoint: None,
                    leg: engine_api::Leg {
                        method: stop.method,
                        arrival_radius: stop.radius,
                        cross_track_limit: stop.cross_track_limit,
                    },
                    margins: stop.margins.clone(),
                })
                .collect(),
            route: state.route.as_ref().map(|followed| SavedRoute {
                id: followed.id.clone(),
                name: followed.name.clone(),
                revision: followed.revision,
                reversed: followed.reversed,
                activated: followed.activated,
            }),
            index: state.index,
            leg_start: state.leg_start,
            arrived: state.arrived,
            short: state.short,
            held: state.held,
        })
    }

    /// Takes up a saved course; one that points outside its own points is none.
    pub fn restore(&mut self, saved: Option<SavedCourse>) {
        self.state = saved
            .filter(|saved| saved.index < saved.points.len())
            .map(|saved| {
                let stops = saved
                    .points
                    .into_iter()
                    .map(|point| Stop {
                        point: CoursePoint {
                            position: point.position,
                            name: point.name,
                        },
                        method: point.leg.method,
                        radius: point.leg.arrival_radius,
                        cross_track_limit: point.leg.cross_track_limit,
                        margins: point.margins,
                    })
                    .collect();
                let route = saved.route.map(|route| Followed {
                    id: route.id,
                    name: route.name,
                    revision: route.revision,
                    reversed: route.reversed,
                    differs: false,
                    activated: route.activated,
                    pending: None,
                });
                State {
                    arrived: saved.arrived,
                    short: saved.short,
                    held: saved.held,
                    restored: true,
                    ..State::new(stops, route, saved.index, saved.leg_start)
                }
            });
    }

    /// Says that the course is no longer as the skipper left it, as after a replayed log has moved it:
    /// like a restored one, it waits to be touched.
    pub fn unconfirm(&mut self) {
        if let Some(state) = &mut self.state {
            state.restored = true;
        }
    }

    /// Ends the course.
    pub fn stop(&mut self, alerts: &mut Alerts, at: Monotonic) {
        self.state = None;
        end_leg(alerts, at);
    }

    /// Takes the engine's date at `now` for an activation that is not yet dated (SPEC-0158).
    pub fn dated(&mut self, date: &EngineDate, now: Monotonic) {
        let Some(followed) = self.followed() else {
            return;
        };
        let Some(pending) = &mut followed.pending else {
            return;
        };
        let fresh = std::mem::replace(&mut pending.fresh, false);
        let since = i64::try_from(now.since(pending.at).as_millis()).unwrap_or(i64::MAX);
        let Some(then) = date.millis.map(|millis| millis.saturating_sub(since)) else {
            return;
        };
        match date.source {
            DateSource::Satellites | DateSource::ComputerChecked => {
                if followed
                    .activated
                    .is_none_or(|recorded| recorded.abs_diff(then) > CLOSE)
                {
                    followed.activated = Some(then);
                }
                followed.pending = None;
            }
            DateSource::ComputerUnchecked if fresh => followed.activated = Some(then),
            DateSource::ComputerUnchecked | DateSource::Unknown => {}
        }
    }

    fn followed(&mut self) -> Option<&mut Followed> {
        self.state.as_mut()?.route.as_mut()
    }

    /// Says which revision of the followed route is saved now; `None` when it is gone.
    pub fn saved_revision(&mut self, id: &Id, revision: Option<u64>) {
        let followed = self.state.as_mut().and_then(|state| state.route.as_mut());
        if let Some(followed) = followed.filter(|followed| followed.id == *id) {
            followed.differs = revision != Some(followed.revision);
        }
    }

    /// Does what is due now and gives the course as a client reads it.
    pub fn tick(
        &mut self,
        fix: Option<Fix>,
        radius: f64,
        alerts: &mut Alerts,
        now: Monotonic,
    ) -> Option<ActiveCourse> {
        self.take_up(alerts, now);
        if let Some(fix) = fix {
            self.arrive(fix, radius, alerts, now);
        }
        self.watch(fix, alerts, now);
        let state = self.state.as_ref()?;
        let stop = state.stops.get(state.index)?;
        let leg = leg(state.leg_start, stop.point.position, stop.method);
        Some(ActiveCourse {
            destination: stop.point.clone(),
            leg_start: state.leg_start,
            method: stop.method,
            margins: stop.margins.clone(),
            route: state.route.as_ref().map(|followed| FollowedRoute {
                id: followed.id.clone(),
                name: followed.name.clone(),
                revision: followed.revision,
                reversed: followed.reversed,
                index: state.index,
                points: state.stops.len(),
                differs: followed.differs,
                activated: followed.activated,
            }),
            arrived: state.arrived,
            restored: state.restored,
            values: fix.map(|fix| values(&leg, stop.method, fix)),
        })
    }

    /// What is done with restored alerts (SPEC-0214): with no course they are over, and an arrival
    /// stands as long as the course does.
    fn take_up(&mut self, alerts: &mut Alerts, now: Monotonic) {
        if self.state.is_none() && !self.unreadable {
            for kind in [ARRIVAL, OFF_COURSE] {
                if alerts.restored(&identity(kind)) {
                    alerts.end(&identity(kind), now);
                }
            }
        } else if self.state.is_some() && alerts.restored(&identity(ARRIVAL)) {
            let wanted = identity(ARRIVAL);
            let found = alerts.cell().load();
            if let Some(alert) = found.iter().find(|a| a.identity == wanted) {
                let raise = Raise {
                    identity: wanted,
                    priority: alert.priority,
                    details: alert.details.clone(),
                };
                // What there is no room for is counted by the manager.
                let _ = alerts.raise(raise, now);
            }
        }
    }

    /// Warns of a boat farther off its leg than the leg allows, and ends the warning.
    fn watch(&mut self, fix: Option<Fix>, alerts: &mut Alerts, now: Monotonic) {
        let Some(state) = self.state.as_mut() else {
            return;
        };
        let stop = state.stops.get(state.index).filter(|_| !state.arrived);
        let limited = stop.and_then(|stop| {
            let limit = stop.cross_track_limit?;
            (limit.is_finite() && limit > 0.0).then_some((stop, limit))
        });
        let Some((stop, limit)) = limited else {
            (state.off_since, state.on_since) = (None, None);
            alerts.end(&identity(OFF_COURSE), now);
            return;
        };
        let Some(fix) = fix else {
            (state.off_since, state.on_since) = (None, None);
            alerts.unknown(&identity(OFF_COURSE), now);
            return;
        };
        let leg = leg(state.leg_start, stop.point.position, stop.method);
        let distance = leg.offsets(fix.position).cross_track.metres().abs();
        let off = distance > limit;
        let since = if off {
            state.on_since = None;
            *state.off_since.get_or_insert(now)
        } else {
            state.off_since = None;
            *state.on_since.get_or_insert(now)
        };
        let due = now.since(since) >= OFF_COURSE_DELAY;
        let condition = alerts.condition(&identity(OFF_COURSE));
        if !off && due {
            alerts.end(&identity(OFF_COURSE), now);
            return;
        }
        // Off again: what was unknown or over is said anew. Back within, it waits out its ten seconds.
        let said = condition == Some(Condition::Active);
        let unknown = condition == Some(Condition::Unknown);
        if said || !(off && (unknown || due)) {
            return;
        }
        let details = Details {
            values: vec![("distance".into(), distance), ("limit".into(), limit)],
            position: Some(fix.position),
            text: Some(stop.point.name.clone()).filter(|name| !name.is_empty()),
            ..Details::default()
        };
        let raise = Raise {
            identity: identity(OFF_COURSE),
            priority: Priority::Warning,
            details,
        };
        // What there is no room for is counted by the manager.
        let _ = alerts.raise(raise, now);
    }

    /// Raises the arrival and advances, at most one point.
    fn arrive(&mut self, fix: Fix, radius: f64, alerts: &mut Alerts, now: Monotonic) {
        let Some(state) = self.state.as_mut().filter(|state| !state.arrived) else {
            return;
        };
        let Some(stop) = state.stops.get(state.index) else {
            return;
        };
        let end = stop.point.position;
        let leg = leg(state.leg_start, end, stop.method);
        let along = leg.along_track(fix.position).metres();
        let length = leg.length().metres();
        let inside =
            geodesic::inverse(fix.position, end).distance.metres() <= stop.radius.unwrap_or(radius);
        state.held &= inside;
        let within = inside && !state.held;
        let crossed = state.short && along >= length;
        state.short |= along < length;
        if !within && !crossed {
            return;
        }
        // Each arrival is a new one.
        end_leg(alerts, now);
        let details = Details {
            position: Some(end),
            text: Some(stop.point.name.clone()).filter(|name| !name.is_empty()),
            ..Details::default()
        };
        let raise = Raise {
            identity: identity(ARRIVAL),
            priority: Priority::Caution,
            details,
        };
        alerts.raise(raise, now);
        if state.index + 1 < state.stops.len() {
            state.leg_start = end;
            state.index += 1;
            state.short = false;
            state.off_since = None;
            state.on_since = None;
        } else {
            state.arrived = true;
        }
    }
}

#[cfg(test)]
mod tests;
