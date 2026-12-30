//! What the engine says of the active course to an autopilot (SPEC-0145): from the course, the age of
//! its inputs and the time to sentences, or NMEA 2000 messages for a gateway (SPEC-0152), that the
//! output guard allows, and the caution when it cannot.
//! Pure: writing is the caller's.

use std::borrow::Cow;
use std::time::Duration;

use engine_api::{
    ActiveCourse, Details, Identity, LegMethod, Monotonic, OutputFault, OutputState, Priority,
    SteerTo, Subject,
};
use geodesy::Angle;
use ingest::n2k::course::{Arrival, Calculation, CourseValues, Navigation, Waypoint};
use ingest::nmea0183::encode::{self, EncodeError};
use ingest::nmea0183::parse::{
    Apb, ApbData, Bearing, BearingReference, Bod, Bwc, Bwr, CrossTrack, PositionMode, Rmb, RmbData,
    Steer, Talker, Validity, WaypointBearingData, WaypointId, Wpl, Xte, XteData,
};
use ingest::output::{
    Decision, Notice, Origin, Outgoing, OutputGuard, OutputKind, OutputPolicy, StopReason,
};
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

/// The reference of the bearings that can say only one (SPEC-0170).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CourseBearings {
    /// As a magnetic compass reads them.
    #[default]
    Magnetic,
    True,
}

impl CourseBearings {
    /// The reference that a connection document names so.
    pub fn named(name: &str) -> Option<Self> {
        match name {
            "magnetic" => Some(CourseBearings::Magnetic),
            "true" => Some(CourseBearings::True),
            _ => None,
        }
    }
}

impl CourseSentence {
    /// What a connection document calls it.
    pub fn name(self) -> &'static str {
        match self {
            CourseSentence::Apb => "apb",
            CourseSentence::Rmb => "rmb",
            CourseSentence::Xte => "xte",
            CourseSentence::Bod => "bod",
            CourseSentence::Bearing => "bearing",
            CourseSentence::Waypoint => "waypoint",
            CourseSentence::Navigation => "navigation",
            CourseSentence::Route => "route",
        }
    }
}

/// The fault that a client reads for why the guard stopped an output.
pub(crate) fn fault(reason: StopReason) -> OutputFault {
    match reason {
        StopReason::Stale => OutputFault::Stale,
        StopReason::Silent => OutputFault::Silent,
        StopReason::Origin | StopReason::Invalid => OutputFault::Unwritable,
    }
}

/// What is to be written, and where.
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

    /// Whether a gateway connection (`messages`) or one of NMEA 0183 can carry it.
    pub fn carried_by(self, messages: bool) -> bool {
        match self {
            CourseSentence::Xte => true,
            CourseSentence::Navigation | CourseSentence::Route => messages,
            CourseSentence::Apb
            | CourseSentence::Rmb
            | CourseSentence::Bod
            | CourseSentence::Bearing
            | CourseSentence::Waypoint => !messages,
        }
    }

    /// What the guard knows it as, for a leg of this method on such a connection.
    fn kind(self, method: LegMethod, messages: bool) -> OutputKind {
        match self {
            CourseSentence::Xte if messages => OutputKind::CrossTrackPgn,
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
    /// The connection is a gateway that takes messages.
    messages: bool,
    bearings: CourseBearings,
    /// The sequence identifier of the messages that go together.
    sid: u8,
    /// The date and time now, in milliseconds since 1970 UTC, as the boat's sources say.
    utc: Option<i64>,
    /// `None` only if the default policy were refused, and then nothing is ever sent.
    guard: Option<OutputGuard>,
    /// The sentences that the guard says have stopped, and why.
    stopped: Vec<(OutputKind, StopReason)>,
    /// What has been written since the outputs were switched.
    sent: Vec<OutputKind>,
    /// When a write last failed.
    failed: Option<Monotonic>,
    /// The method of the leg that is being written; `None` while nothing is.
    method: Option<LegMethod>,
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
            messages: false,
            bearings: CourseBearings::default(),
            sid: 0,
            utc: None,
            guard: OutputGuard::new(OutputPolicy::default()).ok(),
            stopped: Vec::new(),
            sent: Vec::new(),
            failed: None,
            method: None,
            trouble: None,
            orphaned: false,
            replayed: false,
            cautioned: false,
            ready: Vec::new(),
        }
    }
}

pub(super) fn identity() -> Identity {
    Identity {
        kind: OUTPUT_STOPPED.into(),
        subject: Subject::OwnVessel,
        origin: ORIGIN,
    }
}

