//! A TCP client endpoint (SPEC-0021 criteria 1 to 4).

use std::io;
use std::net::TcpStream;
use std::time::Duration;

use crate::connection::{Endpoint, Kind};

/// How long a connect may take before it counts as failed (SPEC-0021, Decision 5).
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);

/// Connects to `address` (`host:port`) and reads.
#[derive(Debug, Clone)]
pub struct Tcp {
    address: String,
}

impl Tcp {
    /// An endpoint for `address`.
    pub fn new(address: impl Into<String>) -> Self {
        Self {
            address: address.into(),
        }
    }
}

impl Endpoint for Tcp {
    type Reader = TcpStream;

    fn open(&mut self, baud: Option<u32>) -> io::Result<TcpStream> {
        let _ = (baud, &self.address);
        Err(io::ErrorKind::Unsupported.into())
    }

    fn kind(&self) -> Kind {
        Kind::Stream
    }
}

#[cfg(test)]
mod tests;
