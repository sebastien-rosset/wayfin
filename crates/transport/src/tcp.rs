//! A TCP client endpoint (SPEC-0021 criteria 1 to 4).

use std::io::{self, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

use socket2::SockRef;

use crate::connection::{Endpoint, Kind, READ_TIMEOUT, WRITE_TIMEOUT};

pub mod server;

/// How long a connect may take before it counts as failed (SPEC-0021, Decision 5).
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);

/// The send buffer asked for: the system gives its smallest, about 4.5 KiB on Linux (SPEC-0146).
const SEND_BUFFER: usize = 1024;

/// How long sent data may go unacknowledged before the system drops the connection (SPEC-0146).
#[cfg(target_os = "linux")]
const UNACKNOWLEDGED: Duration = Duration::from_secs(3);

/// Sets a connection up so that what it cannot deliver soon is lost, not delivered late: an autopilot
/// must never get an old course after a link comes back (SPEC-0146, ADR-0036).
fn never_late(stream: &TcpStream) -> io::Result<()> {
    let socket = SockRef::from(stream);
    socket.set_send_buffer_size(SEND_BUFFER)?;
    #[cfg(target_os = "linux")]
    socket.set_tcp_user_timeout(Some(UNACKNOWLEDGED))?;
    Ok(())
}

/// The writing half. From the first write on, a close discards what has not left and resets the
/// connection; one that was only read is closed in an orderly way.
struct TcpWriter {
    stream: TcpStream,
    written: bool,
}

impl TcpWriter {
    fn boxed(stream: &TcpStream) -> io::Result<Box<dyn Write + Send>> {
        Ok(Box::new(Self {
            stream: stream.try_clone()?,
            written: false,
        }))
    }
}

impl Write for TcpWriter {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if !self.written {
            // Before the bytes: they must never be in a socket that would deliver them after a close.
            SockRef::from(&self.stream).set_linger(Some(Duration::ZERO))?;
            self.written = true;
        }
        self.stream.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.stream.flush()
    }
}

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
                    never_late(&stream)?;
                    return Ok(stream);
                }
                Err(error) => last = error,
            }
        }
        Err(last)
    }

    fn writer(&self, reader: &TcpStream) -> io::Result<Option<Box<dyn Write + Send>>> {
        TcpWriter::boxed(reader).map(Some)
    }

    fn kind(&self) -> Kind {
        Kind::Stream
    }
}

#[cfg(test)]
mod tests;
