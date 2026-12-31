//! What is served now: one item for each path of each vessel and station.

use std::time::Duration;

use engine_api::{
    Context, Freshness, Kind, Monotonic, NavigationStatus, Position, Quality, SignalKKind, Size,
    StatementOrigin, Target, TurnRate, Value, View, utc_text,
};
use serde_json::{Map, Value as Json, json};

use crate::options::{Options, kind_of, uuid};

/// One value that is served.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Item {
    /// The vessel or station, `vessels.urn:…`.
    pub context: String,
    /// The path; empty for what is written at the root of the vessel.
    pub path: String,
    pub value: Json,
    pub source: String,
    /// When the engine got it, in milliseconds since 1970, if the engine has a date.
    pub time: Option<i64>,
    /// What tells one report from the next: an item is sent again only when this changes.
    pub report: u64,
}

/// Everything that may be served now.
pub(crate) fn items(view: &View, options: &Options) -> Vec<Item> {
    let mut items = Vec::new();
    // Nothing of a played log is the boat now, and what the engine works out from it is not either.
    if view.is_replayed() {
        return items;
    }
    own(view, options, &mut items);
    if options.course {
        course(view, options, &mut items);
    }
    if options.relay.contains(&SignalKKind::Ais) {
        for target in view.targets().filter(|target| !target.is_own()) {
            station(view, target, &mut items);
        }
    }
    items
}

/// A number as JSON has it; `None` if it is not finite.
fn number(value: f64) -> Option<Json> {
    serde_json::Number::from_f64(value).map(Json::Number)
}

pub(crate) fn position(position: Position) -> Json {
    json!({
        "latitude": position.latitude_degrees(),
        "longitude": position.longitude_degrees(),
    })
}

/// When something of this age was got.
fn time(view: &View, age: Duration) -> Option<i64> {
    let age = i64::try_from(age.as_millis()).ok()?;
    view.date().millis.map(|now| now.saturating_sub(age))
}

fn own(view: &View, options: &Options, items: &mut Vec<Item>) {
    let context = options.self_context();
    for key in view.keys() {
        if key.context != Context::SelfVessel {
            continue;
        }
        let Some(reading) = view.get(&key) else {
            continue;
        };
        if reading.freshness != Freshness::Fresh || reading.quality != Quality::Good {
            continue;
        }
        let allowed = match reading.origin {
            StatementOrigin::Engine => true,
            StatementOrigin::Input => options.relay.contains(&kind_of(key.path.as_str())),
            StatementOrigin::Plugin | StatementOrigin::Ai | StatementOrigin::Replay => false,
        };
        if !allowed {
            continue;
        }
        let value = match &reading.value {
            Value::Number(value) if key.path.as_str() == TIME_OFFSET => number(hhmm(*value)),
            Value::Number(value) => number(*value),
            Value::Position(value) => Some(position(*value)),
            Value::Code(code) => Some(Json::from(code.as_ref())),
            Value::Time(millis) => Some(Json::from(utc_text(*millis))),
        };
        let Some(value) = value else {
            continue;
        };
        items.push(Item {
            context: context.clone(),
            path: key.path.as_str().to_owned(),
            value,
            source: reading.source.as_str().to_owned(),
            time: time(view, reading.age),
            report: reading.received.as_nanos(),
        });
    }
}

/// The path that Signal K writes as `(-)hhmm` and the store holds in seconds (SPEC-0168).
const TIME_OFFSET: &str = "environment.time.timezoneOffset";

/// Seconds ahead of UTC as `(-)hhmm`: -12 600 s is -330.
fn hhmm(seconds: f64) -> f64 {
    let minutes = (seconds / 60.0).trunc();
    (minutes / 60.0).trunc() * 100.0 + minutes % 60.0
}

/// The source of what the engine itself says of the course.
const ENGINE: &str = "engine";

