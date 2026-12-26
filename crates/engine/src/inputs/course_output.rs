//! What the engine says of the active course to an autopilot (SPEC-0145): from the course, the age of
//! its inputs and the time to sentences that the output guard allows, and the caution when it cannot.
//! Pure: writing is the caller's.

use std::borrow::Cow;
use std::time::Duration;

use engine_api::{
    ActiveCourse, Details, Identity, LegMethod, Monotonic, Priority, SteerTo, Subject,
};
use ingest::nmea0183::encode::{self, EncodeError};
use ingest::nmea0183::parse::{
    Apb, ApbData, Bearing, BearingReference, Bod, Bwc, Bwr, CrossTrack, PositionMode, Rmb, RmbData,
    Steer, Talker, Validity, WaypointBearingData, WaypointId, Wpl, Xte, XteData,
};
use ingest::output::{Decision, Notice, Origin, Outgoing, OutputGuard, OutputKind, OutputPolicy};
use navcore::alerts::{Alerts, Raise};
use transport::ConnectionId;

/// The kind of the caution for an output that stopped.
pub const OUTPUT_STOPPED: &str = "output.stopped";

/// A sentence that can be chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CourseSentence {
    Apb,
    Rmb,
    Xte,
    Bod,
    /// BWR on a rhumb line leg, BWC on a great circle leg.
    Bearing,
    /// WPL.
    Waypoint,
    /// Navigation data, a message only.
    Navigation,
    /// Route and waypoint information, a message only.
    Route,
}

/// A sentence to be written, and where.
#[derive(Debug)]
pub struct Ready {
    pub connection: ConnectionId,
    pub outgoing: Outgoing,
}

/// The longest waypoint name sent: the longest with which every sentence fits (Decision 5).
const NAME_LENGTH: usize = 6;

/// How long the output has to be well before the caution ends, so that it does not come and go. Longer
/// than the longest interval of a sentence.
const TROUBLE_HOLDS: Duration = Duration::from_secs(11);

/// The producer of the caution.
const ORIGIN: engine_api::Origin = engine_api::Origin::Engine(Cow::Borrowed("output"));

impl CourseSentence {
    /// The sentence that a connection document names so.
    pub fn named(name: &str) -> Option<Self> {
        Some(match name {
            "apb" => CourseSentence::Apb,
            "rmb" => CourseSentence::Rmb,
            "xte" => CourseSentence::Xte,
            "bod" => CourseSentence::Bod,
            "bearing" => CourseSentence::Bearing,
            "waypoint" => CourseSentence::Waypoint,
            "navigation" => CourseSentence::Navigation,
            "route" => CourseSentence::Route,
            _ => return None,
        })
    }

    /// The sentence the guard knows it as, for a leg of this method.
    fn kind(self, method: LegMethod) -> OutputKind {
        match self {
            CourseSentence::Apb => OutputKind::Apb,
            CourseSentence::Rmb => OutputKind::Rmb,
            CourseSentence::Xte => OutputKind::Xte,
            CourseSentence::Bod => OutputKind::Bod,
            CourseSentence::Bearing => match method {
                LegMethod::Rhumb => OutputKind::Bwr,
                LegMethod::GreatCircle => OutputKind::Bwc,
            },
            CourseSentence::Waypoint => OutputKind::Wpl,
            CourseSentence::Navigation => OutputKind::NavigationPgn,
            CourseSentence::Route => OutputKind::RoutePgn,
        }
    }
}

/// The course output of an engine.
#[derive(Debug)]
pub struct CourseOutput {
    to: Option<(ConnectionId, Vec<CourseSentence>)>,
    /// `None` only if the default policy were refused, and then nothing is ever sent.
    guard: Option<OutputGuard>,
    /// The sentences that the guard says have stopped.
    stopped: Vec<OutputKind>,
    /// When something was last wrong.
    trouble: Option<Monotonic>,
    /// The chosen connection went away.
    orphaned: bool,
    /// A replayed log has moved the course, and the skipper has not touched it since.
    replayed: bool,
    cautioned: bool,
    ready: Vec<Ready>,
}

impl Default for CourseOutput {
    fn default() -> Self {
        Self {
            to: None,
            guard: OutputGuard::new(OutputPolicy::default()).ok(),
            stopped: Vec::new(),
            trouble: None,
            orphaned: false,
            replayed: false,
            cautioned: false,
            ready: Vec::new(),
        }
    }
}

