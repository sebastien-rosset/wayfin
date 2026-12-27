//! What the user chose: who may connect, and what is passed on.

use std::collections::BTreeSet;
use std::net::IpAddr;

use engine_api::{SignalKKind, SignalKServer};

/// The kind that a path of the own vessel is of.
pub(crate) fn kind_of(path: &str) -> SignalKKind {
    match path {
        "navigation.position" => SignalKKind::Position,
        "navigation.courseOverGroundTrue" | "navigation.speedOverGround" => SignalKKind::CogSog,
        "navigation.headingTrue" | "navigation.headingMagnetic" => SignalKKind::Heading,
        "navigation.speedThroughWater" => SignalKKind::Speed,
        "environment.water.temperature" => SignalKKind::WaterTemperature,
        "steering.rudderAngle" => SignalKKind::Rudder,
        _ if path.starts_with("environment.depth.") => SignalKKind::Depth,
        _ if path.starts_with("environment.wind.") => SignalKKind::Wind,
        _ => SignalKKind::Other,
    }
}

/// A block of addresses, `192.168.1.0/24`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Network {
    address: IpAddr,
    length: u8,
}

impl Network {
    /// A block written as `address/length`, or one address.
    pub fn parse(text: &str) -> Option<Self> {
        let (address, length) = match text.split_once('/') {
            Some((address, length)) => (address, Some(length)),
            None => (text, None),
        };
        let address: IpAddr = address.parse().ok()?;
        let most = if address.is_ipv4() { 32 } else { 128 };
        let length = match length {
            Some(length) => length.parse().ok()?,
            None => most,
        };
        (length <= most).then_some(Self { address, length })
    }

    pub(crate) fn contains(&self, address: IpAddr) -> bool {
        match (self.address, address.to_canonical()) {
            (IpAddr::V4(network), IpAddr::V4(address)) => {
                let mask = u32::MAX
                    .checked_shl(32 - u32::from(self.length))
                    .unwrap_or(0);
                network.to_bits() & mask == address.to_bits() & mask
            }
            (IpAddr::V6(network), IpAddr::V6(address)) => {
                let mask = u128::MAX
                    .checked_shl(128 - u32::from(self.length))
                    .unwrap_or(0);
                network.to_bits() & mask == address.to_bits() & mask
            }
            _ => false,
        }
    }
}

/// How the server behaves.
#[derive(Debug, Clone, Default)]
pub struct Options {
    /// Who may connect besides this computer.
    pub allow: Vec<Network>,
    /// The measured data that is passed on.
    pub relay: BTreeSet<SignalKKind>,
    /// Whether the active course is served.
    pub course: bool,
    /// What the own vessel is named after: the same text gives the same name.
    pub seed: String,
}

impl Options {
    /// The options of the settings, for a vessel named after `seed`.
    ///
    /// # Errors
    ///
    /// A block of the list is none.
    pub fn new(server: &SignalKServer, seed: String) -> Result<Self, String> {
        let allow = server
            .allow
            .iter()
            .map(|text| Network::parse(text).ok_or_else(|| format!("{text} is no CIDR block")))
            .collect::<Result<_, _>>()?;
        Ok(Self {
            allow,
            relay: server.relay.clone(),
            course: server.course,
            seed,
        })
    }

    pub(crate) fn admits(&self, address: IpAddr) -> bool {
        address.to_canonical().is_loopback()
            || self.allow.iter().any(|network| network.contains(address))
    }

    /// The context of the own vessel.
    pub(crate) fn self_context(&self) -> String {
        // FNV-1a, twice over, for the 128 bits of a UUID.
        let hash = |start: u64| {
            self.seed.bytes().fold(start, |hash, byte| {
                (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
            })
        };
        let high = hash(0xcbf2_9ce4_8422_2325);
        let low = hash(high);
        let bits = (u128::from(high) << 64) | u128::from(low);
        // Version 4 and the variant of RFC 9562.
        let bits = (bits & !(0xf << 76) & !(0x3 << 62)) | (0x4 << 76) | (0x2 << 62);
        format!(
            "vessels.urn:mrn:signalk:uuid:{}",
            uuid(&format!("{bits:032x}"))
        )
    }
}

/// Thirty-two hex digits as a UUID is written. Another text is returned as it is.
pub(crate) fn uuid(hex: &str) -> String {
    if hex.len() != 32 || !hex.is_ascii() {
        return hex.to_owned();
    }
    format!(
        "{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    )
}

#[cfg(test)]
mod tests;