impl CourseOutput {
    /// Chooses the connection and the sentences; `None` sends nothing. Takes effect at the next step.
    pub fn choose(&mut self, to: Option<(ConnectionId, Vec<CourseSentence>)>) {
        self.set(to, false);
    }

    /// As [`choose`](Self::choose), for a gateway that takes messages.
    pub fn choose_gateway(&mut self, to: (ConnectionId, Vec<CourseSentence>)) {
        self.set(Some(to), true);
    }

    fn set(&mut self, to: Option<(ConnectionId, Vec<CourseSentence>)>, messages: bool) {
        // The same choice again changes nothing: what has been sent and what is wrong stay.
        if to == self.to && messages == self.messages && !self.orphaned {
            return;
        }
        self.to = to;
        self.messages = messages;
        self.orphaned = false;
        if self.to.is_none() {
            self.replayed = false;
            self.rest();
        } else {
            // Another choice takes back nothing of what is wrong.
            self.reset();
        }
    }

    /// Chooses the reference of the bearings. Takes effect at the next step.
    pub fn set_bearings(&mut self, bearings: CourseBearings) {
        self.bearings = bearings;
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
        self.sent.clear();
        self.method = None;
        self.ready.clear();
    }

    /// Gives the date and time of now, when a source says it.
    pub fn set_clock(&mut self, utc: Option<i64>) {
        self.utc = utc;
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
            // Nor is a course that no instrument may steer by.
            Some(course) if !course.may_steer() => {
                self.replayed = false;
                self.rest();
            }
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
        let messages = self.messages;
        self.method = Some(course.method);
        let wanted: Vec<OutputKind> = chosen
            .iter()
            .map(|s| s.kind(course.method, messages))
            .collect();
        for kind in OutputKind::ALL {
            let on = wanted.contains(&kind);
            guard.set_enabled(at, kind, on);
            if !on {
                self.stopped.retain(|&(stopped, _)| stopped != kind);
                self.sent.retain(|&sent| sent != kind);
            }
        }
        // With no position there is nothing to compute from, however long ago the last one was.
        let age = age.filter(|_| course.values.is_some());
        let age = age.unwrap_or(Duration::MAX);
        let mut notices = Vec::new();
        for kind in wanted {
            // A waypoint with no name says nothing an autopilot can use.
            if kind == OutputKind::Wpl && name(&course.destination.name).is_none() {
                self.stopped.retain(|&(stopped, _)| stopped != kind);
                continue;
            }
            let bearings = self.bearings;
            let outcome = if messages {
                let (sid, utc) = (self.sid, self.utc);
                guard.submit_message(at, kind, Origin::Engine, age, || {
                    message(kind, sid, utc, course, bearings)
                })
            } else {
                guard.submit(at, kind, Origin::Engine, age, |talker| {
                    sentence(kind, talker, course, bearings)
                })
            };
            notices.extend(outcome.notice);
            let outgoing = match outcome.decision {
                Decision::Send(sentence) => Outgoing::from(sentence),
                Decision::Message(message) => Outgoing::from(message),
                Decision::Hold(_) => continue,
            };
            if !self.sent.contains(&kind) {
                self.sent.push(kind);
            }
            self.ready.push(Ready {
                connection: *connection,
                outgoing,
            });
        }
        // 253 to 255 say that there is no identifier.
        self.sid = (self.sid + 1) % 253;
        notices.extend(guard.tick(at));
        for notice in notices {
            match notice {
                Notice::Stopped { kind, reason } => self.stopped.push((kind, reason)),
                Notice::Resumed { kind } => self.stopped.retain(|&(stopped, _)| stopped != kind),
            }
        }
    }

