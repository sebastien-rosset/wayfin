//! The connection arguments of the engine: `name=kind:address` (SPEC-0051).

use std::collections::HashSet;
use std::path::PathBuf;
use std::str::FromStr;
use std::time::Duration;

use ingest::n2k::stream::GatewayFormat;
use navcore::targets::DistressBeacon;
use transport::tcp::server::{Allowlist, DEFAULT_LIMIT, parse_allowlist};

/// The longest delay a connection can be said to have, in seconds (SPEC-0074).
const MAX_LATE: u64 = 600;

/// The longest name of a connection.
const MAX_NAME: usize = 32;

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
    /// The gateway whose NMEA 2000 lines it carries; `None` for NMEA 0183.
    pub format: Option<GatewayFormat>,
    /// How late its data is known to be (SPEC-0074); zero for most.
    pub late: Duration,
}

/// Why the arguments were refused: a message that names the argument.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsError(pub String);

impl Connection {
    /// The names this connection takes: one, or one for each place of a server.
    pub fn names(&self) -> Vec<String> {
        match self.kind {
            Kind::Listen(..) => (1..=DEFAULT_LIMIT)
                .map(|place| format!("{}-{place}", self.name))
                .collect(),
            _ => vec![self.name.clone()],
        }
    }
}

/// Takes `--own-mmsi=` out of the arguments (SPEC-0076): the number, and the connection arguments.
pub fn own_mmsi(arguments: &[String]) -> Result<(Option<u32>, Vec<String>), SettingsError> {
    let mut mmsi = None;
    let mut rest = Vec::new();
    for argument in arguments {
        let Some(text) = argument.strip_prefix("--own-mmsi=") else {
            rest.push(argument.clone());
            continue;
        };
        let refuse = |why: &str| SettingsError(format!("{why}: {argument}"));
        let number = parse_mmsi(text).ok_or_else(|| refuse("not the MMSI of a vessel"))?;
        if mmsi.replace(number).is_some() {
            return Err(refuse("the own MMSI is given twice"));
        }
    }
    Ok((mmsi, rest))
}

/// Nine digits, not all zero, and not of a distress beacon.
fn parse_mmsi(text: &str) -> Option<u32> {
    if text.len() != 9 || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let number = text.parse().ok()?;
    (number != 0 && DistressBeacon::of(number).is_none()).then_some(number)
}

/// Reads every argument, or refuses them all.
pub fn parse(arguments: &[String]) -> Result<Vec<Connection>, SettingsError> {
    let mut connections: Vec<Connection> = Vec::new();
    let mut taken = HashSet::new();
    for argument in arguments {
        let refuse = |why: &str| SettingsError(format!("{why}: {argument}"));
        let connection = parse_one(argument).map_err(refuse)?;
        // The name itself too, so that a server's name is used once like any other.
        let mut names = connection.names();
        if !names.contains(&connection.name) {
            names.push(connection.name.clone());
        }
        for name in names {
            if !taken.insert(name.clone()) {
                return Err(refuse(&format!("the name {name} is used twice")));
            }
        }
        let after_a_late_one = connections.last().is_some_and(|c| !c.late.is_zero());
        if connection.late.is_zero() && after_a_late_one {
            return Err(refuse("late connections are named last"));
        }
        let after_a_late_one = connections.last().is_some_and(|c| !c.late.is_zero());
        if connection.late.is_zero() && after_a_late_one {
            return Err(refuse("late connections are named last"));
        }
        connections.push(connection);
    }
    Ok(connections)
}