fn identity() -> Identity {
    Identity {
        kind: OUTPUT_STOPPED.into(),
        subject: Subject::OwnVessel,
        origin: ORIGIN,
    }
}

impl CourseOutput {
    /// Chooses the connection and the sentences; `None` sends nothing. Takes effect at the next step.
    pub fn choose(&mut self, to: Option<(ConnectionId, Vec<CourseSentence>)>) {
        // The same choice again changes nothing: what has been sent and what is wrong stay.
        if to == self.to && !self.orphaned {
            return;
        }
        self.to = to;
        self.orphaned = false;
        if self.to.is_none() {
            self.replayed = false;
            self.rest();
        } else {
            // Another choice takes back nothing of what is wrong.
            self.reset();
        }
    }

    /// The connection that is wanted is not there: nothing is sent, and what was being sent is
    /// cautioned.
    pub fn lose(&mut self) {
        if self.to.is_some() {
            self.to = None;
            self.rest();
            self.orphaned = true;
        }
    }

    /// Says that a connection is gone: its id may be given to another, which must not inherit the
    /// output.
    pub fn removed(&mut self, connection: ConnectionId) {
        if self.connection() == Some(connection) {
            self.to = None;
            self.rest();
            self.orphaned = true;
        }
    }

    /// The connection chosen.
    pub fn connection(&self) -> Option<ConnectionId> {
        self.to.as_ref().map(|(connection, _)| *connection)
    }

    /// Forgets what was on: nothing is stopped that was not meant to send.
    fn rest(&mut self) {
        self.reset();
        self.trouble = None;
    }

    /// Switches every sentence of the guard off and forgets what was waiting.
    fn reset(&mut self) {
        if let Some(guard) = &mut self.guard {
            for kind in OutputKind::ALL {
                guard.set_enabled(Duration::ZERO, kind, false);
            }
        }
        self.stopped.clear();
        self.ready.clear();
    }

    /// Does what is due now. `age` is that of the position, `replaying` whether a log is being read.
    pub fn step(
        &mut self,
        course: Option<&ActiveCourse>,
        age: Option<Duration>,
        replaying: bool,
        alerts: &mut Alerts,
        now: Monotonic,
    ) {
        match course.filter(|_| self.to.is_some()) {
            Some(_) if replaying => {
                self.rest();
                self.replayed = true;
            }
            // A course that the skipper has not touched in this run waits for them (ADR-0032).
            Some(course) if course.restored => self.rest(),
            Some(course) => {
                self.replayed = false;
                self.send(course, age, now);
            }
            None => {
                self.replayed = false;
                self.rest();
            }
        }
        self.caution(alerts, now);
    }

    fn send(&mut self, course: &ActiveCourse, age: Option<Duration>, now: Monotonic) {
        let (Some((connection, chosen)), Some(guard)) = (&self.to, &mut self.guard) else {
            return;
        };
        let at = Duration::from_nanos(now.as_nanos());
        let wanted: Vec<OutputKind> = chosen.iter().map(|s| s.kind(course.method)).collect();
        for kind in OutputKind::ALL {
            let on = wanted.contains(&kind);
            guard.set_enabled(at, kind, on);
            if !on {
                self.stopped.retain(|&stopped| stopped != kind);
            }
        }
        // With no position there is nothing to compute from, however long ago the last one was.
        let age = age.filter(|_| course.values.is_some());
        let age = age.unwrap_or(Duration::MAX);
        let mut notices = Vec::new();
        for kind in wanted {
            // A waypoint with no name says nothing an autopilot can use.
            if kind == OutputKind::Wpl && name(&course.destination.name).is_none() {
                self.stopped.retain(|&stopped| stopped != kind);
                continue;
            }
            let outcome = guard.submit(at, kind, Origin::Engine, age, |talker| {
                sentence(kind, talker, course)
            });
            notices.extend(outcome.notice);
            if let Decision::Send(sentence) = outcome.decision {
                self.ready.push(Ready {
                    connection: *connection,
                    outgoing: sentence.into(),
                });
            }
        }
        notices.extend(guard.tick(at));
        for notice in notices {
            match notice {
                Notice::Stopped { kind, .. } => self.stopped.push(kind),
                Notice::Resumed { kind } => self.stopped.retain(|&stopped| stopped != kind),
            }
        }
    }