    fn caution(&mut self, alerts: &mut Alerts, now: Monotonic) {
        if !self.stopped.is_empty() {
            self.trouble = Some(now);
        }
        let holds = |when: &Monotonic| now.since(*when) < TROUBLE_HOLDS;
        self.failed = self.failed.filter(holds);
        self.trouble = self.trouble.filter(holds);
        let stopped = self.orphaned || self.replayed || self.trouble.is_some();
        if alerts.restored(&identity()) {
            // Judged once there has been time for the trouble to show again (SPEC-0214).
            if !stopped && now.since(alerts.restored_at()) < TROUBLE_HOLDS {
                return;
            }
            self.cautioned = !stopped;
        }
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
            self.failed = Some(now);
        }
    }

    /// What one of the chosen is doing.
    pub fn state(&self, sentence: CourseSentence) -> OutputState {
        let Some(method) = self.method else {
            return OutputState::Waiting;
        };
        if self.failed.is_some() {
            return OutputState::Stopped(OutputFault::WriteFailed);
        }
        let kind = sentence.kind(method, self.messages);
        if let Some(&(_, reason)) = self.stopped.iter().find(|(stopped, _)| *stopped == kind) {
            OutputState::Stopped(fault(reason))
        } else if self.sent.contains(&kind) {
            OutputState::Sending
        } else {
            OutputState::Waiting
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

/// The values of one of the three messages.
fn message(
    kind: OutputKind,
    sid: u8,
    utc: Option<i64>,
    course: &ActiveCourse,
    bearings: CourseBearings,
) -> CourseValues<'_> {
    let destination = Waypoint {
        name: &course.destination.name,
        position: course.destination.position,
    };
    if kind == OutputKind::RoutePgn {
        return CourseValues::Route {
            name: course.route.as_ref().map_or("", |route| &route.name),
            origin: Waypoint {
                name: "",
                position: course.leg_start,
            },
            destination,
        };
    }
    // The guard does not call this for a value too old, and without values the age is that. Were it
    // to, a cross track error that is not a number is refused.
    let Some(values) = course.values else {
        return CourseValues::CrossTrack {
            sid,
            to_port: f64::NAN,
        };
    };
    if kind == OutputKind::CrossTrackPgn {
        let to_port = match values.steer {
            Some(SteerTo::Starboard) => -values.cross_track,
            Some(SteerTo::Port) | None => values.cross_track,
        };
        return CourseValues::CrossTrack { sid, to_port };
    }
    // Without a variation there is nothing to say in magnetic: an angle that is not a number is
    // refused, so that nothing true is sent in its place.
    let (reference, track, bearing) = match (bearings, values.magnetic) {
        (CourseBearings::True, _) => (BearingReference::True, values.track, values.bearing),
        (CourseBearings::Magnetic, Some(magnetic)) => {
            (BearingReference::Magnetic, magnetic.track, magnetic.bearing)
        }
        (CourseBearings::Magnetic, None) => {
            let none = Angle::from_radians(f64::NAN);
            (BearingReference::Magnetic, none, none)
        }
    };
    CourseValues::Navigation {
        sid,
        leg: Navigation {
            distance: values.distance,
            calculation: match course.method {
                LegMethod::Rhumb => Calculation::Rhumbline,
                LegMethod::GreatCircle => Calculation::GreatCircle,
            },
            arrived: course.arrived,
            reference,
            leg_bearing: track,
            bearing,
            destination: course.destination.position,
            closing_speed: values.closing_speed,
            arrival: utc
                .zip(values.time_to_go)
                .and_then(|(now, to_go)| arrival(now, to_go)),
        },
    }
}

/// The time of arrival, `to_go` seconds after `now`; `None` when its date does not fit the message.
fn arrival(now: i64, to_go: f64) -> Option<Arrival> {
    const DAY: f64 = 86_400.0;
    let seconds = now as f64 / 1000.0 + to_go;
    let date = (seconds / DAY).floor();
    // The two highest values of the field say that there is no date.
    (0.0..=65_532.0).contains(&date).then_some(Arrival {
        date: date as u16,
        seconds: seconds - date * DAY,
    })
}

fn sentence(
    kind: OutputKind,
    talker: Talker,
    course: &ActiveCourse,
    bearings: CourseBearings,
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
    let magnetic_bearing = values.magnetic.map(|magnetic| magnetic.bearing);
    let magnetic_track = values.magnetic.map(|magnetic| magnetic.track);
    // The one reference of the fields that have only one (SPEC-0170).
    let in_reference = |true_angle, magnetic_angle: Option<Angle>| match bearings {
        CourseBearings::True => Ok(true_bearing(true_angle)),
        CourseBearings::Magnetic => magnetic_angle
            .map(|angle| {
                Some(Bearing {
                    angle,
                    reference: BearingReference::Magnetic,
                })
            })
            .ok_or(EncodeError::Void),
    };
    let mode = Some(PositionMode::Autonomous);
    let waypoint_bearing = || {
        Validity::Valid(WaypointBearingData {
            time: None,
            position,
            bearing_true: Some(values.bearing),
            bearing_magnetic: magnetic_bearing,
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
                    bearing_origin_to_destination: in_reference(values.track, magnetic_track)?,
                    destination,
                    bearing_to_destination: in_reference(values.bearing, magnetic_bearing)?,
                    heading_to_steer: in_reference(values.bearing, magnetic_bearing)?,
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
                bearing_magnetic: magnetic_track,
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
        OutputKind::CrossTrackPgn
        | OutputKind::NavigationPgn
        | OutputKind::RoutePgn
        | OutputKind::Relay(_) => Err(EncodeError::Void),
    }
}

#[cfg(test)]
mod tests;
