//! The course that another device says it is steering (SPEC-0069).
//!
//! A plotter tells its course in many small messages. The store keeps the last one of each type from
//! each sender ([`crate::store::Store::apply_course`]), and a reader gets a [`ReceivedCourse`] put
//! together from those that are fresh and speak of the same leg. It is for showing only: it is a type
//! of its own, so that nothing can take it for the engine's course. Nothing here knows a sentence.

// Indexing can panic; this module goes through `get` and iterators (criterion 13).
#![deny(clippy::indexing_slicing)]

use std::sync::Arc;
use std::time::Duration;

use geodesy::{Angle, Position};

use crate::store::{ChangeReason, Monotonic, SourceId};
use crate::targets::named;

/// How long a statement counts.
pub const FRESH_FOR: Duration = Duration::from_secs(5);
/// How long a sender that is not heard any more is kept.
pub const KEPT_FOR: Duration = Duration::from_secs(60);
/// How long a better sender must have had a course before it is shown again.
pub const FAILBACK: Duration = Duration::from_secs(5);
/// Most senders that are kept.
pub const MAX_SENDERS: usize = 16;
/// Most types of statement of one sender: more than any protocol has for this.
const MAX_STATEMENTS: usize = 16;

// --- What a course is made of -------------------------------------------------------------------

/// Where the leg goes.
#[derive(Debug, Clone, PartialEq)]
pub struct Destination {
    /// Its name.
    pub name: Option<Arc<str>>,
    /// `navigation.courseRhumbline.nextPoint.position`.
    pub position: Option<Position>,
}

/// How a distance and a bearing were measured.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    /// Along a great circle.
    GreatCircle,
    /// Along a rhumb line.
    RhumbLine,
    /// The sender does not say.
    NotStated,
}

/// How far the destination is and where.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Range {
    /// `nextPoint.distance`, in metres.
    pub distance: Option<f64>,
    /// `nextPoint.bearingTrue`.
    pub bearing_true: Option<Angle>,
    /// `nextPoint.bearingMagnetic`.
    pub bearing_magnetic: Option<Angle>,
    /// How they were measured.
    pub method: Method,
}

/// The way to steer to get back to the track.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SteerTo {
    /// To port.
    Port,
    /// To starboard.
    Starboard,
}

/// How far the boat is off the track.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CrossTrackError {
    /// The distance in metres, never negative.
    pub distance: f64,
    /// The way to steer, if the sender says it.
    pub steer: Option<SteerTo>,
}

impl CrossTrackError {
    /// `navigation.courseRhumbline.crossTrackError`: negative when the boat is to port of the track and
    /// must steer to starboard. `None` when the sender does not give the side.
    pub fn signed(self) -> Option<f64> {
        self.steer.map(|steer| match steer {
            SteerTo::Port => self.distance,
            SteerTo::Starboard => -self.distance,
        })
    }
}

/// An angle to a place or to steer, against true or magnetic north, or both.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Direction {
    /// From true north.
    pub from_true: Option<Angle>,
    /// From magnetic north.
    pub from_magnetic: Option<Angle>,
}

/// Whether the boat has arrived, as the sender says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Arrived {
    /// It is in the arrival circle.
    pub circle: Option<bool>,
    /// It has passed the perpendicular of the track at the destination.
    pub perpendicular: Option<bool>,
    /// One of the two, and the sender does not say which.
    pub either: Option<bool>,
}

/// A part of a statement and its place among the types of statement that have it; the lowest counts.
pub type Ranked<T> = Option<(u8, T)>;

/// What one message says about the course. [`Default`] says nothing.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Says {
    /// Whether this type of message has a field for the name of the destination.
    pub names_destination: bool,
    /// The name of the destination, never empty.
    pub destination: Option<Arc<str>>,
    /// Its position.
    pub position: Option<Position>,
    /// The place of this type among those that say which leg it is; `None` if it never does.
    pub leg: Option<u8>,
    /// The name of the place the leg starts from.
    pub origin: Ranked<Arc<str>>,
    /// Distance and bearing to the destination.
    pub range: Ranked<Range>,
    /// Distance to the track.
    pub cross_track_error: Ranked<CrossTrackError>,
    /// `bearingTrackTrue` and `bearingTrackMagnetic`: the direction of the track.
    pub track: Ranked<Direction>,
    /// `nextPoint.velocityMadeGood`, in metres per second; negative when moving away.
    pub closing_speed: Ranked<f64>,
    /// `nextPoint.timeToGo`, in seconds.
    pub time_to_go: Ranked<f64>,
    /// The heading that the sender wants to be steered.
    pub heading_to_steer: Ranked<Direction>,
    /// Whether the boat has arrived.
    pub arrived: Ranked<Arrived>,
    /// The radius of the arrival circle, in metres.
    pub arrival_radius: Ranked<f64>,
    /// Whether the sender follows a route.
    pub follows_route: Ranked<bool>,
}

