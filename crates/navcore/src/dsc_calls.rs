//! DSC calls (SPEC-0109): from what is received, ended and acknowledged, and the time, to the
//! alerts. Pure.

use engine_api::CallNews;
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::time::Duration;

use engine_api::{
    Alert, AlertId, Call, CallCategory, CallFormat, Condition, Details, DistressNature, Expansion,
    Identity, Monotonic, NotEnded, Origin, Position, Priority, Subject,
};

use crate::alerts::{Alerts, Raise};

/// How long after a person ends a distress its repeats stay quiet. It counts from that end, however
/// often the call is heard: a casualty that still calls is news again.
pub const QUIET: Duration = Duration::from_secs(10 * 60);

/// Most calls remembered; the one heard longest ago makes room.
pub const MAX_FOLLOWED: usize = 512;

const DISTRESS: &str = "dsc.distress";
const URGENCY: &str = "dsc.urgency";
const SAFETY: &str = "dsc.safety";

/// The producer.
pub const ORIGIN: Origin = Origin::Engine(Cow::Borrowed("dsc"));

#[derive(Debug, Clone)]
struct Followed {
    /// When a call of it was last heard.
    heard: Monotonic,
    /// What tells one call from another, as sent: all that any call of it has said.
    said: Said,
    /// All that is known of it.
    call: Call,
    /// When a person ended it.
    ended: Option<Monotonic>,
}

/// What tells one call from another.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Said {
    nature: Option<DistressNature>,
    time: Option<(u8, u8)>,
    position: Option<Position>,
}

impl Said {
    fn of(call: &Call) -> Self {
        Self {
            nature: call.nature,
            time: call.time,
            position: call.position,
        }
    }

    /// Whether this adds nothing to `known`: each thing it says was said.
    fn nothing_new(self, known: Self) -> bool {
        (self.nature.is_none() || self.nature == known.nature)
            && (self.time.is_none() || self.time == known.time)
            && (self.position.is_none() || self.position == known.position)
    }

    /// What has been said, with this and `before`.
    fn after(self, before: Self) -> Self {
        Self {
            nature: self.nature.or(before.nature),
            time: self.time.or(before.time),
            position: self.position.or(before.position),
        }
    }
}

/// What is remembered of the calls.
#[derive(Debug, Default)]
pub struct DscCalls {
    followed: BTreeMap<Identity, Followed>,
}

/// What a call raises, if anything.
fn rank(call: &Call) -> Option<(&'static str, Priority)> {
    // A distress by any of its signs: what is wrong to leave out is raised.
    if call.format == CallFormat::Distress
        || call.relay
        || call.acknowledgement
        || call.category == Some(CallCategory::Distress)
    {
        return Some((DISTRESS, Priority::Emergency));
    }
    match call.category {
        Some(CallCategory::Urgency) => Some((URGENCY, Priority::Warning)),
        Some(CallCategory::Safety) => Some((SAFETY, Priority::Caution)),
        _ => None,
    }
}

fn identity(kind: &'static str, call: &Call) -> Identity {
    let unknown = || Subject::Instance("unknown".into());
    let subject = match (kind, call.in_distress) {
        (DISTRESS, Some(mmsi)) => Subject::Target(mmsi),
        // Whoever relays or acknowledges is not the one in distress.
        (DISTRESS, None) if call.relay || call.acknowledgement => {
            call.caller.map_or_else(unknown, |mmsi| {
                Subject::Instance(format!("unknown, relayed by {mmsi:09}").into())
            })
        }
        _ => call.caller.map_or_else(unknown, Subject::Target),
    };
    Identity {
        kind: kind.into(),
        subject,
        origin: ORIGIN,
    }
}

fn find(alerts: &Alerts, identity: &Identity) -> Option<Alert> {
    let list = alerts.cell().load();
    list.iter().find(|a| a.identity == *identity).cloned()
}

/// Whether two positions can be one, to the minute that a call without an expansion gives.
fn within_a_minute(a: Position, b: Position) -> bool {
    const MINUTE: f64 = 1.0 / 60.0;
    (a.latitude_degrees() - b.latitude_degrees()).abs() <= MINUTE
        && (a.longitude_degrees() - b.longitude_degrees()).abs() <= MINUTE
}

/// A later call of the same matter: what it does not say stays as it was known.
fn merge(new: Call, old: Option<&Call>) -> Call {
    let Some(old) = old else { return new };
    // A repeat does not take the finer position of the expansion away.
    let refined = old.expansion == Expansion::Added
        && new.expansion != Expansion::Added
        && match (new.position, old.position) {
            (Some(new), Some(old)) => within_a_minute(new, old),
            _ => true,
        };
    // A position goes with its time and its datum.
    let (position, time, datum) = if refined || new.position.is_none() {
        (
            old.position,
            old.time.or(new.time.filter(|_| old.position.is_none())),
            old.datum.or(new.datum),
        )
    } else {
        (new.position, new.time, new.datum)
    };
    Call {
        nature: new.nature.or(old.nature),
        caller: old.caller.or(new.caller),
        in_distress: new.in_distress.or(old.in_distress),
        relay: new.relay || old.relay,
        acknowledgement: new.acknowledgement || old.acknowledgement,
        position,
        time,
        datum,
        expansion: if refined || new.expansion == Expansion::None {
            old.expansion
        } else {
            new.expansion
        },
        ..new
    }
}