fn course(view: &View, options: &Options, items: &mut Vec<Item>) {
    // A client may steer by what it is told, so a course that is not to be steered is not told.
    let Some(course) = view.course().filter(|course| course.may_steer()) else {
        return;
    };
    let context = options.self_context();
    let mut add = |path: &str, value: Json| {
        // Sent when it changes: what it says is its report.
        let report = hash(&value.to_string());
        items.push(Item {
            context: context.clone(),
            path: format!("navigation.course.{path}"),
            value,
            source: ENGINE.to_owned(),
            time: view.date().millis,
            report,
        });
    };
    if let Some(route) = &course.route {
        add(
            "activeRoute",
            json!({
                "href": format!("/resources/routes/{}", uuid(route.id.as_str())),
                "name": route.name,
                "pointIndex": route.index,
                "pointTotal": route.points,
                "reverse": route.reversed,
            }),
        );
        if let Some(millis) = route.activated {
            add("startTime", utc_text(millis).into());
        }
    }
    let kind = if course.route.is_some() {
        "RoutePoint"
    } else {
        "Location"
    };
    add(
        "nextPoint",
        json!({ "type": kind, "position": position(course.destination.position) }),
    );
    add(
        "previousPoint",
        json!({ "position": position(course.leg_start) }),
    );
    let Some(values) = course.values else {
        return;
    };
    let calc = [
        ("crossTrackError", Some(values.cross_track)),
        ("bearingTrue", Some(values.bearing.radians())),
        ("bearingTrackTrue", Some(values.track.radians())),
        ("distance", Some(values.distance)),
        ("velocityMadeGood", values.closing_speed),
        ("timeToGo", values.time_to_go),
    ];
    for (name, value) in calc {
        if let Some(value) = value.and_then(number) {
            add(&format!("calcValues.{name}"), value);
        }
    }
}

