//! A TCP client endpoint (SPEC-0021 criteria 1 to 4).

use std::io::{self, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

use crate::connection::{Endpoint, Kind, READ_TIMEOUT, WRITE_TIMEOUT};

pub mod server;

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
        let _ = baud;
        let mut last = io::Error::from(io::ErrorKind::NotFound);
        // A name may have several addresses (IPv4 and IPv6); the first that answers wins.
        for address in self.address.to_socket_addrs()? {
            match TcpStream::connect_timeout(&address, CONNECT_TIMEOUT) {
                Ok(stream) => {
                    stream.set_read_timeout(Some(READ_TIMEOUT))?;
                    stream.set_write_timeout(Some(WRITE_TIMEOUT))?;
                    // Sentences are small and the gateway is waiting for nothing: no delay for them.
                    stream.set_nodelay(true)?;
                    return Ok(stream);
                }
                Err(error) => last = error,
            }
        }
        Err(last)
    }

    fn writer(&self, reader: &TcpStream) -> io::Result<Option<Box<dyn Write + Send>>> {
        Ok(Some(Box::new(reader.try_clone()?)))
    }

    fn kind(&self) -> Kind {
        Kind::Stream
    }
}

#[cfg(test)]
mod tests;