/// Whether the call says something worse than was known: another nature of distress.
fn worse(new: &Call, old: &Call) -> bool {
    new.nature.is_some_and(|nature| {
        nature != DistressNature::Undesignated && old.nature.is_some_and(|old| old != nature)
    })
}

fn raise(identity: Identity, priority: Priority, call: Call, alerts: &mut Alerts, at: Monotonic) {
    let details = Details {
        position: call.position,
        call: Some(Box::new(call)),
        ..Details::default()
    };
    let raise = Raise {
        identity,
        priority,
        details,
    };
    // What there is no room for is counted by the manager.
    let _ = alerts.raise(raise, at);
}

impl DscCalls {
    /// Takes up the restored alerts (SPEC-0214): a distress that a person ended stays quiet.
    pub fn take_up(&mut self, alerts: &[Alert], now: Monotonic) {
        for alert in alerts {
            let ended = alert.identity.origin == ORIGIN
                && alert.identity.kind == DISTRESS
                && alert.details.by.is_some();
            let ended_at = alert.ended.filter(|&at| ended && now.since(at) < QUIET);
            if let (Some(at), Some(call)) = (ended_at, alert.details.call.as_deref()) {
                self.remember(
                    alert.identity.clone(),
                    Followed {
                        heard: at,
                        said: Said::of(call),
                        call: call.clone(),
                        ended: Some(at),
                    },
                );
            }
        }
    }

    /// Takes one piece of news.
    pub fn take(&mut self, news: CallNews, alerts: &mut Alerts, at: Monotonic) {
        let (call, received) = match news {
            CallNews::Received(call) => (call, true),
            CallNews::Expanded(call) | CallNews::Missing(call) => (call, false),
        };
        let Some((kind, priority)) = rank(&call) else {
            return;
        };
        let identity = identity(kind, &call);
        let alert = find(alerts, &identity).filter(|a| a.condition != Condition::Ended);
        let followed = self.followed.get(&identity).cloned();
        let known = alert
            .as_ref()
            .and_then(|a| a.details.call.as_deref())
            .cloned();
        if call.cancelled {
            // A cancel of what was not heard is nothing.
            self.followed.remove(&identity);
            if alert.is_some() {
                let call = merge(call, known.as_ref());
                raise(identity.clone(), priority, call, alerts, at);
                alerts.end(&identity, at);
            }
            return;
        }
        // An expansion adds to an alert that is there; it raises none.
        if !received {
            if alert.is_some() {
                let call = merge(call, known.as_ref());
                if let Some(followed) = self.followed.get_mut(&identity) {
                    followed.call = call.clone();
                }
                raise(identity, priority, call, alerts, at);
            }
            return;
        }
        let said = Said::of(&call);
        // Only a distress that names a vessel is quietened: anything else cannot be told apart.
        let quiet = alert.is_none()
            && kind == DISTRESS
            && matches!(identity.subject, Subject::Target(_))
            && followed.as_ref().is_some_and(|f| {
                f.ended.is_some_and(|ended| at.since(ended) < QUIET) && said.nothing_new(f.said)
            });
        let same = followed.as_ref().filter(|f| said.nothing_new(f.said));
        let known = known.or_else(|| followed.as_ref().map(|f| f.call.clone()));
        let worsened = known.as_ref().is_some_and(|old| worse(&call, old));
        let call = merge(call, known.as_ref());
        self.remember(
            identity.clone(),
            Followed {
                heard: at,
                said: same.map_or(said, |f| said.after(f.said)),
                call: call.clone(),
                ended: followed.as_ref().filter(|_| quiet).and_then(|f| f.ended),
            },
        );
        if quiet {
            return;
        }
        // What was acknowledged was another danger: this one sounds anew.
        if worsened && alert.is_some_and(|a| a.acknowledged.is_some()) {
            alerts.end(&identity, at);
        }
        raise(identity, priority, call, alerts, at);
    }

    fn remember(&mut self, identity: Identity, followed: Followed) {
        if !self.followed.contains_key(&identity) && self.followed.len() >= MAX_FOLLOWED {
            let oldest = self.followed.iter().min_by_key(|(_, f)| f.heard);
            if let Some(oldest) = oldest.map(|(identity, _)| identity.clone()) {
                self.followed.remove(&oldest);
            }
        }
        self.followed.insert(identity, followed);
    }

    /// Ends a distress for a person. `None` when the alert is not one of this producer's.
    pub fn end(
        &mut self,
        id: AlertId,
        actor: &str,
        alerts: &mut Alerts,
        at: Monotonic,
    ) -> Option<Result<(), NotEnded>> {
        let list = alerts.cell().load();
        let alert = list.iter().find(|a| a.id == id)?;
        if alert.identity.origin != ORIGIN {
            return None;
        }
        if alert.identity.kind != DISTRESS {
            return Some(Err(NotEnded::NotByHand));
        }
        if alert.condition == Condition::Ended {
            return Some(Err(NotEnded::Already));
        }
        alerts.end_by(&alert.identity, actor, at);
        if let Some(followed) = self.followed.get_mut(&alert.identity) {
            followed.ended = Some(at);
        }
        Some(Ok(()))
    }

    /// Ends what was only to be acknowledged, once it is.
    pub fn tick(&mut self, alerts: &mut Alerts, now: Monotonic) {
        let list = alerts.cell().load();
        let taken = list.iter().filter(|a| {
            a.identity.origin == ORIGIN && a.identity.kind != DISTRESS && a.acknowledged.is_some()
        });
        for alert in taken {
            alerts.end(&alert.identity, now);
        }
    }
}

#[cfg(test)]
mod tests;