/// One message about the course.
#[derive(Debug, Clone, PartialEq)]
pub struct Statement {
    /// Its sender and type: it replaces the last one from the same source.
    pub source: SourceId,
    /// What it says, or `None` when it says that it is not valid.
    pub says: Option<Says>,
}

/// A part of a course, with the message it comes from.
#[derive(Debug, Clone, PartialEq)]
pub struct Part<T> {
    /// What it says.
    pub value: T,
    /// Which message said it.
    pub source: SourceId,
    /// When that arrived.
    pub received: Monotonic,
}

/// The course that a sender says it is steering, at one moment. Everything in it is fresh and about one
/// leg.
#[derive(Debug, Clone, PartialEq)]
pub struct ReceivedCourse {
    /// The connection and the device.
    pub sender: SourceId,
    /// Whether this is the sender that [`crate::store::Snapshot::received_course`] shows.
    pub selected: bool,
    /// Where it goes. `None` if the sender says only how far off the track the boat is.
    pub destination: Option<Part<Destination>>,
    /// Where the leg starts.
    pub origin: Option<Part<Arc<str>>>,
    /// Distance and bearing to the destination.
    pub range: Option<Part<Range>>,
    /// Distance to the track.
    pub cross_track_error: Option<Part<CrossTrackError>>,
    /// The direction of the track.
    pub track: Option<Part<Direction>>,
    /// Speed towards the destination in metres per second.
    pub closing_speed: Option<Part<f64>>,
    /// Seconds to the destination.
    pub time_to_go: Option<Part<f64>>,
    /// The heading to steer.
    pub heading_to_steer: Option<Part<Direction>>,
    /// Whether the boat has arrived.
    pub arrived: Option<Part<Arrived>>,
    /// The radius of the arrival circle in metres.
    pub arrival_radius: Option<Part<f64>>,
    /// Whether the sender follows a route.
    pub follows_route: Option<Part<bool>>,
}

// --- One sender ---------------------------------------------------------------------------------

/// The last message of one type.
#[derive(Debug, Clone)]
struct Held {
    source: SourceId,
    says: Option<Says>,
    received: Monotonic,
    /// Its place in the order of arrival of all statements.
    number: u64,
    /// The place of the first of its type with the present destination.
    leg_since: u64,
}

#[derive(Debug, Clone)]
struct Sender {
    id: SourceId,
    held: Vec<Held>,
    last_heard: Monotonic,
    max_future: Duration,
}

fn is_fresh(received: Monotonic, now: Monotonic, max_future: Duration) -> bool {
    received <= now.plus(max_future) && now.since(received) <= FRESH_FOR
}

/// The best of a part among these messages.
fn best<'a, T: Clone + 'a>(
    held: impl Iterator<Item = (&'a Held, &'a Says)>,
    part: fn(&Says) -> &Ranked<T>,
) -> Option<Part<T>> {
    held.filter_map(|(held, says)| {
        let (rank, value) = part(says).as_ref()?;
        Some((*rank, held, value))
    })
    .min_by_key(|(rank, _, _)| *rank)
    .map(|(_, held, value)| Part {
        value: value.clone(),
        source: held.source.clone(),
        received: held.received,
    })
}

impl Sender {
    /// Whether any of its messages is fresh, valid or not.
    fn is_heard(&self, now: Monotonic) -> bool {
        self.held
            .iter()
            .any(|held| is_fresh(held.received, now, self.max_future))
    }

