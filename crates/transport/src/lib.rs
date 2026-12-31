//! I/O for the inputs: TCP, UDP, serial ports, log files, Linux CAN interfaces and Bluetooth.
//!
//! Spec: `specs/0021-nmea0183-transports.md`, ADR-0028. The logic of a byte stream is `ingest::stream`
//! (SPEC-0020); this crate opens the port or socket, waits for bytes with a timeout, and reports lines and
//! states as events on a channel the caller owns.

pub mod bluetooth;
pub mod clock;
pub mod connection;
pub mod file;
pub mod serial;
pub mod socketcan;
pub mod tcp;
pub mod udp;

pub use clock::{RunClock, Time};
pub use connection::{
    BaudMode, Config, ConnectionId, Endpoint, Event, Handle, Kind, Reason, SendError, State, Stats,
    send_to_all, spawn,
};

#[cfg(test)]
mod testkit;
