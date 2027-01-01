//! Sending a message (RFC 5321), with `STARTTLS` (RFC 3207) and `AUTH PLAIN` (RFC 4954).

use std::io::{Read, Write};

use crate::{Error, Wire, base64, plain, text};

#[cfg(test)]
mod tests;

/// The most lines of one reply.
const MOST_LINES: usize = 100;

/// A conversation with a server that sends mail.
#[derive(Debug)]
pub struct Smtp<S> {
    wire: Wire<S>,
}

impl<S: Read + Write> Smtp<S> {
    /// Reads the server's greeting.
    ///
    /// # Errors
    ///
    /// When it does not greet as it should.
    pub fn new(stream: S) -> Result<Self, Error> {
        let mut smtp = Self::resume(stream);
        smtp.expect(220)?;
        Ok(smtp)
    }

    /// Goes on over the stream that [`Smtp::starttls`] gave back, now secured.
    pub fn resume(stream: S) -> Self {
        Self {
            wire: Wire::new(stream),
        }
    }

    /// The code and the lines of a reply.
    fn reply(&mut self) -> Result<(u16, String), Error> {
        let mut said = String::new();
        for _ in 0..MOST_LINES {
            let line = self.wire.line()?;
            let code = line
                .get(..3)
                .and_then(|code| std::str::from_utf8(code).ok()?.parse().ok())
                .ok_or(Error::Protocol("a reply without a code"))?;
            if !said.is_empty() {
                said.push(' ');
            }
            said.push_str(&text(line.get(4..).unwrap_or_default()));
            if line.get(3) != Some(&b'-') {
                return Ok((code, said));
            }
        }
        Err(Error::TooLarge)
    }

    fn expect(&mut self, class: u16) -> Result<String, Error> {
        let (code, said) = self.reply()?;
        if code == class || (class == 250 && code == 251) {
            Ok(said)
        } else {
            Err(Error::Refused(format!("{code} {said}")))
        }
    }

    fn command(&mut self, command: &str, expected: u16) -> Result<String, Error> {
        self.wire.send(format!("{command}\r\n").as_bytes())?;
        self.expect(expected)
    }

    /// Says who is calling.
    ///
    /// # Errors
    ///
    /// When the server refuses.
    pub fn hello(&mut self, name: &str) -> Result<(), Error> {
        let name = plain(name, "the name")?;
        self.command(&format!("EHLO {name}"), 250).map(drop)
    }

    /// Asks for TLS and gives the stream back for it.
    ///
    /// # Errors
    ///
    /// When the server refuses, or sends more before the TLS.
    pub fn starttls(mut self) -> Result<S, Error> {
        self.command("STARTTLS", 220)?;
        self.wire.into_stream()
    }

    /// Signs in. Only call this on a stream that no one else can read.
    ///
    /// # Errors
    ///
    /// When the server refuses the name or the password.
    pub fn sign_in(&mut self, user: &str, password: &str) -> Result<(), Error> {
        let both = base64(format!("\0{user}\0{password}").as_bytes());
        match self.command(&format!("AUTH PLAIN {both}"), 235) {
            // A code of 4 says to try later; only one of 5 says the password will not do.
            Err(Error::Refused(said)) if said.starts_with('5') => Err(Error::SignIn(said)),
            done => done.map(drop),
        }
    }

    /// Sends a whole message, as [`crate::message::compose`] writes it.
    ///
    /// # Errors
    ///
    /// When an address is not one, or the server refuses.
    pub fn send(&mut self, from: &str, to: &str, message: &[u8]) -> Result<(), Error> {
        let (from, to) = (address(from)?, address(to)?);
        self.command(&format!("MAIL FROM:<{from}>"), 250)?;
        self.command(&format!("RCPT TO:<{to}>"), 250)?;
        self.command("DATA", 354)?;
        let mut data = Vec::with_capacity(message.len() + 64);
        let lines = message.strip_suffix(b"\n").unwrap_or(message);
        // A carriage return or a line feed alone ends a line for some servers, so both do here.
        let split = lines.split(|&byte| byte == b'\n').flat_map(|line| {
            let line = line.strip_suffix(b"\r").unwrap_or(line);
            line.split(|&byte| byte == b'\r')
        });
        for line in split {
            // A line of one dot ends the message, so one that starts with a dot gets another.
            if line.starts_with(b".") {
                data.push(b'.');
            }
            data.extend_from_slice(line);
            data.extend_from_slice(b"\r\n");
        }
        data.extend_from_slice(b".\r\n");
        self.wire.send(&data)?;
        self.expect(250).map(drop)
    }

    /// Ends the conversation. What is sent is sent whatever the server answers.
    pub fn quit(mut self) {
        let _ = self.command("QUIT", 221);
    }
}

/// An address that can stand between angle brackets.
pub(crate) fn address(text: &str) -> Result<&str, Error> {
    let text = plain(text, "the address")?;
    let good = text.len() <= 254
        && !text.contains(|c: char| c.is_whitespace() || "<>,;".contains(c))
        && text
            .split_once('@')
            .is_some_and(|(local, domain)| !local.is_empty() && !domain.is_empty());
    if good {
        Ok(text)
    } else {
        Err(Error::Unsendable("the address"))
    }
}
