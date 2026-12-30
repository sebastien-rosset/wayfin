//! Man overboard and distress beacons (SPEC-0114): from what is heard, pressed and ended, and the
//! time, to the alerts. Pure.

use engine_api::{MobReport, MobSays};
use std::time::Duration;

use std::borrow::Cow;
use std::collections::BTreeMap;

use engine_api::{
    Alert, AlertId, BeaconState, Condition, Details, DistressBeacon, Identity, Monotonic, NotEnded,
    NotRaised, Origin, Priority, Subject,
};
use geodesy::Position;

use crate::alerts::{Alerts, Raise};

/// How long a beacon or an emitter goes unheard before what it raised is unknown, and before one
/// that a person ended may raise again.
pub const SILENT_AFTER: Duration = Duration::from_secs(10 * 60);

/// Most beacons and emitters followed at once; the one heard longest ago makes room.
pub const MAX_FOLLOWED: usize = crate::targets::MAX_TARGETS + 64;

/// Whether an alert of this identity was raised by a person, and so has no input to wait for after
/// a restart (SPEC-0214).
pub(crate) fn is_by_hand(identity: &Identity) -> bool {
    identity.origin == ORIGIN && identity.kind == MOB && identity.subject == Subject::OwnVessel
}

/// What one AIS distress beacon was last heard to say.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sighting {
    /// Its MMSI.
    pub mmsi: u32,
    /// The range of its MMSI.
    pub beacon: DistressBeacon,
    /// Its state, if it has said one.
    pub state: Option<BeaconState>,
    /// Where it last was.
    pub position: Option<Position>,
    /// When it was last heard.
    pub heard: Monotonic,
}

const MOB: &str = "mob";
const SART: &str = "ais.sart";
const EPIRB: &str = "ais.epirb";

/// The producer.
pub const ORIGIN: Origin = Origin::Engine(Cow::Borrowed("beacons"));

/// Whether only a person knows when an alert of this identity is over.
fn is_closed_by_hand(identity: &Identity) -> bool {
    identity.origin == ORIGIN && [MOB, SART, EPIRB].iter().any(|kind| identity.kind == *kind)
}

fn identity(kind: &'static str, subject: Subject) -> Identity {
    Identity {
        kind: kind.into(),
        subject,
        origin: ORIGIN,
    }
}

#[derive(Debug, Clone, Copy)]
struct Followed {
    heard: Monotonic,
    /// A person ended what it raised.
    ended_by_hand: bool,
}

/// What is remembered of the beacons and emitters.
#[derive(Debug, Default)]
pub struct Beacons {
    followed: BTreeMap<Identity, Followed>,
}

/// The alert with this identity.
fn find(alerts: &Alerts, identity: &Identity) -> Option<Alert> {
    let list = alerts.cell().load();
    list.iter().find(|a| a.identity == *identity).cloned()
}

fn raise(
    identity: Identity,
    value: Option<(&'static str, u32)>,
    position: Option<Position>,
    alerts: &mut Alerts,
    at: Monotonic,
) -> Option<AlertId> {
    let before = find(alerts, &identity);
    // What was restored is the same incident.
    let restored = alerts.restored(&identity);
    // Within one incident a hearing with no place keeps the last one; another one's is not this place.
    let position = position.or_else(|| {
        before
            .as_ref()
            .filter(|a| a.condition == Condition::Active || restored)
            .and_then(|a| a.details.position)
    });
    // Heard again after it was silent is a new alarm, to be taken anew.
    if before.is_some_and(|a| a.condition == Condition::Unknown) && !restored {
        alerts.end(&identity, at);
    }
    let details = Details {
        values: value
            .into_iter()
            .map(|(name, value)| (name.into(), f64::from(value)))
            .collect(),
        position,
        ..Details::default()
    };
    let raise = Raise {
        identity,
        priority: Priority::Emergency,
        details,
    };
    alerts.raise(raise, at)
}

/// What a beacon or an emitter says about itself, as far as it matters here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Needs,
    /// Said to be over; it may speak again.
    Over,
    /// A test: nothing is raised by it.
    Test,
}

impl Beacons {
    /// Takes up the restored alerts (SPEC-0214): what a person ended stays quiet.
    pub fn take_up(&mut self, alerts: &[Alert], now: Monotonic) {
        for alert in alerts {
            // Only as long as it would have been remembered without the restart: a beacon that
            // speaks long after may be in distress again.
            let recent = alert.ended.filter(|&at| now.since(at) < SILENT_AFTER);
            if let Some(ended) = recent
                && is_closed_by_hand(&alert.identity)
                && alert.details.by.is_some()
            {
                self.followed.insert(
                    alert.identity.clone(),
                    Followed {
                        heard: ended,
                        ended_by_hand: true,
                    },
                );
            }
        }
    }

