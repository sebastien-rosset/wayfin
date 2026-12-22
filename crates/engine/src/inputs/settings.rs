//! The connection arguments of the engine: `name=kind:address` (SPEC-0051).

use std::path::PathBuf;

use transport::tcp::server::Allowlist;

/// How the speed of a serial port is chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Baud {
    /// This speed.
    Fixed(u32),
    /// Detected.
    Auto,
}

/// Where a connection's bytes come from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    /// `tcp:host:port`.
    Tcp(String),
    /// `udp:address:port`.
    Udp(String),
    /// `serial:path@speed`.
    Serial(String, Baud),
    /// `log:path`.
    Log(PathBuf),
    /// `listen:port/allowlist`.
    Listen(u16, Allowlist),
}

/// One connection of the settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Connection {
    /// Its name, unique.
    pub name: String,
    /// Its kind and address.
    pub kind: Kind,
}

/// Why the arguments were refused: a message that names the argument.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsError(pub String);

/// Reads every argument, or refuses them all.
pub fn parse(_arguments: &[String]) -> Result<Vec<Connection>, SettingsError> {
    Err(SettingsError("not implemented".to_owned()))
}

#[cfg(test)]
mod tests;
