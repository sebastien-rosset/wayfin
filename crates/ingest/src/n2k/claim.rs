//! Being a device on an NMEA 2000 bus (SPEC-0190): claiming an address, keeping it against others,
//! and answering what every device is asked. Pure: time is an argument, and sending is the caller's.
//! Nothing here depends on how frames reach the bus, so a CAN interface can use it unchanged.
//!
//! No standard was read for this. canboatjs (Apache-2.0) shows how software claims an address.

use std::collections::BTreeMap;
use std::time::Duration;

use super::Message;
use super::pgn::{FieldValue, Value, definitions, encode};

/// The manufacturer code in the NAME. NMEA assigns codes to its members and the project has none;
/// this one is unlikely to be in use, and is not one of the values at the top that say
/// "not available", "out of range" or "reserved" (SPEC-0190, Decision 1).
pub const MANUFACTURER: u16 = 2040;
/// The source address of a device that has none.
pub const NO_ADDRESS: u8 = 254;
/// The highest address that can be claimed.
const HIGHEST_ADDRESS: u8 = 251;
/// The wait after asking who is there, and after claiming (Decision 5).
const WAIT: Duration = Duration::from_secs(1);
/// The time between two heartbeats.
const HEARTBEAT: Duration = Duration::from_secs(60);

const ACKNOWLEDGEMENT: u32 = 59_392;
const REQUEST: u32 = 59_904;
const CLAIM: u32 = 60_928;
const PGN_LIST: u32 = 126_464;
const HEARTBEAT_PGN: u32 = 126_993;
const PRODUCT: u32 = 126_996;

/// What the engine writes to the bus.
const TRANSMITTED: [u32; 29] = [
    ACKNOWLEDGEMENT,
    REQUEST,
    CLAIM,
    PGN_LIST,
    HEARTBEAT_PGN,
    PRODUCT,
    127_245,
    127_250,
    127_488,
    127_489,
    127_493,
    128_259,
    128_267,
    129_025,
    129_026,
    129_038,
    129_039,
    129_040,
    129_041,
    129_283,
    129_284,
    129_285,
    129_793,
    129_794,
    129_798,
    129_808,
    129_809,
    129_810,
    130_306,
];
/// What it takes from the bus as a device.
const RECEIVED: [u32; 2] = [REQUEST, CLAIM];

/// What is kept of the engine across restarts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Identity {
    /// Made once, 21 bits.
    pub unique: u32,
    /// The address last held, or the first to try.
    pub address: u8,
}

impl Identity {
    /// The NAME: a PC gateway (function 130 of class 25) of the marine industry that can take any
    /// address.
    pub fn name(self) -> u64 {
        u64::from(self.unique & 0x1F_FFFF)
            | u64::from(MANUFACTURER) << 21
            | 130 << 40
            | 25 << 49
            | 4 << 60
            | 1 << 63
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Idle,
    /// Waiting for who is there to answer.
    Asking {
        until: Duration,
    },
    /// Waiting for someone to claim the same address.
    Claiming {
        address: u8,
        until: Duration,
    },
    Claimed {
        address: u8,
        next_beat: Duration,
    },
    /// No address could be claimed.
    Failed,
}

/// One device's claim of an address.
#[derive(Debug, Clone)]
pub struct Claimer {
    identity: Identity,
    state: State,
    /// The NAME of whoever claimed each address.
    taken: BTreeMap<u8, u64>,
    beats: u8,
}

fn message(pgn: u32, priority: u8, source: u8, destination: Option<u8>, data: Vec<u8>) -> Message {
    Message {
        pgn,
        priority,
        source,
        destination,
        time: None,
        data,
    }
}

/// The request for product information, of one device or of all.
fn ask_product(address: u8, of: Option<u8>) -> Message {
    let data = PRODUCT.to_le_bytes()[..3].to_vec();
    message(REQUEST, 6, address, of, data)
}

fn written(pgn: u32, values: &[(&'static str, usize, Value<'static>)]) -> Option<Vec<u8>> {
    let values: Vec<FieldValue<'_>> = values
        .iter()
        .map(|(id, repetition, value)| FieldValue {
            id,
            repetition: *repetition,
            inner: 0,
            value: value.clone(),
        })
        .collect();
    encode(definitions(pgn).first()?, &values).ok()
}

impl Claimer {
    /// A device that has not joined yet.
    pub fn new(identity: Identity) -> Self {
        Self {
            identity,
            state: State::Idle,
            taken: BTreeMap::new(),
            beats: 0,
        }
    }