    /// Takes what an AIS beacon was last heard to say; the same hearing again changes nothing.
    pub fn sighted(&mut self, sighting: Sighting, alerts: &mut Alerts, now: Monotonic) {
        // The store holds a beacon long after it was heard.
        if now.since(sighting.heard) >= SILENT_AFTER {
            return;
        }
        let kind = match sighting.beacon {
            DistressBeacon::Sart => SART,
            DistressBeacon::ManOverboard => MOB,
            DistressBeacon::Epirb => EPIRB,
        };
        let identity = identity(kind, Subject::Target(sighting.mmsi));
        if self
            .followed
            .get(&identity)
            .is_some_and(|followed| sighting.heard <= followed.heard)
        {
            return;
        }
        let state = match sighting.state {
            Some(BeaconState::Off | BeaconState::Cancelled) => State::Over,
            Some(BeaconState::Test) => State::Test,
            Some(BeaconState::Active | BeaconState::Unknown) | None => State::Needs,
        };
        let value = Some(("mmsi", sighting.mmsi));
        self.take(
            identity,
            state,
            value,
            sighting.position,
            alerts,
            sighting.heard,
        );
    }

    /// Takes a notification from the bus.
    pub fn notified(&mut self, report: MobReport, alerts: &mut Alerts, at: Monotonic) {
        let subject = match report.emitter {
            Some(emitter) => format!("emitter {emitter}"),
            None => "emitter".to_owned(),
        };
        let identity = identity(MOB, Subject::Instance(subject.into()));
        let state = match report.says {
            MobSays::Overboard => State::Needs,
            // A test says nothing about what is live, unlike a beacon's.
            MobSays::Test => return,
            MobSays::Over => State::Over,
        };
        let value = report.emitter.map(|emitter| ("emitter", emitter));
        self.take(identity, state, value, report.position, alerts, at);
    }

    fn take(
        &mut self,
        identity: Identity,
        state: State,
        value: Option<(&'static str, u32)>,
        position: Option<Position>,
        alerts: &mut Alerts,
        at: Monotonic,
    ) {
        if !self.followed.contains_key(&identity) && self.followed.len() >= MAX_FOLLOWED {
            self.make_room(alerts, at);
        }
        let followed = self.followed.entry(identity.clone()).or_insert(Followed {
            heard: at,
            ended_by_hand: false,
        });
        if at.since(followed.heard) >= SILENT_AFTER || state != State::Needs {
            followed.ended_by_hand = false;
        }
        followed.heard = at;
        let quiet = followed.ended_by_hand;
        if state != State::Needs {
            alerts.end(&identity, at);
        } else if !quiet {
            // What there is no room for is counted by the manager.
            let _ = raise(identity, value, position, alerts, at);
        }
    }

    /// The crew's button.
    ///
    /// # Errors
    ///
    /// Why nothing was raised.
    pub fn press(
        &mut self,
        position: Option<Position>,
        actor: &str,
        alerts: &mut Alerts,
        at: Monotonic,
    ) -> Result<(), NotRaised> {
        let identity = identity(MOB, Subject::OwnVessel);
        let live = find(alerts, &identity).filter(|a| a.condition != Condition::Ended);
        if live.is_some() {
            return Err(NotRaised::Already);
        }
        // A new press is a new place: that of an earlier one is not kept.
        let details = Details {
            by: Some(actor.to_owned()),
            position,
            ..Details::default()
        };
        let raise = Raise {
            identity,
            priority: Priority::Emergency,
            details,
        };
        alerts.raise(raise, at).map(drop).ok_or(NotRaised::NoRoom)
    }

    /// Ends an alert that only a person can close.
    ///
    /// # Errors
    ///
    /// Why nothing was ended.
    pub fn end(
        &mut self,
        id: AlertId,
        actor: &str,
        alerts: &mut Alerts,
        at: Monotonic,
    ) -> Result<(), NotEnded> {
        let alert = alerts
            .cell()
            .load()
            .iter()
            .find(|a| a.id == id)
            .cloned()
            .ok_or(NotEnded::NoSuchAlert)?;
        if !is_closed_by_hand(&alert.identity) {
            return Err(NotEnded::NotByHand);
        }
        if alert.condition == Condition::Ended {
            return Err(NotEnded::Already);
        }
        alerts.end_by(&alert.identity, actor, at);
        if let Some(followed) = self.followed.get_mut(&alert.identity) {
            followed.ended_by_hand = true;
        }
        Ok(())
    }

    /// Drops the one heard longest ago, one that a person has not ended if there is such a one.
    fn make_room(&mut self, alerts: &mut Alerts, at: Monotonic) {
        let oldest = self
            .followed
            .iter()
            .min_by_key(|(_, followed)| (followed.ended_by_hand, followed.heard))
            .map(|(identity, _)| identity.clone());
        if let Some(identity) = oldest {
            self.followed.remove(&identity);
            alerts.unknown(&identity, at);
        }
    }

    /// Does what is due at `now`.
    pub fn tick(&mut self, alerts: &mut Alerts, now: Monotonic) {
        self.followed.retain(|identity, followed| {
            let silent = now.since(followed.heard) >= SILENT_AFTER;
            if silent {
                alerts.unknown(identity, now);
            }
            !silent
        });
    }
}

#[cfg(test)]
mod tests;