fn hash(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

/// Where a station is filed, by what it is.
fn context_of(target: &Target) -> String {
    let group = match target.kind() {
        Kind::BaseStation => "shore.basestations",
        Kind::Aircraft => "aircraft",
        Kind::AidToNavigation => "atons",
        _ => "vessels",
    };
    format!("{group}.{}", target.context())
}

/// What the reports of one station say, while they are fresh.
fn station(view: &View, target: &Target, items: &mut Vec<Item>) {
    // A station is served while where it says it is stays fresh (criterion 11).
    let Some(motion) = view
        .motion(target)
        .filter(|motion| motion.freshness == Freshness::Fresh)
    else {
        return;
    };
    let now = view.now();
    let context = context_of(target);
    let mut add = |path: &str, value: Json, source: &str, received: Monotonic| {
        items.push(Item {
            context: context.clone(),
            path: path.to_owned(),
            value,
            source: source.to_owned(),
            time: time(view, now.since(received)),
            report: received.as_nanos(),
        });
    };
    if motion.group.quality == Quality::Good {
        let (value, source) = (&motion.group.value, motion.group.source.as_str());
        let received = motion.group.received;
        // A position that is not from a working receiver would be taken for a fix.
        let measured = matches!(value.fix, None | Some(engine_api::Fix::Live));
        if let Some(at) = value.position.filter(|_| measured) {
            let mut at = position(at);
            if let (Some(object), Some(altitude)) =
                (at.as_object_mut(), value.altitude.and_then(number))
            {
                object.insert("altitude".to_owned(), altitude);
            }
            add("navigation.position", at, source, received);
        }
        let turn = match value.turn_rate {
            Some(TurnRate::Rate(rate)) => Some(rate),
            _ => None,
        };
        let numbers = [
            ("navigation.speedOverGround", value.speed),
            (
                "navigation.courseOverGroundTrue",
                value.course.map(|a| a.radians()),
            ),
            ("navigation.headingTrue", value.heading.map(|a| a.radians())),
            ("navigation.rateOfTurn", turn),
        ];
        for (path, value) in numbers {
            if let Some(value) = value.and_then(number) {
                add(path, value, source, received);
            }
        }
        if let Some(status) = value.status.and_then(state) {
            add("navigation.state", status.into(), source, received);
        }
    }
    // The number, from whatever last said where the station is.
    {
        let mut root = Map::new();
        root.insert("mmsi".to_owned(), format!("{:09}", target.mmsi()).into());
        if let Some(name) = target.name().and_then(|name| name.value.as_deref()) {
            root.insert("name".to_owned(), name.into());
        }
        // Sent again when the name arrives.
        let received = target
            .name()
            .map_or(target.first_heard(), |name| name.received);
        add(
            "",
            Json::Object(root),
            motion.group.source.as_str(),
            received,
        );
    }
    if let Some(data) = target.data() {
        let (value, source, received) = (&data.value, data.source.as_str(), data.received);
        if let Some(call_sign) = &value.call_sign {
            add(
                "communication.callsignVhf",
                call_sign.as_ref().into(),
                source,
                received,
            );
        }
        if let Some(imo) = value.imo {
            add(
                "registrations.imo",
                format!("IMO {imo}").into(),
                source,
                received,
            );
        }
        if let Some(ship_type) = value.ship_type {
            add(
                "design.aisShipType",
                json!({ "id": ship_type }),
                source,
                received,
            );
        }
        if let Some(Size::Dimensions {
            to_bow,
            to_stern,
            to_port,
            to_starboard,
        }) = value.size
        {
            let length = u32::from(to_bow) + u32::from(to_stern);
            let beam = u32::from(to_port) + u32::from(to_starboard);
            if to_bow > 0 && to_stern > 0 {
                add(
                    "design.length",
                    json!({ "overall": length }),
                    source,
                    received,
                );
                add("sensors.ais.fromBow", to_bow.into(), source, received);
            }
            if to_port > 0 && to_starboard > 0 {
                add("design.beam", beam.into(), source, received);
                let off = (f64::from(to_port) - f64::from(to_starboard)) / 2.0;
                if let Some(off) = number(off) {
                    add("sensors.ais.fromCenter", off, source, received);
                }
            }
        }
    }
    if let Some(voyage) = target.voyage() {
        let (value, source, received) = (&voyage.value, voyage.source.as_str(), voyage.received);
        if let Some(destination) = &value.destination {
            add(
                "navigation.destination.commonName",
                destination.as_ref().into(),
                source,
                received,
            );
        }
        if let Some(draught) = value.draught.and_then(number) {
            add(
                "design.draft",
                json!({ "current": draught }),
                source,
                received,
            );
        }
    }
}

/// A navigational status as Signal K names it.
fn state(status: NavigationStatus) -> Option<&'static str> {
    Some(match status {
        NavigationStatus::UnderWayEngine => "motoring",
        NavigationStatus::AtAnchor => "anchored",
        NavigationStatus::NotUnderCommand => "not under command",
        NavigationStatus::RestrictedManoeuvrability => "restricted manouverability",
        NavigationStatus::ConstrainedByDraught => "constrained by draft",
        NavigationStatus::Moored => "moored",
        NavigationStatus::Aground => "aground",
        NavigationStatus::Fishing => "fishing",
        NavigationStatus::UnderWaySailing => "sailing",
        NavigationStatus::TowingAstern => "towing < 200m",
        NavigationStatus::PushingAhead => "pushing",
        NavigationStatus::BeaconActive => "ais-sart",
        NavigationStatus::Reserved => return None,
    })
}

/// The items as one Signal K document.
pub(crate) fn document(items: &[Item], self_context: &str) -> Json {
    let mut root = json!({
        "version": crate::model::VERSION,
        "self": self_context,
        "vessels": {},
    });
    for item in items {
        let mut node = &mut root;
        // A context is `group.urn:…`, or `shore.basestations.urn:…`; a URN has no dot.
        for segment in item.context.split('.') {
            node = child(node, segment);
        }
        if item.path.is_empty() {
            if let (Some(node), Some(value)) = (node.as_object_mut(), item.value.as_object()) {
                node.extend(value.clone());
            }
            continue;
        }
        for segment in item.path.split('.') {
            node = child(node, segment);
        }
        if let Some(node) = node.as_object_mut() {
            node.insert("value".to_owned(), item.value.clone());
            node.insert("$source".to_owned(), item.source.clone().into());
            if let Some(time) = item.time {
                node.insert("timestamp".to_owned(), utc_text(time).into());
            }
        }
    }
    root
}

/// The object below `node` that is named `name`, made if it is not there.
fn child<'a>(node: &'a mut Json, name: &str) -> &'a mut Json {
    if !node.is_object() {
        *node = json!({});
    }
    let Json::Object(object) = node else {
        return node;
    };
    object.entry(name).or_insert_with(|| json!({}))
}

/// The version of the Signal K specification that is written.
pub(crate) const VERSION: &str = "1.7.0";
