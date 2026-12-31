//! A Linux CAN interface as an endpoint (SPEC-0117, ADR-0034): each NMEA 2000 frame becomes a
//! `candump` log line, so that it is read as a `candump` input is. What is sent is frames that the
//! output guard allowed (SPEC-0251), from a socket of their own, so that the reading socket is given
//! them back once they are sent.
//!
//! What turns frames into lines is the same everywhere; the socket is built on Linux only.

use std::collections::VecDeque;
use std::io::{self, Read, Write};
use std::sync::Arc;
use std::time::Duration;

use ingest::n2k::candump::{MAX_INTERFACE_LEN, write_line};
use ingest::n2k::{CanId, Frame};
use ingest::output::{Frames, Outgoing};

use crate::connection::{Endpoint, Kind};

/// The time since 1970 that a line is stamped with. The engine gives its own date (SPEC-0153).
pub type Clock = Arc<dyn Fn() -> Duration + Send + Sync>;

/// Where frames come from: the socket, or a test.
pub trait Source: Send + 'static {
    /// The next frame; `None` for one that is not NMEA 2000.
    ///
    /// # Errors
    ///
    /// `WouldBlock` or `TimedOut` when none has come within the read timeout; anything else loses
    /// the connection.
    fn frame(&mut self) -> io::Result<Option<Frame>>;
}

/// The frames of one interface as bytes: a log line for each.
pub struct Lines<S> {
    clock: Clock,
    interface: String,
    source: S,
    /// What of the last line has not been read.
    pending: VecDeque<u8>,
}

impl<S: Source> Lines<S> {
    /// The lines of the frames of `source`, named after `interface`.
    pub fn new(interface: impl Into<String>, source: S, clock: Clock) -> Self {
        Self {
            clock,
            interface: interface.into(),
            source,
            pending: VecDeque::new(),
        }
    }
}

impl<S: Source> Read for Lines<S> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.pending.is_empty() {
            let line = self
                .source
                .frame()?
                .and_then(|frame| write_line((self.clock)(), &self.interface, &frame));
            // One frame a read, so that a bus of other frames does not keep a stop waiting.
            let Some(line) = line else {
                return Err(io::ErrorKind::Interrupted.into());
            };
            self.pending.extend(line.bytes());
            self.pending.push_back(b'\n');
        }
        let n = buf.len().min(self.pending.len());
        for (slot, byte) in buf.iter_mut().zip(self.pending.drain(..n)) {
            *slot = byte;
        }
        Ok(n)
    }
}

/// Where frames are written to: the socket, or a test.
pub trait Sink: Send + 'static {
    /// Puts one frame in the interface's queue.
    ///
    /// # Errors
    ///
    /// `WouldBlock`, or the kernel's "no buffer space", when the queue has no room for it now.
    fn send(&mut self, frame: &Frame) -> io::Result<()>;
}

/// The bytes that stand for one frame between the queue and the socket: the identifier, the length
/// and eight bytes of data.
const RECORD: usize = 13;

/// The kernel's "no buffer space available": the interface's transmit queue is full.
const ENOBUFS: i32 = 105;

/// How long a full queue is left before the frame is written again: longer than a frame takes at
/// 250 kbit/s.
const QUEUE_WAIT: Duration = Duration::from_millis(1);

/// The frames that the guard allowed, as the bytes that [`Writer`] takes.
fn records(frames: &Frames) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(frames.frames().len() * RECORD);
    for frame in frames.frames() {
        let mut record = [0u8; RECORD];
        let data = frame.data();
        record[..4].copy_from_slice(&frame.id().raw().to_be_bytes());
        // A frame has at most eight bytes.
        record[4] = data.len() as u8;
        record[5..5 + data.len()].copy_from_slice(data);
        bytes.extend_from_slice(&record);
    }
    bytes
}

/// The records of what a CAN interface takes.
fn encode(outgoing: &Outgoing) -> Option<Vec<u8>> {
    match outgoing {
        Outgoing::Frames(frames) => Some(records(frames)),
        _ => None,
    }
}

/// The frame that starts `bytes`, if they start with one.
fn record(bytes: &[u8]) -> Option<Frame> {
    let record: &[u8; RECORD] = bytes.first_chunk()?;
    let id = CanId::new(u32::from_be_bytes(*record.first_chunk()?))?;
    Frame::new(id, record[5..].get(..usize::from(record[4]))?)
}

/// Puts the frames of [`records`] on a sink.
struct Writer<S>(S);

