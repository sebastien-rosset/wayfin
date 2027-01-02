//! Routing profiles as a client reads them, and a route checked with one (SPEC-0194). SI units.

use std::sync::atomic::{AtomicBool, Ordering};

use geodesy::{Distance, Position};

use crate::{
    CheckPoint, Finding, Leg, LegMargins, LegMethod, LegSet, LegWarning, RouteCheck, RoutePoint,
    When,
};

/// When a route is sailed: an input of each calculation, never part of a profile (SPEC-0197).
///
/// A client gives its time as a [`When`]; the engine's own time is in milliseconds since 1970-01-01
/// UTC. A speed is over the ground in metres per second.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RouteTiming<T = i64> {
    /// No time: what holds at every time the route might be sailed.
    Any,
    /// Leaving the first point at a time.
    Departing {
        /// When.
        at: T,
        /// How fast, on every leg.
        speed: f64,
    },
    /// Reaching the last point at a time.
    Arriving {
        /// When.
        at: T,
        /// How fast, on every leg.
        speed: f64,
    },
}

impl<T> RouteTiming<T> {
    /// The same timing with its time, if it has one, made by `resolve`, which is told what the
    /// time is.
    ///
    /// # Errors
    ///
    /// What `resolve` gives.
    pub fn try_map<U, E>(
        self,
        resolve: impl FnOnce(&str, T) -> Result<U, E>,
    ) -> Result<RouteTiming<U>, E> {
        Ok(match self {
            Self::Any => RouteTiming::Any,
            Self::Departing { at, speed } => RouteTiming::Departing {
                at: resolve("departure", at)?,
                speed,
            },
            Self::Arriving { at, speed } => RouteTiming::Arriving {
                at: resolve("arrival", at)?,
                speed,
            },
        })
    }
}

/// One leg of a checked route.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CheckedLeg {
    /// When it is begun; `None` with no timing.
    pub departs: Option<i64>,
    /// When it is ended.
    pub arrives: Option<i64>,
    /// Whether it kept the night margins: there is, or with no timing may be, darkness on it.
    pub night: bool,
    /// The set it was judged by; `None` for the wanted values.
    pub set: Option<LegSet>,
}

/// The predicted water that a leg was checked with (SPEC-0283), m above the stations' datums.
#[derive(Debug, Clone, PartialEq)]
pub struct LegWater {
    /// The lowest height.
    pub lowest: f64,
    /// The highest.
    pub highest: f64,
    /// The lowest height below the mean sea level of its station, m; what counts where a chart
    /// sounds from mean sea level.
    pub lowest_from_mean: f64,
    /// The ids of the tide stations the heights are from.
    pub stations: Vec<String>,
}

/// The dimensions of the boat that a route is for, in metres (ADR-0018).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoatDimensions {
    /// The draft.
    pub draft: f64,
    /// The height above the water.
    pub air_draft: f64,
    /// The width.
    pub beam: f64,
}

/// The settings of a routing profile, in SI units. Clearances are measured from the hull.
///
/// What each may be is declared once, by the `route` crate.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProfileSettings {
    /// Under the keel.
    pub under_keel: f64,
    /// Above the mast.
    pub overhead: f64,
    /// From land and coastline.
    pub land: f64,
    /// From shoals, dangers and unsurveyed water.
    pub dangers: f64,
    /// From marks with a light.
    pub lit_marks: f64,
    /// From marks without one.
    pub unlit_marks: f64,
    /// From structures in the water.
    pub structures: f64,
    /// The margin of position of zones of confidence C, D and U.
    pub zone_margin: f64,
    /// How far off a lane's direction, or off square to it, a course is not noted, in radians.
    pub lane_angle: f64,
    /// The margin below the charted clearance of a cable with no safe one; `None`, as in
    /// Standard, for such a cable to be in the way.
    pub cable_margin: Option<f64>,
    /// How much longer a way may be to stay in a dredged channel, as a part of its length
    /// (SPEC-0204): 0 to 1.
    pub channel_preference: f64,
    /// How much longer a way may be to keep clear of charted water turbulence, as a part of the
    /// length that it would run through it (SPEC-0230): 0 to 5, and 0 for none of it.
    pub turbulence_detour: f64,
    /// The least distance from a position of a race course that is rounded or passed between
    /// (SPEC-0231).
    pub course_mark: f64,
    /// Whether the traffic rules are heeded; they are in Standard.
    pub traffic_rules: bool,
    /// Whether to keep out of fairways where there is water outside; not in Standard.
    pub avoid_ship_channels: bool,
    /// Whether to keep clear of traffic schemes; not in Standard.
    pub avoid_schemes: bool,
    /// How far to keep from a scheme that is avoided, in metres.
    pub scheme_distance: f64,
}