    /// The course at `now`, if it says one.
    fn course(&self, now: Monotonic, selected: bool) -> Option<ReceivedCourse> {
        let fresh = || {
            self.held
                .iter()
                .filter(|held| is_fresh(held.received, now, self.max_future))
                .filter_map(|held| Some((held, held.says.as_ref()?)))
        };
        let leg = fresh()
            .filter(|(_, says)| {
                says.destination.is_some()
                    || says.position.is_some()
                    || says.range.is_some()
                    || says.cross_track_error.is_some()
            })
            .filter_map(|(held, says)| Some((says.leg?, held, says)))
            .min_by_key(|(rank, _, _)| *rank);
        let Some((_, leg, leg_says)) = leg else {
            // An error alone is still worth showing.
            let error = best(fresh(), |says| &says.cross_track_error)?;
            let mut course = ReceivedCourse::empty(self.id.clone(), selected);
            course.cross_track_error = Some(error);
            return Some(course);
        };
        let of_the_leg = || {
            fresh().filter(|(held, says)| {
                let same_name =
                    says.destination.is_some() && says.destination == leg_says.destination;
                held.number == leg.number
                    || (held.number > leg.leg_since && (same_name || !says.names_destination))
            })
        };
        Some(ReceivedCourse {
            sender: self.id.clone(),
            selected,
            destination: Some(Part {
                value: Destination {
                    name: leg_says.destination.clone(),
                    position: leg_says.position,
                },
                source: leg.source.clone(),
                received: leg.received,
            }),
            origin: best(of_the_leg(), |says| &says.origin),
            range: best(of_the_leg(), |says| &says.range),
            cross_track_error: best(of_the_leg(), |says| &says.cross_track_error),
            track: best(of_the_leg(), |says| &says.track),
            closing_speed: best(of_the_leg(), |says| &says.closing_speed),
            time_to_go: best(of_the_leg(), |says| &says.time_to_go),
            heading_to_steer: best(of_the_leg(), |says| &says.heading_to_steer),
            arrived: best(of_the_leg(), |says| &says.arrived),
            arrival_radius: best(of_the_leg(), |says| &says.arrival_radius),
            follows_route: best(of_the_leg(), |says| &says.follows_route),
        })
    }

    /// Takes a message. Returns `false` if it is older than the last one of its type.
    fn apply(&mut self, at: Monotonic, number: u64, statement: Statement) -> bool {
        let index = self
            .held
            .iter()
            .position(|held| held.source == statement.source);
        let known = index.and_then(|index| self.held.get(index));
        if known.is_some_and(|held| at < held.received) {
            return false;
        }
        let destination = |says: &Says| (says.destination.clone(), says.position);
        let same_leg = known.filter(|held| {
            let before = held.says.as_ref().map(destination);
            before.is_some()
                && before == statement.says.as_ref().map(destination)
                && is_fresh(held.received, at, self.max_future)
        });
        let next = Held {
            leg_since: same_leg.map_or(number, |held| held.leg_since),
            source: statement.source,
            says: statement.says,
            received: at,
            number,
        };
        if let Some(index) = index {
            self.held.remove(index);
        } else if self.held.len() >= MAX_STATEMENTS {
            // The one that arrived first: they are in the order of arrival.
            self.held.remove(0);
        }
        self.held.push(next);
        self.last_heard = self.last_heard.max(at);
        true
    }
}

impl ReceivedCourse {
    fn empty(sender: SourceId, selected: bool) -> Self {
        Self {
            sender,
            selected,
            destination: None,
            origin: None,
            range: None,
            cross_track_error: None,
            track: None,
            closing_speed: None,
            time_to_go: None,
            heading_to_steer: None,
            arrived: None,
            arrival_radius: None,
            follows_route: None,
        }
    }
}

// --- All senders --------------------------------------------------------------------------------

/// The senders as a snapshot has them, the best first.
#[derive(Debug, Default)]
pub(crate) struct Courses {
    senders: Vec<Arc<Sender>>,
    selected: Option<SourceId>,
}

impl Courses {
    pub(crate) fn selected(&self, now: Monotonic) -> Option<ReceivedCourse> {
        let id = self.selected.as_ref()?;
        let sender = self.senders.iter().find(|sender| sender.id == *id)?;
        sender.course(now, true)
    }

    pub(crate) fn all(&self, now: Monotonic) -> Vec<ReceivedCourse> {
        self.senders
            .iter()
            .filter_map(|sender| sender.course(now, self.selected.as_ref() == Some(&sender.id)))
            .collect()
    }
}

