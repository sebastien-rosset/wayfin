//! Reading a mailbox by POP3 (RFC 1939), with `STLS` (RFC 2595). Nothing is deleted unless
//! [`Pop3::delete`] is called, and then only when [`Pop3::quit`] ends the conversation.

use std::io::{Read, Write};

use crate::{Error, Wire, plain, text};

#[cfg(test)]
mod tests;

/// The most messages a mailbox is listed with.
const MOST_MESSAGES: usize = 100_000;
/// The most that is read past a limit, to keep the conversation in step.
const MOST_PASSED_OVER: usize = 64 << 20;
/// Refusals that say the server cannot just now, not that the password is wrong (RFC 2449, 3206).
const PASSING: [&str; 3] = ["[IN-USE]", "[SYS/TEMP]", "[LOGIN-DELAY]"];

/// A message of a mailbox: its number in this conversation, and its lasting name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    /// The number in this conversation.
    pub number: u32,
    /// The name it keeps from one conversation to the next.
    pub uid: String,
}

/// A conversation with a POP3 server.
#[derive(Debug)]
pub struct Pop3<S> {
    wire: Wire<S>,
}

impl<S: Read + Write> Pop3<S> {
    /// Reads the server's greeting.
    ///
    /// # Errors
    ///
    /// When it does not greet as it should.
    pub fn new(stream: S) -> Result<Self, Error> {
        let mut pop = Self::resume(stream);
        pop.status()?;
        Ok(pop)
    }

    /// Goes on over the stream that [`Pop3::starttls`] gave back, now secured.
    pub fn resume(stream: S) -> Self {
        Self {
            wire: Wire::new(stream),
        }
    }

    fn status(&mut self) -> Result<(), Error> {
        let line = self.wire.line()?;
        if line.starts_with(b"+OK") {
            Ok(())
        } else if line.starts_with(b"-ERR") {
            Err(Error::Refused(text(&line)))
        } else {
            Err(Error::Protocol("neither +OK nor -ERR"))
        }
    }

    fn command(&mut self, command: &str) -> Result<(), Error> {
        self.wire.send(format!("{command}\r\n").as_bytes())?;
        self.status()
    }

    /// The lines of an answer of several, with their line ends, up to `most` bytes.
    fn lines(&mut self, most: usize) -> Result<Vec<u8>, Error> {
        let mut all = Vec::new();
        let mut taken = 0_usize;
        loop {
            let line = self.wire.line()?;
            if line == b"." {
                return if taken > most {
                    Err(Error::TooLarge)
                } else {
                    Ok(all)
                };
            }
            let line = line.strip_prefix(b".").unwrap_or(&line);
            taken = taken.saturating_add(line.len() + 2);
            if taken > most {
                // Read to its end, so that the next command gets its own answer.
                if taken > most.saturating_add(MOST_PASSED_OVER) {
                    return Err(Error::TooLarge);
                }
                continue;
            }
            all.extend_from_slice(line);
            all.extend_from_slice(b"\r\n");
        }
    }

    /// Asks for TLS and gives the stream back for it.
    ///
    /// # Errors
    ///
    /// When the server refuses, or sends more before the TLS.
    pub fn starttls(mut self) -> Result<S, Error> {
        self.command("STLS")?;
        self.wire.into_stream()
    }

    /// Signs in. Only call this on a stream that no one else can read.
    ///
    /// # Errors
    ///
    /// When the server refuses the name or the password.
    pub fn sign_in(&mut self, user: &str, password: &str) -> Result<(), Error> {
        let user = plain(user, "the name")?;
        let password = plain(password, "the password")?;
        let done = self
            .command(&format!("USER {user}"))
            .and_then(|()| self.command(&format!("PASS {password}")));
        done.map_err(|error| match error {
            Error::Refused(said) if !PASSING.iter().any(|code| said.contains(code)) => {
                Error::SignIn(said)
            }
            other => other,
        })
    }

    /// Every message, the oldest first.
    ///
    /// # Errors
    ///
    /// When the server cannot list them.
    pub fn list(&mut self) -> Result<Vec<Listed>, Error> {
        self.command("UIDL")?;
        let all = self.lines(MOST_MESSAGES * 80)?;
        let bad = || Error::Protocol("a list that cannot be read");
        String::from_utf8_lossy(&all)
            .lines()
            .map(|line| {
                let (number, uid) = line.split_once(' ').ok_or_else(bad)?;
                Ok(Listed {
                    number: number.parse().map_err(|_| bad())?,
                    uid: uid.trim().to_owned(),
                })
            })
            .collect()
    }

    /// The header of a message.
    ///
    /// # Errors
    ///
    /// When there is none, or it is over `most` bytes.
    pub fn header(&mut self, number: u32, most: usize) -> Result<Vec<u8>, Error> {
        self.command(&format!("TOP {number} 0"))?;
        self.lines(most)
    }

    /// A whole message.
    ///
    /// # Errors
    ///
    /// When there is none, or it is over `most` bytes.
    pub fn retrieve(&mut self, number: u32, most: usize) -> Result<Vec<u8>, Error> {
        self.command(&format!("RETR {number}"))?;
        self.lines(most)
    }

    /// Marks a message to be removed when the conversation ends well.
    ///
    /// # Errors
    ///
    /// When the server refuses.
    pub fn delete(&mut self, number: u32) -> Result<(), Error> {
        self.command(&format!("DELE {number}"))
    }

    /// Ends the conversation, which removes what was marked.
    ///
    /// # Errors
    ///
    /// When the server could not remove it.
    pub fn quit(mut self) -> Result<(), Error> {
        self.command("QUIT")
    }
}
