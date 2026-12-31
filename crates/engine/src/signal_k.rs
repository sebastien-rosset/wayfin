//! The settings of the Signal K server (SPEC-0165). The server is a client program's; the engine
//! owns the configuration (ADR-0029), so it reads the settings and passes on what they ask for.

use std::net::SocketAddr;

use config::reference::Doc;
use config::{Applies, Definition, Kind, Literal, Settings, Value};
use engine_api::{SignalKKind, SignalKServer};
use transport::tcp::server::parse_allowlist;

/// Where to listen.
const ADDRESS: &str = "signalk.address";
/// Who may connect.
const ALLOW: &str = "signalk.allow";
/// The measured data that is passed on.
const RELAY: &str = "signalk.relay";
/// Whether the active course is served.
const COURSE: &str = "signalk.course";

/// The definitions.
pub const DEFINITIONS: &[Definition] = &[
    Definition {
        key: ADDRESS,
        kind: Kind::Text {
            pattern: "^\\S+:[0-9]{1,5}$",
            check: |text| text.parse::<SocketAddr>().is_ok(),
        },
        default: None,
        applies: Applies::AfterRestart,
        description: "The IP address and port to serve Signal K on. With no value nothing is served.",
        doc: Doc::new("signal k", "The server listens here for Signal K clients. An address other than this computer's loopback also needs signalk.allow.").absent("no Signal K server runs").related(&["signalk.allow"]),
    },
    Definition {
        key: ALLOW,
        kind: Kind::List {
            pattern: "^[^,]+$",
            check: block,
            max: 64,
        },
        default: None,
        applies: Applies::AfterRestart,
        description: "Who may connect to the Signal K server besides this computer.",
        doc: Doc::new("signal k", "Which other computers may connect, as addresses or ranges. This computer may always connect. It is required when signalk.address is not loopback.").absent("only this computer may connect").related(&["signalk.address"]),
    },
    Definition {
        key: COURSE,
        kind: Kind::Bool,
        default: Some(Literal::Bool(false)),
        applies: Applies::AfterRestart,
        description: "Whether the Signal K server gives the active course.",
        doc: Doc::new("signal k", "Turns on serving the active course to Signal K clients.").related(&["signalk.address"]),
    },
    Definition {
        key: RELAY,
        kind: Kind::List {
            pattern: "^(position|cog-sog|heading|depth|speed|wind|water-temperature|rudder|ais|other)$",
            check: |text| SignalKKind::named(text).is_some(),
            max: 16,
        },
        default: None,
        applies: Applies::AfterRestart,
        description: "The measured values that the Signal K server passes on; none when absent.",
        doc: Doc::new("signal k", "The kinds of measured value that the server passes on to its clients. Each must be listed to be served.").absent("no measured value is passed on").related(&["signalk.address"]),
    },
];

fn block(text: &str) -> bool {
    !text.contains(',') && parse_allowlist(text).is_ok_and(|list| !list.is_empty())
}

/// What the settings ask for, and why nothing is served where they ask for what may not be.
pub fn asked(settings: &Settings) -> (Option<SignalKServer>, Option<String>) {
    let Some(address) = settings
        .text(ADDRESS)
        .and_then(|text| text.parse::<SocketAddr>().ok())
    else {
        return (None, None);
    };
    let list = |key| match settings.get(key) {
        Some((Value::List(list), _)) => list.clone(),
        _ => Vec::new(),
    };
    let allow = list(ALLOW);
    if !address.ip().to_canonical().is_loopback() && allow.is_empty() {
        let why = format!(
            "{ADDRESS}: {address} can be reached from the network, so nothing is served until \
             {ALLOW} says who may connect"
        );
        return (None, Some(why));
    }
    let relay = list(RELAY)
        .iter()
        .filter_map(|name| SignalKKind::named(name))
        .collect();
    let course = matches!(settings.get(COURSE), Some((Value::Bool(true), _)));
    let server = SignalKServer {
        address,
        allow,
        relay,
        course,
    };
    (Some(server), None)
}