    /// Its NAME.
    pub fn name(&self) -> u64 {
        self.identity.name()
    }

    /// The address it holds; `None` until its claim has stood for the wait.
    pub fn address(&self) -> Option<u8> {
        match self.state {
            State::Claimed { address, .. } => Some(address),
            _ => None,
        }
    }

    /// Whether no address could be claimed.
    pub fn failed(&self) -> bool {
        self.state == State::Failed
    }

    /// Joins the bus: asks every device for its claim.
    pub fn start(&mut self, now: Duration) -> Vec<Message> {
        self.taken.clear();
        self.state = State::Asking {
            until: now.saturating_add(WAIT),
        };
        let data = CLAIM.to_le_bytes()[..3].to_vec();
        vec![message(REQUEST, 6, NO_ADDRESS, None, data)]
    }

    /// Time passes.
    pub fn tick(&mut self, now: Duration) -> Vec<Message> {
        match self.state {
            State::Asking { until } if now >= until => self.take(now, self.identity.address),
            State::Claiming { address, until } if now >= until => {
                self.identity.address = address;
                self.state = State::Claimed {
                    address,
                    next_beat: now.saturating_add(HEARTBEAT),
                };
                // Who everybody on the bus is (SPEC-0190): only a device can ask.
                vec![ask_product(address, None)]
            }
            State::Claimed { address, next_beat } if now >= next_beat => {
                self.state = State::Claimed {
                    address,
                    next_beat: now.saturating_add(HEARTBEAT),
                };
                self.heartbeat(address)
            }
            _ => Vec::new(),
        }
    }

    /// The claim as it was last made, to be sent again.
    pub fn claim_again(&self) -> Option<Message> {
        match self.state {
            State::Claiming { address, .. } | State::Claimed { address, .. } => {
                Some(self.claim(address))
            }
            State::Failed => Some(self.claim(NO_ADDRESS)),
            _ => None,
        }
    }

    /// Takes a message that another device sent.
    pub fn hear(&mut self, now: Duration, heard: &Message) -> Vec<Message> {
        match heard.pgn {
            CLAIM => self.heard_claim(now, heard),
            REQUEST => self.asked(heard),
            _ => Vec::new(),
        }
    }

    fn heard_claim(&mut self, now: Duration, heard: &Message) -> Vec<Message> {
        let Ok(name) = <[u8; 8]>::try_from(heard.data.as_slice()).map(u64::from_le_bytes) else {
            return Vec::new();
        };
        if name == self.name() {
            return Vec::new();
        }
        let known = self.taken.values().any(|held| *held == name);
        // A device has one address.
        self.taken.retain(|_, held| *held != name);
        if heard.source > HIGHEST_ADDRESS {
            return Vec::new();
        }
        self.taken.insert(heard.source, name);
        match self.state {
            State::Claiming { address, .. } | State::Claimed { address, .. }
                if address == heard.source =>
            {
                if name < self.name() {
                    self.take(now, address)
                } else {
                    // Ours stands: they have to go.
                    self.taken.remove(&address);
                    vec![self.claim(address)]
                }
            }
            // One that has joined since everybody was asked.
            State::Claimed { address, .. } if !known => {
                vec![ask_product(address, Some(heard.source))]
            }
            _ => Vec::new(),
        }
    }

