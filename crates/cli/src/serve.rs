//! The options of the Signal K server (SPEC-0165).

use std::ffi::{OsStr, OsString};
use std::net::SocketAddr;

use signalk::{Network, Options, RelayKind};

/// Where to serve Signal K and how.
#[derive(Debug)]
pub struct Serve {
    pub address: SocketAddr,
    pub options: Options,
}

/// The options as they are given, one by one.
#[derive(Debug, Default)]
pub struct Given {
    address: Option<SocketAddr>,
    options: Options,
    /// Whether any option besides the address was given.
    more: bool,
}

impl Given {
    /// Takes `name`, with its value from `rest`; `false` when it is no option of the server.
    ///
    /// # Errors
    ///
    /// Its value is missing or is none.
    pub fn take(
        &mut self,
        name: &OsStr,
        rest: &mut impl Iterator<Item = OsString>,
    ) -> Result<bool, String> {
        let mut value = |name: &str| {
            rest.next()
                .and_then(|value| value.into_string().ok())
                .ok_or_else(|| format!("{name} needs a value"))
        };
        match name.to_str() {
            Some("--signalk") => {
                let text = value("--signalk")?;
                let address = text
                    .parse()
                    .map_err(|_| format!("--signalk needs ADDRESS:PORT, not {text}"))?;
                self.address = Some(address);
                return Ok(true);
            }
            Some("--signalk-allow") => {
                let text = value("--signalk-allow")?;
                let network = Network::parse(&text)
                    .ok_or_else(|| format!("--signalk-allow needs a CIDR block, not {text}"))?;
                self.options.allow.push(network);
            }
            Some("--signalk-relay") => {
                for name in value("--signalk-relay")?.split(',') {
                    let kind = RelayKind::parse(name)
                        .ok_or_else(|| format!("--signalk-relay knows no kind {name}"))?;
                    self.options.relay.insert(kind);
                }
            }
            Some("--signalk-course") => self.options.course = true,
            _ => return Ok(false),
        }
        self.more = true;
        Ok(true)
    }

    /// What was asked for, `None` when nothing was.
    ///
    /// # Errors
    ///
    /// The options do not go together.
    pub fn serve(self) -> Result<Option<Serve>, String> {
        let Some(address) = self.address else {
            return if self.more {
                Err("the other --signalk options need --signalk ADDRESS:PORT".to_owned())
            } else {
                Ok(None)
            };
        };
        if !address.ip().is_loopback() && self.options.allow.is_empty() {
            return Err(format!(
                "--signalk {address} can be reached from the network: say who may with \
                 --signalk-allow CIDR"
            ));
        }
        Ok(Some(Serve {
            address,
            options: self.options,
        }))
    }
}