/// The margins of one set other than the wanted passage one (ADR-0020), in metres. What a set
/// does not have, as the clearance above the mast, is the same in every set.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Margins {
    /// Under the keel.
    pub under_keel: f64,
    /// From land and coastline.
    pub land: f64,
    /// From shoals, dangers and unsurveyed water.
    pub dangers: f64,
    /// From marks with a light.
    pub lit_marks: f64,
    /// From marks without one.
    pub unlit_marks: f64,
    /// From structures in the water.
    pub structures: f64,
    /// The margin of position of zones of confidence C, D and U.
    pub zone_margin: f64,
}

/// What applies when leaving and arriving, day and night.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CloseQuarters {
    /// Its margins.
    pub margins: Margins,
    /// The longest a way under them may be, from one end.
    pub length: f64,
}

/// The height of the sun below which a profile's night begins and ends (ADR-0017).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum NightBegins {
    /// The sun is down: -0.833°, the almanac's sunset.
    #[default]
    Sunset,
    /// The end of civil twilight: -6°.
    CivilTwilight,
    /// The end of nautical twilight: -12°.
    NauticalTwilight,
    /// The end of astronomical twilight: -18°.
    AstronomicalTwilight,
}

impl NightBegins {
    /// The height of the sun's centre at which night begins, in degrees.
    #[must_use]
    pub const fn sun_elevation_degrees(self) -> f64 {
        match self {
            Self::Sunset => -0.833,
            Self::CivilTwilight => -6.0,
            Self::NauticalTwilight => -12.0,
            Self::AstronomicalTwilight => -18.0,
        }
    }
}

/// A routing profile.
#[derive(Debug, Clone, PartialEq)]
pub struct RoutingProfile {
    /// The name of its file, or `standard` for the shipped one.
    pub id: String,
    /// What the crew calls it.
    pub name: String,
    /// Every setting by day; on passage, the wanted values.
    pub settings: ProfileSettings,
    /// Every setting at night: the safer of day and night.
    pub night: ProfileSettings,
    /// When its night begins and ends.
    pub night_begins: NightBegins,
    /// What is never passed on passage, day and night.
    pub minimum: Margins,
    /// The set for leaving and arriving.
    pub close_quarters: CloseQuarters,
    /// The longest a solve may take, in seconds (SPEC-0206).
    pub solve_time_limit: f64,
    /// The names of the settings that are less safe than those of the shipped Standard profile;
    /// `night.<name>`, `minimum.<name>` or `close_quarters.<name>` for one of a set other than the
    /// wanted one by day.
    pub less_safe: Vec<String>,
}

/// A profile in a list: readable, or not.
#[derive(Debug, Clone, PartialEq)]
pub struct ProfileEntry {
    /// The name of its file, or `standard`.
    pub id: String,
    /// The profile, or everything that is wrong with its document.
    pub profile: Result<RoutingProfile, Vec<String>>,
}

/// The routing profiles of a data directory, read.
pub trait ProfileRead {
    /// Standard, then the documents in the order of their ids.
    ///
    /// # Errors
    ///
    /// The folder of the profiles cannot be read.
    fn routing_profiles(&self) -> Result<Vec<ProfileEntry>, String>;
}

/// A route checked with a profile.
#[derive(Debug, Clone, PartialEq)]
pub struct CheckedRoute {
    /// The profile that gave the margins.
    pub profile: RoutingProfile,
    /// Each leg of the line: when it is sailed, and which margins it kept.
    pub legs: Vec<CheckedLeg>,
    /// What the chart says of the route at those margins (SPEC-0193).
    pub check: RouteCheck,
    /// Where a leg that names a set does not keep a wanted margin: what is there and how near it
    /// comes.
    pub warnings: Vec<Finding>,
    /// The water of each leg; `None` where no tide station is near it (SPEC-0283).
    pub water: Vec<Option<LegWater>>,
}

/// What a route is wanted for (ADR-0018, SPEC-0199).
#[derive(Debug, Clone, PartialEq)]
pub struct RoutingProblem {
    /// Where it starts.
    pub start: Position,
    /// Where it goes.
    pub goal: Position,
    /// The boat; `None` for the one of the `design.*` settings.
    pub boat: Option<BoatDimensions>,
    /// The routing profile, or none for the shipped Standard.
    pub profile: Option<String>,
    /// When it is sailed.
    pub timing: RouteTiming<When>,
    /// The race course to sail on the way (SPEC-0231); `None` for none.
    pub course: Option<RaceCourse>,
}

/// The side that a mark is left on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoundingSide {
    /// The mark is on the boat's port side: round it anticlockwise, seen from above.
    Port,
    /// The mark is on the boat's starboard side.
    Starboard,
}

/// One element of a race course (SPEC-0231).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CourseElement {
    /// A mark to leave on a side.
    Mark {
        /// Where it is.
        at: Position,
        /// On which side.
        leave: RoundingSide,
    },
    /// A line to pass between its ends: a gate, a start line or a finish line.
    Line {
        /// Its two ends.
        ends: [Position; 2],
        /// The direction to cross it in, as the true bearing in radians that the crossing is
        /// within a quarter turn of; `None` for either way.
        toward: Option<f64>,
    },
}

