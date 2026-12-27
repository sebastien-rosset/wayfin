//! The Signal K server that the settings ask for (SPEC-0165). The engine reads the settings and a
//! program that serves does what they say.

use std::collections::BTreeSet;
use std::net::SocketAddr;

/// A kind of measured data that is passed on only when the user turns it on (ADR-0013, rule 6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum SignalKKind {
    /// Where the boat is.
    Position,
    /// Course and speed over ground.
    CogSog,
    /// Heading, true or magnetic.
    Heading,
    /// Depths.
    Depth,
    /// Speed through the water.
    Speed,
    /// Wind.
    Wind,
    /// The temperature of the water.
    WaterTemperature,
    /// The rudder angle.
    Rudder,
    /// What AIS says of other stations.
    Ais,
    /// Every other measured path.
    Other,
}

const KINDS: [(&str, SignalKKind); 10] = [
    ("position", SignalKKind::Position),
    ("cog-sog", SignalKKind::CogSog),
    ("heading", SignalKKind::Heading),
    ("depth", SignalKKind::Depth),
    ("speed", SignalKKind::Speed),
    ("wind", SignalKKind::Wind),
    ("water-temperature", SignalKKind::WaterTemperature),
    ("rudder", SignalKKind::Rudder),
    ("ais", SignalKKind::Ais),
    ("other", SignalKKind::Other),
];

impl SignalKKind {
    /// The kind of a name, as the settings write it.
    pub fn named(name: &str) -> Option<Self> {
        KINDS
            .iter()
            .find(|(known, _)| *known == name)
            .map(|(_, kind)| *kind)
    }
}

/// What a Signal K server is to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignalKServer {
    /// Where it listens.
    pub address: SocketAddr,
    /// Who may connect besides this computer: addresses and CIDR blocks.
    pub allow: Vec<String>,
    /// The measured data that is passed on.
    pub relay: BTreeSet<SignalKKind>,
    /// Whether the active course is served.
    pub course: bool,
}