#[derive(Debug)]
struct Entry {
    shared: Arc<Sender>,
    rank: usize,
    /// Since when it has had a course without a break.
    usable_since: Option<Monotonic>,
}

/// The sender whose course is shown changed.
#[derive(Debug)]
pub(crate) struct Change {
    pub(crate) from: Option<SourceId>,
    pub(crate) to: Option<SourceId>,
    pub(crate) reason: ChangeReason,
}

/// Every sender, as the writer of the store keeps them.
#[derive(Debug)]
pub(crate) struct CourseWriter {
    max_future: Duration,
    /// In order of preference: by connection, then by first arrival.
    entries: Vec<Entry>,
    selected: Option<SourceId>,
    /// Senders that stopped being the one to show and have not been it since, and whether their
    /// recovery has been told (SPEC-0099). Kept after the sender itself is dropped.
    lost: Vec<(SourceId, bool)>,
    count: u64,
    published: Option<Arc<Courses>>,
    /// The order of the senders was changed since the one to show was last chosen.
    reordered: bool,
}

impl CourseWriter {
    pub(crate) fn new(max_future: Duration) -> Self {
        Self {
            max_future,
            entries: Vec::new(),
            selected: None,
            lost: Vec::new(),
            count: 0,
            published: Some(Arc::default()),
            reordered: false,
        }
    }

    /// Takes a message from the sender whose connection has this place in the order of preference.
    /// Returns `false` if it came too late.
    pub(crate) fn apply(
        &mut self,
        at: Monotonic,
        sender: &SourceId,
        rank: usize,
        statement: Statement,
    ) -> bool {
        let known = self
            .entries
            .iter()
            .position(|entry| entry.shared.id == *sender);
        let index = known.unwrap_or_else(|| {
            self.make_room();
            let index = self.entries.partition_point(|entry| entry.rank <= rank);
            let shared = Arc::new(Sender {
                id: sender.clone(),
                held: Vec::new(),
                last_heard: at,
                max_future: self.max_future,
            });
            self.entries.insert(
                index,
                Entry {
                    shared,
                    rank,
                    usable_since: None,
                },
            );
            index
        });
        let Some(entry) = self.entries.get_mut(index) else {
            return true;
        };
        self.count = self.count.saturating_add(1);
        self.published = None;
        Arc::make_mut(&mut entry.shared).apply(at, self.count, statement)
    }

    /// Drops the senders of the connection with this place in the order of preference.
    pub(crate) fn forget(&mut self, rank: usize) {
        let before = self.entries.len();
        self.entries.retain(|entry| entry.rank != rank);
        if self.entries.len() != before {
            self.published = None;
        }
    }

    /// Drops the senders whose names, or the names of whose messages, start like these (SPEC-0077,
    /// SPEC-0081). The name of a device's sender has nothing after the device, so its messages say
    /// which one it is: `…:3:` is not the start of anything of device 35.
    pub(crate) fn withdraw(&mut self, prefixes: &[String]) {
        let before = self.entries.len();
        self.entries.retain(|entry| {
            let sender = &entry.shared;
            !named(&sender.id, prefixes) && !sender.held.iter().any(|h| named(&h.source, prefixes))
        });
        if self.entries.len() != before {
            self.published = None;
        }
    }

    /// Takes the places of the connections anew, and puts the senders in their order (SPEC-0077).
    pub(crate) fn rerank(&mut self, rank: impl Fn(&SourceId) -> usize) {
        let order = |entries: &[Entry]| -> Vec<SourceId> {
            entries.iter().map(|e| e.shared.id.clone()).collect()
        };
        let before = order(&self.entries);
        for entry in &mut self.entries {
            entry.rank = rank(&entry.shared.id);
        }
        self.entries.sort_by_key(|entry| entry.rank);
        self.reordered |= order(&self.entries) != before;
        self.published = None;
    }

    /// Drops the sender heard longest ago if there is no place left.
    fn make_room(&mut self) {
        if self.entries.len() < MAX_SENDERS {
            return;
        }
        let oldest = self
            .entries
            .iter()
            .enumerate()
            .min_by_key(|(_, entry)| entry.shared.last_heard)
            .map(|(index, _)| index);
        if let Some(index) = oldest {
            self.entries.remove(index);
        }
    }