fn parse_one(argument: &str) -> Result<Connection, &'static str> {
    let (name, rest) = argument
        .split_once('=')
        .ok_or("expected name=kind:address")?;
    let good = |b: u8| b.is_ascii_alphanumeric() || b == b'-' || b == b'_';
    if !(1..=MAX_NAME).contains(&name.len()) || !name.bytes().all(good) {
        return Err("a name is 1 to 32 ASCII letters, digits, - or _");
    }
    let (kind, address) = rest.split_once(':').ok_or("expected name=kind:address")?;
    let (kind, format, late) = options(kind)?;
    let kind = match kind {
        "tcp" => Kind::Tcp(host_and_port(address)?),
        "udp" => Kind::Udp(host_and_port(address)?),
        "serial" => serial(address)?,
        "log" => log(address)?,
        "listen" => listen(address)?,
        _ => return Err("the kind is tcp, udp, serial, log or listen"),
    };
    if format.is_some() && matches!(kind, Kind::Serial(_, Baud::Auto)) {
        return Err("a gateway on a serial port needs a fixed speed");
    }
    Ok(Connection {
        name: name.to_owned(),
        kind,
        format,
        late,
    })
}

/// The kind and what is said after it, each at most once: the format of a gateway and how late the
/// connection is.
fn options(text: &str) -> Result<(&str, Option<GatewayFormat>, Duration), &'static str> {
    let mut parts = text.split('+');
    let kind = parts.next().unwrap_or_default();
    let (mut format, mut late) = (None, None);
    for part in parts {
        if let Some(seconds) = part.strip_prefix("late=") {
            let seconds = number::<u64>(seconds)
                .filter(|seconds| (1..=MAX_LATE).contains(seconds))
                .ok_or("late is 1 to 600 seconds")?;
            if late.replace(Duration::from_secs(seconds)).is_some() {
                return Err("late is said once");
            }
        } else if format.replace(gateway(part)?).is_some() {
            return Err("a connection has one format");
        }
    }
    Ok((kind, format, late.unwrap_or_default()))
}

fn gateway(format: &str) -> Result<GatewayFormat, &'static str> {
    match format {
        "ydraw" => Ok(GatewayFormat::YachtDevicesRaw),
        "actisense" => Ok(GatewayFormat::ActisenseAscii),
        "ikonvert" => Ok(GatewayFormat::Ikonvert),
        _ => Err("the format is ydraw, actisense or ikonvert"),
    }
}

fn log(path: &str) -> Result<Kind, &'static str> {
    if path.is_empty() {
        return Err("a log needs a path");
    }
    Ok(Kind::Log(PathBuf::from(path)))
}

/// A number of digits only: no sign, no spaces.
fn number<T: FromStr>(text: &str) -> Option<T> {
    text.bytes()
        .all(|b| b.is_ascii_digit())
        .then(|| text.parse().ok())
        .flatten()
}

fn host_and_port(address: &str) -> Result<String, &'static str> {
    match address.rsplit_once(':') {
        Some((host, port)) if !host.is_empty() && number::<u16>(port).is_some_and(|p| p > 0) => {
            Ok(address.to_owned())
        }
        _ => Err("expected host:port"),
    }
}

fn serial(address: &str) -> Result<Kind, &'static str> {
    const WHY: &str = "expected path@speed or path@auto";
    let (path, speed) = address.rsplit_once('@').ok_or(WHY)?;
    if path.is_empty() {
        return Err(WHY);
    }
    let baud = match speed {
        "auto" => Baud::Auto,
        _ => match number::<u32>(speed) {
            Some(speed) if speed > 0 => Baud::Fixed(speed),
            _ => return Err(WHY),
        },
    };
    Ok(Kind::Serial(path.to_owned(), baud))
}

fn listen(address: &str) -> Result<Kind, &'static str> {
    const WHY: &str = "expected port/allowlist";
    let (port, allowlist) = address.split_once('/').ok_or(WHY)?;
    let port = number::<u16>(port).filter(|&port| port > 0).ok_or(WHY)?;
    let allowlist = parse_allowlist(allowlist).map_err(|_| "the allowlist is not valid")?;
    if allowlist.is_empty() {
        return Err("a server needs an allowlist");
    }
    Ok(Kind::Listen(port, allowlist))
}

#[cfg(test)]
mod tests;