    /// Claims `preferred`, or the next address that nobody is heard to hold.
    fn take(&mut self, now: Duration, preferred: u8) -> Vec<Message> {
        let start = preferred.min(HIGHEST_ADDRESS);
        let free = (start..=HIGHEST_ADDRESS)
            .chain(0..start)
            .find(|address| !self.taken.contains_key(address));
        match free {
            Some(address) => {
                self.state = State::Claiming {
                    address,
                    until: now.saturating_add(WAIT),
                };
                vec![self.claim(address)]
            }
            None => {
                self.state = State::Failed;
                vec![self.claim(NO_ADDRESS)]
            }
        }
    }

    fn claim(&self, address: u8) -> Message {
        let data = self.name().to_le_bytes().to_vec();
        message(CLAIM, 6, address, None, data)
    }

    fn asked(&mut self, heard: &Message) -> Vec<Message> {
        let [a, b, c, ..] = heard.data[..] else {
            return Vec::new();
        };
        let pgn = u32::from_le_bytes([a, b, c, 0]);
        let ours = match self.state {
            State::Claiming { address, .. } | State::Claimed { address, .. } => address,
            State::Failed => NO_ADDRESS,
            State::Idle | State::Asking { .. } => return Vec::new(),
        };
        if heard.destination.is_some_and(|to| to != ours) {
            return Vec::new();
        }
        if pgn == CLAIM {
            return vec![self.claim(ours)];
        }
        // Nothing else is said before the address is held.
        let Some(address) = self.address() else {
            return Vec::new();
        };
        match pgn {
            PRODUCT => self.product(address).into_iter().collect(),
            PGN_LIST => {
                let asker = (heard.source <= HIGHEST_ADDRESS).then_some(heard.source);
                [(0, &TRANSMITTED[..]), (1, &RECEIVED[..])]
                    .into_iter()
                    .filter_map(|(function, list)| pgn_list(address, asker, function, list))
                    .collect()
            }
            _ if heard.destination.is_some() => {
                // NAK; no group function; reserved; the number asked for.
                let data = vec![1, 0xFF, 0xFF, 0xFF, 0xFF, a, b, c];
                vec![message(
                    ACKNOWLEDGEMENT,
                    6,
                    address,
                    Some(heard.source),
                    data,
                )]
            }
            _ => Vec::new(),
        }
    }

    fn product(&self, address: u8) -> Option<Message> {
        let text = |value: &str| Value::Text(value.to_owned());
        let data = written(
            PRODUCT,
            &[
                ("nmea2000Version", 0, Value::Number(2.1)),
                ("productCode", 0, Value::Number(1.0)),
                ("modelId", 0, text("Navigation app")),
                ("softwareVersionCode", 0, text(env!("CARGO_PKG_VERSION"))),
                ("modelVersion", 0, text("")),
                (
                    "modelSerialCode",
                    0,
                    text(&self.identity.unique.to_string()),
                ),
                ("loadEquivalency", 0, Value::Number(0.0)),
            ],
        )?;
        Some(message(PRODUCT, 6, address, None, data))
    }

    fn heartbeat(&mut self, address: u8) -> Vec<Message> {
        let sequence = self.beats;
        self.beats = (self.beats + 1) % 253;
        let data = written(
            HEARTBEAT_PGN,
            &[
                (
                    "dataTransmitOffset",
                    0,
                    Value::Number(HEARTBEAT.as_secs_f64()),
                ),
                ("sequenceCounter", 0, Value::Number(f64::from(sequence))),
            ],
        );
        data.map(|data| message(HEARTBEAT_PGN, 7, address, None, data))
            .into_iter()
            .collect()
    }
}

/// One of the two lists of 126464: 0 what is transmitted, 1 what is received.
fn pgn_list(address: u8, asker: Option<u8>, function: u64, list: &[u32]) -> Option<Message> {
    let mut values = vec![("functionCode", 0, Value::Code(function))];
    values.extend(
        list.iter()
            .enumerate()
            .map(|(i, &pgn)| ("pgn", i, Value::Code(u64::from(pgn)))),
    );
    let data = written(PGN_LIST, &values)?;
    Some(message(PGN_LIST, 6, address, asker, data))
}

#[cfg(test)]
mod tests;