    /// Drops the silent senders and chooses the one to show. Returns whether anything is to be published
    /// and the change of sender, if there is one.
    pub(crate) fn tick(&mut self, now: Monotonic) -> (bool, Option<Change>) {
        let before = self.entries.len();
        self.entries
            .retain(|entry| now.since(entry.shared.last_heard) <= KEPT_FOR);
        if self.entries.len() != before {
            self.published = None;
        }
        for entry in &mut self.entries {
            entry.usable_since = if entry.shared.course(now, false).is_some() {
                entry.usable_since.or(Some(now))
            } else {
                None
            };
        }
        let change = self.choose(now);
        self.reordered = false;
        if let Some(change) = &change {
            self.remember(change);
            self.selected.clone_from(&change.to);
            self.published = None;
        }
        (self.published.is_none(), change)
    }

    fn remember(&mut self, change: &Change) {
        self.lost
            .retain(|(id, _)| Some(id) != change.from.as_ref() && Some(id) != change.to.as_ref());
        let stopped = matches!(
            change.reason,
            ChangeReason::Timeout | ChangeReason::NoValidData
        );
        if stopped && let Some(from) = &change.from {
            if self.lost.len() >= MAX_SENDERS {
                // The one lost first.
                self.lost.remove(0);
            }
            self.lost.push((from.clone(), false));
        }
    }

    /// Whether this sender has had a course without a break for the failback time.
    fn steady(&self, id: &SourceId, now: Monotonic) -> bool {
        self.entries
            .iter()
            .find(|entry| entry.shared.id == *id)
            .and_then(|entry| entry.usable_since)
            .is_some_and(|since| now.since(since) >= FAILBACK)
    }

    /// Adds the lost senders that have recovered since this was last told.
    pub(crate) fn recovery_news(&mut self, now: Monotonic, news: &mut Vec<SourceId>) {
        for index in 0..self.lost.len() {
            let Some((id, told)) = self.lost.get(index) else {
                continue;
            };
            let (steady, told) = (self.steady(id, now), *told);
            if steady && !told && !news.contains(id) {
                news.push(id.clone());
            }
            if let Some((_, told)) = self.lost.get_mut(index) {
                *told &= steady;
            }
        }
    }

    /// The senders among `news` that have recovered, now told, each with the one shown instead.
    pub(crate) fn tell_recovered(
        &mut self,
        now: Monotonic,
        news: &[SourceId],
    ) -> Vec<(SourceId, Option<SourceId>)> {
        let mut recovered = Vec::new();
        for index in 0..self.lost.len() {
            let Some((id, _)) = self.lost.get(index) else {
                continue;
            };
            if !news.contains(id) || !self.steady(id, now) {
                continue;
            }
            recovered.push((id.clone(), self.selected.clone()));
            if let Some((_, told)) = self.lost.get_mut(index) {
                *told = true;
            }
        }
        recovered
    }

    fn choose(&self, now: Monotonic) -> Option<Change> {
        let best = self.entries.iter().find(|e| e.usable_since.is_some());
        let to = best.map(|entry| entry.shared.id.clone());
        let Some(id) = &self.selected else {
            to.as_ref()?;
            return Some(Change {
                from: None,
                to,
                reason: ChangeReason::Selected,
            });
        };
        let current = self.entries.iter().find(|entry| entry.shared.id == *id);
        let reason = match current {
            Some(entry) if entry.usable_since.is_some() => {
                let steady = best?
                    .usable_since
                    .is_some_and(|since| now.since(since) >= FAILBACK);
                if to.as_ref() == Some(id) || !(steady || self.reordered) {
                    return None;
                }
                if self.reordered {
                    ChangeReason::Reconfigured
                } else {
                    ChangeReason::Failback
                }
            }
            Some(entry) if entry.shared.is_heard(now) => ChangeReason::NoValidData,
            _ => ChangeReason::Timeout,
        };
        Some(Change {
            from: Some(id.clone()),
            to,
            reason,
        })
    }

    /// The senders for a snapshot: the same list until something changes.
    pub(crate) fn list(&mut self) -> Arc<Courses> {
        Arc::clone(self.published.get_or_insert_with(|| {
            Arc::new(Courses {
                senders: self.entries.iter().map(|e| Arc::clone(&e.shared)).collect(),
                selected: self.selected.clone(),
            })
        }))
    }
}

#[cfg(test)]
mod tests;