impl<S: Sink> Write for Writer<S> {
    /// Sends one frame. `Interrupted` says that there was no room for it, so that the caller tries
    /// again for as long as a write may take.
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let frame = record(bytes).ok_or(io::ErrorKind::InvalidInput)?;
        match self.0.send(&frame) {
            Ok(()) => Ok(RECORD),
            Err(error)
                if error.kind() == io::ErrorKind::WouldBlock
                    || error.raw_os_error() == Some(ENOBUFS) =>
            {
                std::thread::sleep(QUEUE_WAIT);
                Err(io::ErrorKind::Interrupted.into())
            }
            Err(error) => Err(error),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// The CAN interface of this name.
#[derive(Clone)]
pub struct SocketCan {
    interface: String,
    clock: Clock,
}

impl SocketCan {
    /// An endpoint for `interface`, such as `can0`.
    pub fn new(interface: impl Into<String>, clock: Clock) -> Self {
        Self {
            clock,
            interface: interface.into(),
        }
    }

    /// Whether the kernel can have an interface of this name, and a log line can hold it.
    fn check_name(&self) -> io::Result<()> {
        let name = &self.interface;
        let good = (1..=MAX_INTERFACE_LEN).contains(&name.len())
            && !name.contains(|c: char| c.is_whitespace() || c.is_control());
        if good {
            Ok(())
        } else {
            Err(io::ErrorKind::InvalidInput.into())
        }
    }
}

#[cfg(target_os = "linux")]
mod kernel {
    use std::io;

    use ingest::n2k::{CanId, Frame};
    use socketcan::{CanFrame, CanSocket, EmbeddedFrame, ExtendedId, Id, Socket, SocketOptions};

    use super::{Sink, Source};
    use crate::connection::{READ_TIMEOUT, WRITE_TIMEOUT};

    /// A raw CAN socket, which by default passes data and remote frames and no error frames.
    #[derive(Debug)]
    pub struct Bus(CanSocket);

    impl Bus {
        pub fn open(interface: &str) -> io::Result<Self> {
            let socket = CanSocket::open(interface)?;
            socket.set_read_timeout(READ_TIMEOUT)?;
            Ok(Self(socket))
        }
    }

    /// The socket that frames are written to; it receives nothing.
    #[derive(Debug)]
    pub struct Out(CanSocket);

    impl Out {
        pub fn open(interface: &str) -> io::Result<Self> {
            let socket = CanSocket::open(interface)?;
            socket.set_filter_drop_all()?;
            socket.set_write_timeout(WRITE_TIMEOUT)?;
            Ok(Self(socket))
        }
    }

    impl Sink for Out {
        fn send(&mut self, frame: &Frame) -> io::Result<()> {
            let id = ExtendedId::new(frame.id().raw()).ok_or(io::ErrorKind::InvalidInput)?;
            let frame = CanFrame::new(id, frame.data()).ok_or(io::ErrorKind::InvalidInput)?;
            self.0.write_frame(&frame)
        }
    }

    impl Source for Bus {
        fn frame(&mut self) -> io::Result<Option<Frame>> {
            let CanFrame::Data(frame) = self.0.read_frame()? else {
                return Ok(None);
            };
            let Id::Extended(id) = frame.id() else {
                return Ok(None);
            };
            Ok(CanId::new(id.as_raw()).and_then(|id| Frame::new(id, frame.data())))
        }
    }
}

#[cfg(not(target_os = "linux"))]
mod kernel {
    use std::io;

    use ingest::n2k::Frame;

    use super::{Sink, Source};

    /// There is no SocketCAN here; this cannot be opened.
    #[derive(Debug)]
    pub enum Out {}

    impl Out {
        pub fn open(_interface: &str) -> io::Result<Self> {
            Err(io::ErrorKind::Unsupported.into())
        }
    }

    impl Sink for Out {
        fn send(&mut self, _frame: &Frame) -> io::Result<()> {
            match *self {}
        }
    }

    /// There is no SocketCAN here; this cannot be opened.
    #[derive(Debug)]
    pub enum Bus {}

    impl Bus {
        pub fn open(_interface: &str) -> io::Result<Self> {
            Err(io::ErrorKind::Unsupported.into())
        }
    }

    impl Source for Bus {
        fn frame(&mut self) -> io::Result<Option<Frame>> {
            match *self {}
        }
    }
}

impl Endpoint for SocketCan {
    type Reader = Lines<kernel::Bus>;

    fn open(&mut self, baud: Option<u32>) -> io::Result<Self::Reader> {
        let _ = baud;
        self.check_name()?;
        let bus = kernel::Bus::open(&self.interface)?;
        Ok(Lines::new(
            self.interface.clone(),
            bus,
            Arc::clone(&self.clock),
        ))
    }

    fn writer(&self, _reader: &Self::Reader) -> io::Result<Option<Box<dyn Write + Send>>> {
        let out = kernel::Out::open(&self.interface)?;
        Ok(Some(Box::new(Writer(out))))
    }

    /// Frames only: the bytes of anything else would be read as frames that nothing allowed.
    fn encode(&self, outgoing: &Outgoing) -> Option<Vec<u8>> {
        encode(outgoing)
    }

    fn kind(&self) -> Kind {
        Kind::Stream
    }
}

#[cfg(test)]
mod tests;
