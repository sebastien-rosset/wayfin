//! A serial port endpoint (SPEC-0021 criteria 6 to 8).

use std::io::{self, Write};

use serialport::{ClearBuffer, DataBits, FlowControl, Parity, StopBits};

use crate::connection::{Endpoint, Kind, READ_TIMEOUT};

/// The speed a port is opened at when the caller gives none: the standard one (SPEC-0020, Decision 5).
const DEFAULT_BAUD: u32 = 4800;

/// The paths of the serial ports of this computer, sorted (SPEC-0090). Empty when it has none, or
/// no list of them.
pub fn ports() -> Vec<String> {
    // `serialport` panics where Linux has no list, as in some containers.
    if cfg!(target_os = "linux") && !std::path::Path::new("/sys/class/tty").is_dir() {
        return Vec::new();
    }
    let mut paths: Vec<String> = serialport::available_ports()
        .unwrap_or_default()
        .into_iter()
        .map(|port| port.port_name)
        .collect();
    paths.sort();
    paths.dedup();
    paths
}

/// The most that may wait in the port's own buffer: one of each sentence, about a second at 4800
/// baud (SPEC-0144, criterion 12). A port that does not drain must not send it later.
const MAX_BACKLOG: usize = 512;

/// Whether `len` more bytes may be given to a port that still holds `waiting`.
fn has_room(waiting: usize, len: usize) -> bool {
    waiting.saturating_add(len) <= MAX_BACKLOG
}

/// A port as a writer that refuses to build up a backlog.
struct SerialWriter(Box<dyn serialport::SerialPort>);

impl Write for SerialWriter {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        // A driver that cannot say what it holds is written to all the same.
        let waiting = self.0.bytes_to_write().unwrap_or(0) as usize;
        if !has_room(waiting, bytes.len()) {
            return Err(io::ErrorKind::WouldBlock.into());
        }
        self.0.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}

/// Opens the serial port at `path` (`/dev/ttyUSB0`, `COM3`): 8 data bits, no parity, one stop bit.
#[derive(Debug, Clone)]
pub struct Serial {
    path: String,
}

impl Serial {
    /// An endpoint for `path`.
    pub fn new(path: impl Into<String>) -> Self {
        Self { path: path.into() }
    }
}

impl Endpoint for Serial {
    type Reader = Box<dyn serialport::SerialPort>;

    fn open(&mut self, baud: Option<u32>) -> io::Result<Self::Reader> {
        serialport::new(&self.path, baud.unwrap_or(DEFAULT_BAUD))
            .data_bits(DataBits::Eight)
            .parity(Parity::None)
            .stop_bits(StopBits::One)
            .flow_control(FlowControl::None)
            .timeout(READ_TIMEOUT)
            .open()
            .map_err(io::Error::from)
    }

    fn set_baud(&mut self, reader: &mut Self::Reader, baud: u32) -> io::Result<()> {
        reader.set_baud_rate(baud).map_err(io::Error::from)?;
        // What is waiting was read at the old speed, and would count against the new one. A driver
        // that cannot drop it still works: detection only takes one window longer.
        let _ = reader.clear(ClearBuffer::Input);
        Ok(())
    }

    /// The port writes with the same time limit as it reads.
    fn writer(&self, reader: &Self::Reader) -> io::Result<Option<Box<dyn Write + Send>>> {
        let port = reader.try_clone().map_err(io::Error::from)?;
        Ok(Some(Box::new(SerialWriter(port))))
    }

    fn kind(&self) -> Kind {
        Kind::Stream
    }
}

#[cfg(test)]
mod tests;
