//! A TCP server endpoint: devices that connect in (SPEC-0030).
//!
//! Red phase: the types and signatures of SPEC-0030 with behaviour that fails its tests.

use std::io::{self, Read};
use std::net::{IpAddr, SocketAddr, TcpStream};

use crate::connection::{Endpoint, Kind};

/// The most connections a server accepts at once (SPEC-0030, Decision 3).
pub const MAX_LIMIT: usize = 16;
/// The default number of connections.
pub const DEFAULT_LIMIT: usize = 4;

/// Which peers may connect: single addresses and CIDR ranges.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Allowlist {
    entries: Vec<String>,
}

/// An entry of an allowlist that is not an address or a range.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AllowlistError {
    /// The entry, as given.
    pub entry: String,
    /// What is wrong with it.
    pub reason: &'static str,
}

impl Allowlist {
    /// Whether no entry is listed.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Whether `ip` is in an entry.
    pub fn allows(&self, ip: IpAddr) -> bool {
        let _ = ip;
        false
    }
}

/// Reads a comma-separated allowlist (`192.168.1.0/24, fd00::/8, 10.0.0.7`).
pub fn parse_allowlist(text: &str) -> Result<Allowlist, AllowlistError> {
    let _ = text;
    Ok(Allowlist::default())
}

/// What a server is built from.
#[derive(Debug, Clone)]
pub struct ServerConfig {
    /// The address to listen on; `None` is loopback.
    pub address: Option<IpAddr>,
    /// The port; 0 asks for a free one.
    pub port: u16,
    /// Who may connect.
    pub allowlist: Allowlist,
    /// How many connections at once.
    pub limit: usize,
}

impl ServerConfig {
    /// Loopback, the default limit.
    pub fn new(port: u16, allowlist: Allowlist) -> Self {
        Self {
            address: None,
            port,
            allowlist,
            limit: DEFAULT_LIMIT,
        }
    }
}

/// Why a server could not be built.
#[derive(Debug)]
pub enum ServerError {
    /// The allowlist has no entry.
    NoAllowlist,
    /// The limit is 0 or more than [`MAX_LIMIT`].
    BadLimit(usize),
    /// The socket could not be bound.
    Bind(io::Error),
}

/// What a server has done so far.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ServerStats {
    /// Connections handed to a place.
    pub accepted: u64,
    /// Peers closed because their address is not on the allowlist.
    pub refused_not_allowed: u64,
    /// Peers closed because every place was taken.
    pub refused_full: u64,
}

/// A listening socket that hands allowed peers to places.
#[derive(Debug)]
pub struct TcpServer {
    _private: (),
}

impl TcpServer {
    /// Binds and starts accepting.
    pub fn bind(config: ServerConfig) -> Result<Self, ServerError> {
        let _ = config;
        Err(ServerError::NoAllowlist)
    }

    /// The address bound.
    pub fn local_addr(&self) -> SocketAddr {
        SocketAddr::from(([0, 0, 0, 0], 0))
    }

    /// One endpoint for each place (as many as the limit).
    pub fn places(&self) -> Vec<ServerEndpoint> {
        Vec::new()
    }

    /// The counters.
    pub fn stats(&self) -> ServerStats {
        ServerStats::default()
    }

    /// Closes the socket and ends the acceptor.
    pub fn stop(self) {}
}

/// One place of a server: an [`Endpoint`] that waits for an allowed peer.
#[derive(Debug)]
pub struct ServerEndpoint {
    _private: (),
}

/// What is read from an accepted peer. There is no way to write to it.
#[derive(Debug)]
pub struct Accepted {
    stream: TcpStream,
}

impl Read for Accepted {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.stream.read(buffer)
    }
}

impl Endpoint for ServerEndpoint {
    type Reader = Accepted;

    fn open(&mut self, baud: Option<u32>) -> io::Result<Accepted> {
        let _ = baud;
        Err(io::ErrorKind::Unsupported.into())
    }

    fn kind(&self) -> Kind {
        Kind::Stream
    }
}

#[cfg(test)]
mod tests;
