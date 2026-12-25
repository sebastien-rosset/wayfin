//! A UDP listener endpoint (SPEC-0021 criterion 5), which joins a multicast group (SPEC-0090).

use std::io::{self, Read};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, UdpSocket};

use crate::connection::{Endpoint, Kind, READ_TIMEOUT};

/// Binds to `address` (`host:port`) and reads datagrams. A multicast address is a group to join.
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
pub struct UdpReader {
    socket: UdpSocket,
    /// Who sent the last datagram.
    sender: Option<IpAddr>,
}

impl Read for UdpReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let (read, from) = self.socket.recv_from(buf)?;
        self.sender = Some(from.ip().to_canonical());
        Ok(read)
    }
}

impl Endpoint for Udp {
    type Reader = UdpReader;

    fn open(&mut self, baud: Option<u32>) -> io::Result<UdpReader> {
        let _ = baud;
        let socket = match multicast(&self.address) {
            Some(group) => join(group)?,
            None => UdpSocket::bind(&self.address)?,
        };
        socket.set_read_timeout(Some(READ_TIMEOUT))?;
        Ok(UdpReader {
            socket,
            sender: None,
        })
    }

    fn kind(&self) -> Kind {
        Kind::Datagram
    }

    fn sender(&self, reader: &UdpReader) -> Option<IpAddr> {
        reader.sender
    }
}

/// The group, when `address` is a multicast address and a port.
fn multicast(address: &str) -> Option<SocketAddr> {
    address
        .parse::<SocketAddr>()
        .ok()
        .filter(|address| address.ip().is_multicast())
}

/// A socket on the port of `group` that has joined it, on the interface the system picks.
fn join(group: SocketAddr) -> io::Result<UdpSocket> {
    // Bound to the group itself, the socket hears nothing else sent to the port. Windows cannot
    // bind to a group.
    let bind = |any: SocketAddr| if cfg!(windows) { any } else { group };
    match group {
        SocketAddr::V4(v4) => {
            let socket = UdpSocket::bind(bind((Ipv4Addr::UNSPECIFIED, group.port()).into()))?;
            socket.join_multicast_v4(v4.ip(), &Ipv4Addr::UNSPECIFIED)?;
            Ok(socket)
        }
        SocketAddr::V6(v6) => {
            let socket = UdpSocket::bind(bind((Ipv6Addr::UNSPECIFIED, group.port()).into()))?;
            socket.join_multicast_v6(v6.ip(), v6.scope_id())?;
            Ok(socket)
        }
    }
}

#[cfg(test)]
mod tests;
