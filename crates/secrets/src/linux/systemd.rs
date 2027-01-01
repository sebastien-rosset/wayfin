//! systemd's credential service (`io.systemd.Credentials`, systemd 256 and newer).

use std::path::PathBuf;

use crate::{Holder, Store};

#[derive(Debug)]
pub(crate) struct Systemd {
    socket: PathBuf,
}

impl Systemd {
    pub(crate) fn at(socket: PathBuf) -> Self {
        Self { socket }
    }
}

/// What the answer to `Encrypt` holds.
pub(crate) fn encrypted(_reply: &[u8]) -> Result<(Holder, String), String> {
    Err(String::new())
}

impl Store for Systemd {
    fn holds(&self, _holder: Holder) -> bool {
        false
    }

    fn put(&self, _name: &str, _secret: &[u8]) -> Result<(Holder, String), String> {
        Err(self.socket.display().to_string())
    }

    fn get(&self, _: &str, _: Holder, _: &str) -> Result<Vec<u8>, String> {
        Err(String::new())
    }

    fn remove(&self, _: &str, _: Holder, _: &str) -> Result<(), String> {
        Ok(())
    }
}
