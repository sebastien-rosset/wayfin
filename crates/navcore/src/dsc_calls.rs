//! DSC calls (SPEC-0109): from what is received, ended and acknowledged, and the time, to the
//! alerts. Pure.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::time::Duration;

use engine_api::{
    Alert, AlertId, Call, CallCategory, CallFormat, Condition, Details, DistressNature, Expansion,
    Identity, Monotonic, NotEnded, Origin, Position, Priority, Subject,
};

use crate::alerts::{Alerts, Raise};

/// How long after a call was last heard the same one stays quiet once a person has closed it.
pub const QUIET: Duration = Duration::from_secs(10 * 60);

/// Most calls remembered; the one heard longest ago makes room.
pub const MAX_FOLLOWED: usize = 512;

/// What a connection made of the DSC and DSE sentences.
#[derive(Debug, Clone, PartialEq)]
pub enum CallNews {
    /// A call arrived.
    Received(Call),
    /// Its expansion arrived, with the finer position.
    Expanded(Call),
    /// Its expansion did not come.
    Missing(Call),
}

const DISTRESS: &str = "dsc.distress";
const URGENCY: &str = "dsc.urgency";
const SAFETY: &str = "dsc.safety";

/// The producer.
pub const ORIGIN: Origin = Origin::Engine(Cow::Borrowed("dsc"));

#[derive(Debug, Clone)]
struct Followed {
    /// When a call of it was last heard.
    heard: Monotonic,
    /// What tells one call from another: nature, time and position as first sent.
    said: Said,
    /// A person ended or acknowledged it, so the same call is no news.
    closed: bool,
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

    /// Whether this adds nothing to `known`: what it says is what was said, or it says nothing.
    fn nothing_new(self, known: Self) -> bool {
        self == Self::default() || self == known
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
    let mmsi = if kind == DISTRESS {
        call.in_distress.or(call.caller)
    } else {
        call.caller
    };
    Identity {
        kind: kind.into(),
        subject: mmsi.map_or_else(|| Subject::Instance("unknown".into()), Subject::Target),
        origin: ORIGIN,
    }
}

fn find(alerts: &Alerts, identity: &Identity) -> Option<Alert> {
    let list = alerts.cell().load();
    list.iter().find(|a| a.identity == *identity).cloned()
}

/// A later call of the same matter: what it does not say stays as it was known.
fn merge(new: Call, old: Option<&Call>) -> Call {
    let Some(old) = old else { return new };
    // A repeat does not take the finer position of the expansion away.
    let refined = old.expansion == Expansion::Added
        && new.expansion != Expansion::Added
        && (new.time.is_none() || new.time == old.time);
    Call {
        nature: new.nature.or(old.nature),
        in_distress: new.in_distress.or(old.in_distress),
        position: if refined {
            old.position
        } else {
            new.position.or(old.position)
        },
        time: new.time.or(old.time),
        expansion: if refined || new.expansion == Expansion::None {
            old.expansion
        } else {
            new.expansion
        },
        ..new
    }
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
        let known = alert.as_ref().and_then(|a| a.details.call.as_deref());
        if call.cancelled {
            // A cancel of what was not heard is nothing.
            self.followed.remove(&identity);
            if alert.is_some() {
                let call = merge(call, known);
                raise(identity.clone(), priority, call, alerts, at);
                alerts.end(&identity, at);
            }
            return;
        }
        // An expansion adds to an alert that is there; it raises none.
        if !received {
            if alert.is_some() {
                raise(identity, priority, merge(call, known), alerts, at);
            }
            return;
        }
        let said = Said::of(&call);
        let followed = self.followed.get(&identity);
        let quiet = alert.is_none()
            && followed
                .is_some_and(|f| f.closed && at.since(f.heard) < QUIET && said.nothing_new(f.said));
        let said = match followed {
            Some(f) if said.nothing_new(f.said) => f.said,
            _ => said,
        };
        self.remember(
            identity.clone(),
            Followed {
                heard: at,
                said,
                closed: quiet,
            },
        );
        if !quiet {
            raise(identity, priority, merge(call, known), alerts, at);
        }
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

    fn close(&mut self, identity: &Identity) {
        if let Some(followed) = self.followed.get_mut(identity) {
            followed.closed = true;
        }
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
        self.close(&alert.identity);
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
            self.close(&alert.identity);
        }
    }
}

#[cfg(test)]
mod tests;
