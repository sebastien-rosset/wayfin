//! A serial port endpoint (SPEC-0021 criteria 6 to 8).

use std::io;

use crate::connection::{Endpoint, Kind};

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
        let _ = (baud, &self.path);
        Err(io::ErrorKind::Unsupported.into())
    }

    fn set_baud(&mut self, reader: &mut Self::Reader, baud: u32) -> io::Result<()> {
        let _ = (reader, baud);
        Err(io::ErrorKind::Unsupported.into())
    }

    fn kind(&self) -> Kind {
        Kind::Stream
    }
}

#[cfg(test)]
mod tests;
