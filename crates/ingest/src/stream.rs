//! Byte streams: lines from serial ports, sockets and logs, baud-rate detection, reconnection and replay.
//!
//! Spec: `specs/0020-nmea0183-byte-streams.md`. Pure: nothing here reads a clock, a file, a socket or a
//! random number generator. Time is an argument (a `Duration` since the start of the link or the replay)
//! and so is the jitter of a back-off, so the same code is driven by a test, by a replay at any speed and
//! by a live port. The I/O is SPEC-0021.

pub mod baud;
pub mod frame;
pub mod link;
pub mod replay;