    fn caution(&mut self, alerts: &mut Alerts, now: Monotonic) {
        if !self.stopped.is_empty() {
            self.trouble = Some(now);
        }
        self.trouble = self
            .trouble
            .filter(|&trouble| now.since(trouble) < TROUBLE_HOLDS);
        let stopped = self.orphaned || self.replayed || self.trouble.is_some();
        if stopped == self.cautioned {
            return;
        }
        self.cautioned = stopped;
        if stopped {
            let raise = Raise {
                identity: identity(),
                priority: Priority::Caution,
                details: Details::default(),
            };
            alerts.raise(raise, now);
        } else {
            alerts.end(&identity(), now);
        }
    }

    /// Says that a sentence could not be handed over or written.
    pub fn unsent(&mut self, now: Monotonic) {
        if self.to.is_some() {
            self.trouble = Some(now);
        }
    }

    /// The sentences since the last call.
    pub fn take(&mut self) -> Vec<Ready> {
        std::mem::take(&mut self.ready)
    }
}

/// A name cleaned and cut to what a sentence holds; `None` when nothing is left.
fn name(text: &str) -> Option<WaypointId> {
    let kept: String = text
        .chars()
        .filter(|&c| WaypointId::for_output(c.encode_utf8(&mut [0; 4])).is_ok())
        .take(NAME_LENGTH)
        .collect();
    WaypointId::for_output(kept.trim()).ok()
}

fn sentence(
    kind: OutputKind,
    talker: Talker,
    course: &ActiveCourse,
) -> Result<String, EncodeError> {
    // The guard does not call this for a value too old, and without values the age is that.
    let Some(values) = course.values else {
        return Err(EncodeError::Void);
    };
    let destination = name(&course.destination.name);
    let position = Some(course.destination.position);
    let cross_track = Some(CrossTrack {
        distance: values.cross_track,
        steer: values.steer.map(|side| match side {
            SteerTo::Port => Steer::Left,
            SteerTo::Starboard => Steer::Right,
        }),
    });
    let true_bearing = |angle| {
        Some(Bearing {
            angle,
            reference: BearingReference::True,
        })
    };
    let mode = Some(PositionMode::Autonomous);
    let waypoint_bearing = || {
        Validity::Valid(WaypointBearingData {
            time: None,
            position,
            bearing_true: Some(values.bearing),
            bearing_magnetic: None,
            distance: Some(values.distance),
            waypoint: destination.clone(),
            mode,
        })
    };
    match kind {
        OutputKind::Apb => encode::apb(
            talker,
            &Apb {
                talker,
                status: Validity::Valid(ApbData {
                    cross_track,
                    arrival_circle_entered: Some(course.arrived),
                    perpendicular_passed: Some(course.arrived),
                    bearing_origin_to_destination: true_bearing(values.track),
                    destination,
                    bearing_to_destination: true_bearing(values.bearing),
                    heading_to_steer: true_bearing(values.bearing),
                    mode,
                }),
            },
        ),
        OutputKind::Rmb => encode::rmb(
            talker,
            &Rmb {
                talker,
                status: Validity::Valid(RmbData {
                    cross_track,
                    origin: None,
                    destination,
                    destination_position: position,
                    range: Some(values.distance),
                    bearing: Some(values.bearing),
                    closing_velocity: values.closing_speed,
                    arrival: Some(course.arrived),
                    mode,
                }),
            },
        ),
        OutputKind::Xte => encode::xte(
            talker,
            &Xte {
                talker,
                status: Validity::Valid(XteData { cross_track, mode }),
            },
        ),
        OutputKind::Bod => encode::bod(
            talker,
            &Bod {
                talker,
                bearing_true: Some(values.track),
                bearing_magnetic: None,
                destination,
                origin: None,
            },
        ),
        OutputKind::Bwc => encode::bwc(
            talker,
            &Bwc {
                talker,
                status: waypoint_bearing(),
            },
        ),
        OutputKind::Bwr => encode::bwr(
            talker,
            &Bwr {
                talker,
                status: waypoint_bearing(),
            },
        ),
        OutputKind::Wpl => encode::wpl(
            talker,
            &Wpl {
                talker,
                position,
                name: destination,
            },
        ),
        // No sentence says these; they are messages.
        OutputKind::CrossTrackPgn | OutputKind::NavigationPgn | OutputKind::RoutePgn => {
            Err(EncodeError::Void)
        }
    }
}

#[cfg(test)]
mod tests;