/// A race course (SPEC-0231).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RaceCourse {
    /// What to sail, in order.
    pub elements: Vec<CourseElement>,
    /// Areas that no leg may enter, each as its corners in order.
    pub keep_out: Vec<Vec<Position>>,
}

/// What the router answers.
#[derive(Debug, Clone, PartialEq)]
pub enum RouteAnswer {
    /// A route. The check finds it clear, but for a way out of a berth or into one that rests on
    /// a charted depth less than the draft, unknown or unsurveyed, or nearer than close quarters
    /// keep, which the warnings name.
    Route(Box<PlannedRoute>),
    /// No route.
    NoRoute(NoRoute),
}

/// A route that the router found.
#[derive(Debug, Clone, PartialEq)]
pub struct PlannedRoute {
    /// From the start to the goal, with rhumb legs, each naming its set.
    pub points: Vec<CheckPoint>,
    /// How long it is.
    pub length: Distance,
    /// What `check_route` answers for these points with the same boat, profile and timing.
    pub checked: CheckedRoute,
    /// Whether the profile's time limit ended the search: a route that keeps more of the wanted
    /// margins may be there.
    pub cut_short: bool,
}

impl PlannedRoute {
    /// The points as a saved route keeps them, each leg with its set and warnings.
    #[must_use]
    pub fn route_points(&self) -> Vec<RoutePoint> {
        let warnings = |leg: usize| {
            self.checked
                .warnings
                .iter()
                .filter(move |found| found.leg == leg)
                .map(|found| LegWarning {
                    kind: found.kind.clone(),
                    position: found.position,
                    distance: found.distance,
                })
        };
        self.points
            .iter()
            .enumerate()
            .map(|(index, point)| {
                let leg = index.checked_sub(1);
                RoutePoint {
                    extras: Default::default(),
                    position: point.position,
                    name: String::new(),
                    waypoint: None,
                    leg: Leg {
                        method: if index == 0 {
                            LegMethod::default()
                        } else {
                            point.method
                        },
                        ..Leg::default()
                    },
                    margins: leg.and_then(|leg| {
                        let set = self.checked.legs.get(leg)?.set?;
                        Some(LegMargins {
                            set,
                            warnings: warnings(leg).collect(),
                        })
                    }),
                }
            })
            .collect()
    }
}

/// Why there is no route.
#[derive(Debug, Clone, PartialEq)]
pub enum NoRoute {
    /// The start and the goal are farther apart than the router reaches.
    TooFar,
    /// The area between them holds more than the router takes.
    TooMuch,
    /// The margins cannot be kept at the start; what blocks there.
    StartNotClear(Vec<Binding>),
    /// The margins cannot be kept at the goal; what blocks there.
    GoalNotClear(Vec<Binding>),
    /// No clear way was found: what stands on from the place nearest the other end that was
    /// reached; empty where that is not known.
    NoWay(Vec<Binding>),
    /// The profile's time limit was reached before a checked route was found. There may be one.
    OutOfTime,
}

/// What closes a way, and which of the boat's limits that is (SPEC-0206).
#[derive(Debug, Clone, PartialEq)]
pub struct Binding {
    /// What is there, where, and what it charts.
    pub found: Finding,
    /// The limit it is against; `None` where it is none of the boat's, as water on no chart.
    pub limit: Option<Limit>,
}

/// A limit of the boat or its profile, with its value as the search had lowered it when it gave up
/// (SPEC-0203), in metres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Limit {
    /// Water of the draft and this much under the keel.
    Depth {
        /// The boat's draft.
        draft: f64,
        /// The clearance under the keel.
        under_keel: f64,
    },
    /// Passing under with this much above the mast.
    Overhead {
        /// The boat's height above the water.
        air_draft: f64,
        /// The clearance above the mast.
        overhead: f64,
    },
    /// Keeping off something: the margin from the hull, and the width of the hull.
    Clearance {
        /// What is kept off.
        from: Clearance,
        /// The margin that was still wanted.
        metres: f64,
        /// The boat's beam.
        beam: f64,
    },
    /// Entry that is prohibited.
    Entry,
    /// A traffic lane's direction.
    Lane,
    /// A traffic separation zone or line, which is only crossed.
    Separation,
}

/// What a margin of position is kept from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Clearance {
    /// Land and coastline.
    Land,
    /// Structures in the water.
    Structures,
    /// Marks.
    Marks,
}

/// A client's word to long work, such as a solve (SPEC-0206) or a chart import (SPEC-0198), that
/// it is no longer wanted: given to the work, and told from any thread.
#[derive(Debug, Default)]
pub struct Stop(AtomicBool);

impl Stop {
    /// Ends the work that was given this.
    pub fn stop(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    /// Whether [`Stop::stop`] was called.
    #[must_use]
    pub fn stopped(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

#[cfg(test)]
mod tests;
