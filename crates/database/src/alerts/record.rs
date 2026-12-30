//! An alert as the text that is saved: JSON, with every number that is not whole as its bits, so
//! that it is read back as it was. What cannot be read is no alert; nothing here panics.

use std::borrow::Cow;

use engine_api::{
    Acknowledgement, Alert, AlertId, Call, CallCategory, CallFormat, Change, Condition, Details,
    DistressNature, Expansion, Identity, Key, Monotonic, Origin, OtherDatum, Priority, Repeats,
    Silence, SourceId, Subject,
};
use geodesy::Position;
use serde_json::{Map, Value, json};

/// What is written as the number of its place here. New ones go at the end.
const PRIORITIES: [Priority; 4] = [
    Priority::Emergency,
    Priority::Alarm,
    Priority::Warning,
    Priority::Caution,
];
const CONDITIONS: [Condition; 3] = [Condition::Active, Condition::Ended, Condition::Unknown];
const CHANGES: [Change; 11] = [
    Change::Raised,
    Change::Updated,
    Change::Silenced,
    Change::SilenceEnded,
    Change::Escalated,
    Change::Acknowledged,
    Change::Unknown,
    Change::Ended,
    Change::Returned,
    Change::Removed,
    Change::Worsened,
];
const FORMATS: [CallFormat; 6] = [
    CallFormat::Distress,
    CallFormat::AllShips,
    CallFormat::Individual,
    CallFormat::Group,
    CallFormat::Area,
    CallFormat::Other,
];
const CATEGORIES: [CallCategory; 5] = [
    CallCategory::Routine,
    CallCategory::Safety,
    CallCategory::Urgency,
    CallCategory::Distress,
    CallCategory::Other,
];
const NATURES: [DistressNature; 12] = [
    DistressNature::FireOrExplosion,
    DistressNature::Flooding,
    DistressNature::Collision,
    DistressNature::Grounding,
    DistressNature::Listing,
    DistressNature::Sinking,
    DistressNature::DisabledAdrift,
    DistressNature::Undesignated,
    DistressNature::AbandoningShip,
    DistressNature::Piracy,
    DistressNature::ManOverboard,
    DistressNature::Other,
];
const EXPANSIONS: [Expansion; 4] = [
    Expansion::None,
    Expansion::Waiting,
    Expansion::Added,
    Expansion::Missing,
];
const DATUMS: [OtherDatum; 2] = [OtherDatum::Wgs72, OtherDatum::Other];

fn place<T: PartialEq>(all: &[T], one: &T) -> usize {
    // Every value is in its table.
    all.iter().position(|other| other == one).unwrap_or(0)
}

fn pick<T: Copy>(all: &[T], value: &Value) -> Option<T> {
    all.get(usize::try_from(value.as_u64()?).ok()?).copied()
}

/// The number of a change, for the history.
pub(super) fn number_of(change: Change) -> i64 {
    i64::try_from(place(&CHANGES, &change)).unwrap_or(0)
}

/// The change of a number of the history.
pub(super) fn change_of(number: i64) -> Option<Change> {
    CHANGES.get(usize::try_from(number).ok()?).copied()
}

fn at(time: Monotonic) -> Value {
    time.as_nanos().into()
}

fn time(value: &Value) -> Option<Monotonic> {
    value.as_u64().map(Monotonic::from_nanos)
}

fn float(number: f64) -> Value {
    number.to_bits().into()
}

fn unfloat(value: &Value) -> Option<f64> {
    value.as_u64().map(f64::from_bits)
}

fn position(position: Position) -> Value {
    json!([
        float(position.latitude_degrees()),
        float(position.longitude_degrees())
    ])
}

fn unposition(value: &Value) -> Option<Position> {
    Position::from_degrees(unfloat(value.get(0)?)?, unfloat(value.get(1)?)?).ok()
}

fn text(value: &Value) -> Option<String> {
    value.as_str().map(str::to_owned)
}

fn whole<T: TryFrom<u64>>(value: &Value) -> Option<T> {
    T::try_from(value.as_u64()?).ok()
}

/// `None` for what is not there; `Some(None)` for what is there and cannot be read.
fn optional<T>(value: &Value, read: impl Fn(&Value) -> Option<T>) -> Option<Option<T>> {
    if value.is_null() {
        Some(None)
    } else {
        read(value).map(Some)
    }
}

/// An alert as it is saved.
#[must_use]
pub fn encode(alert: &Alert) -> String {
    let subject = match &alert.identity.subject {
        Subject::OwnVessel => json!({ "own": null }),
        Subject::Source(name) => json!({ "source": &**name }),
        Subject::Target(mmsi) => json!({ "target": mmsi }),
        Subject::Instance(name) => json!({ "instance": &**name }),
        Subject::Output(name) => json!({ "output": &**name }),
    };
    let origin = match &alert.identity.origin {
        Origin::Engine(name) => json!({ "engine": &**name }),
        Origin::Device { source, id } => json!({ "device": &**source, "id": id }),
    };
    json!({
        "id": alert.id.0,
        "kind": &*alert.identity.kind,
        "subject": subject,
        "origin": origin,
        "priority": place(&PRIORITIES, &alert.priority),
        "condition": place(&CONDITIONS, &alert.condition),
        "details": details(&alert.details),
        "raised": at(alert.raised),
        "changed": at(alert.changed),
        "ended": alert.ended.map(at),
        "acknowledged": alert.acknowledged.as_ref().map(|a| json!([a.actor, at(a.at)])),
        "silence": alert.silence.as_ref().map(|s| json!([s.actor, at(s.at), at(s.until)])),
        "escalated": alert.escalated.map(at),
    })
    .to_string()
}

