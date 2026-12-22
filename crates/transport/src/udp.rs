//! A UDP listener endpoint (SPEC-0021 criterion 5).

use std::io::{self, Read};
use std::net::UdpSocket;

use crate::connection::{Endpoint, Kind, READ_TIMEOUT};

/// Binds to `address` (`host:port`) and reads datagrams.
#[derive(Debug, Clone)]
pub struct Udp {
    address: String,
}

impl Udp {
    /// An endpoint for `address`.
    pub fn new(address: impl Into<String>) -> Self {
        Self {
            address: address.into(),
        }
    }
}

/// A bound socket as a reader: one `read` is one datagram.
#[derive(Debug)]
pub struct UdpReader(UdpSocket);

impl Read for UdpReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.0.recv(buf)
    }
}

impl Endpoint for Udp {
    type Reader = UdpReader;

    fn open(&mut self, baud: Option<u32>) -> io::Result<UdpReader> {
        let _ = baud;
        let socket = UdpSocket::bind(&self.address)?;
        socket.set_read_timeout(Some(READ_TIMEOUT))?;
        Ok(UdpReader(socket))
    }

    fn kind(&self) -> Kind {
        Kind::Datagram
    }
}

#[cfg(test)]
mod tests;