fn details(details: &Details) -> Value {
    let values: Vec<Value> = details
        .values
        .iter()
        .map(|(name, value)| json!([name, float(*value)]))
        .collect();
    let keys: Map<String, Value> = details
        .keys
        .iter()
        .map(|(key, source)| {
            let source = source.as_ref().map(SourceId::as_str);
            (key.path.as_str().to_owned(), json!(source))
        })
        .collect();
    json!({
        "values": values,
        "by": details.by,
        "position": details.position.map(position),
        "text": details.text,
        "keys": keys,
        "call": details.call.as_deref().map(call),
        "repeats": details.repeats.map(|r| json!([
            r.times,
            at(r.last),
            float(r.worst),
            float(r.worst_excess),
            r.acknowledged_excess.map(float),
        ])),
    })
}

fn call(call: &Call) -> Value {
    json!({
        "format": place(&FORMATS, &call.format),
        "category": call.category.map(|c| place(&CATEGORIES, &c)),
        "nature": call.nature.map(|n| place(&NATURES, &n)),
        "caller": call.caller,
        "in_distress": call.in_distress,
        "position": call.position.map(position),
        "time": call.time,
        "relay": call.relay,
        "acknowledgement": call.acknowledgement,
        "cancelled": call.cancelled,
        "expansion": place(&EXPANSIONS, &call.expansion),
        "datum": call.datum.map(|d| place(&DATUMS, &d)),
    })
}

/// The alert that was saved as this text; `None` when it is not one.
#[must_use]
pub fn decode(record: &str) -> Option<Alert> {
    let record: Value = serde_json::from_str(record).ok()?;
    let field = |name: &str| record.get(name);
    let subject = field("subject")?;
    let subject = if subject.get("own").is_some() {
        Subject::OwnVessel
    } else if let Some(name) = subject.get("source") {
        Subject::Source(name.as_str()?.into())
    } else if let Some(mmsi) = subject.get("target") {
        Subject::Target(whole(mmsi)?)
    } else if let Some(name) = subject.get("instance") {
        Subject::Instance(name.as_str()?.into())
    } else {
        Subject::Output(subject.get("output")?.as_str()?.into())
    };
    let origin = field("origin")?;
    let origin = if let Some(name) = origin.get("engine") {
        Origin::Engine(Cow::Owned(text(name)?))
    } else {
        Origin::Device {
            source: origin.get("device")?.as_str()?.into(),
            id: whole(origin.get("id")?)?,
        }
    };
    Some(Alert {
        id: AlertId(field("id")?.as_u64()?),
        identity: Identity {
            kind: Cow::Owned(text(field("kind")?)?),
            subject,
            origin,
        },
        priority: pick(&PRIORITIES, field("priority")?)?,
        condition: pick(&CONDITIONS, field("condition")?)?,
        details: undetails(field("details")?)?,
        raised: time(field("raised")?)?,
        changed: time(field("changed")?)?,
        ended: optional(field("ended")?, time)?,
        acknowledged: optional(field("acknowledged")?, |a| {
            Some(Acknowledgement {
                actor: text(a.get(0)?)?,
                at: time(a.get(1)?)?,
            })
        })?,
        silence: optional(field("silence")?, |s| {
            Some(Silence {
                actor: text(s.get(0)?)?,
                at: time(s.get(1)?)?,
                until: time(s.get(2)?)?,
            })
        })?,
        escalated: optional(field("escalated")?, time)?,
    })
}

fn undetails(record: &Value) -> Option<Details> {
    let values = record
        .get("values")?
        .as_array()?
        .iter()
        .map(|pair| Some((Cow::Owned(text(pair.get(0)?)?), unfloat(pair.get(1)?)?)))
        .collect::<Option<_>>()?;
    let keys = record
        .get("keys")?
        .as_object()?
        .iter()
        .map(|(path, source)| {
            let source = optional(source, |s| s.as_str().map(SourceId::new))?;
            Some((Key::own(path).ok()?, source))
        })
        .collect::<Option<_>>()?;
    Some(Details {
        values,
        by: optional(record.get("by")?, text)?,
        position: optional(record.get("position")?, unposition)?,
        text: optional(record.get("text")?, text)?,
        keys,
        call: optional(record.get("call")?, uncall)?.map(Box::new),
        repeats: optional(record.get("repeats")?, |r| {
            Some(Repeats {
                times: whole(r.get(0)?)?,
                last: time(r.get(1)?)?,
                worst: unfloat(r.get(2)?)?,
                worst_excess: unfloat(r.get(3)?)?,
                acknowledged_excess: optional(r.get(4)?, unfloat)?,
            })
        })?,
    })
}

fn uncall(record: &Value) -> Option<Call> {
    let field = |name: &str| record.get(name);
    Some(Call {
        format: pick(&FORMATS, field("format")?)?,
        category: optional(field("category")?, |v| pick(&CATEGORIES, v))?,
        nature: optional(field("nature")?, |v| pick(&NATURES, v))?,
        caller: optional(field("caller")?, whole)?,
        in_distress: optional(field("in_distress")?, whole)?,
        position: optional(field("position")?, unposition)?,
        time: optional(field("time")?, |t| {
            Some((whole(t.get(0)?)?, whole(t.get(1)?)?))
        })?,
        relay: field("relay")?.as_bool()?,
        acknowledgement: field("acknowledgement")?.as_bool()?,
        cancelled: field("cancelled")?.as_bool()?,
        expansion: pick(&EXPANSIONS, field("expansion")?)?,
        datum: optional(field("datum")?, |v| pick(&DATUMS, v))?,
    })
}
