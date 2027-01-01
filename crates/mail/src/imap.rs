//! Reading a mailbox by IMAP4rev1 (RFC 3501). The mailbox is opened with `EXAMINE` and read with
//! `BODY.PEEK`, so that nothing in it is changed, not even whether a message was read.

use std::io::{Read, Write};

use crate::{Error, Wire, plain, text};

#[cfg(test)]
mod tests;

/// The most lines of one answer.
const MOST_LINES: usize = 10_000;
/// The most text around the literals of one line.
const MOST_SAID: usize = 64 * 1024;
/// Refusals that say the server cannot just now, not that the password is wrong.
const PASSING: [&str; 4] = ["[UNAVAILABLE]", "[INUSE]", "[LIMIT]", "[SERVERBUG]"];

/// What a mailbox says when it is opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mailbox {
    /// Changes when the server gives its messages other numbers.
    pub validity: u32,
    /// The number the next message gets, or more.
    pub next: u32,
}

/// One line of an answer, with the literals in it set apart.
#[derive(Debug, Default)]
struct Line {
    said: String,
    literals: Vec<Vec<u8>>,
}

/// A conversation with an IMAP server.
#[derive(Debug)]
pub struct Imap<S> {
    wire: Wire<S>,
    commands: u32,
}

impl<S: Read + Write> Imap<S> {
    /// Reads the server's greeting.
    ///
    /// # Errors
    ///
    /// When it does not greet as it should.
    pub fn new(stream: S) -> Result<Self, Error> {
        let mut imap = Self::resume(stream);
        let greeting = imap.wire.line()?;
        if greeting.starts_with(b"* OK") {
            Ok(imap)
        } else {
            Err(Error::Refused(text(&greeting)))
        }
    }

    /// Goes on over the stream that [`Imap::starttls`] gave back, now secured.
    pub fn resume(stream: S) -> Self {
        Self {
            wire: Wire::new(stream),
            commands: 0,
        }
    }

    /// A line with its literals, `{N}` at the end of one saying that N bytes follow.
    fn line(&mut self, most: usize) -> Result<Line, Error> {
        let mut line = Line::default();
        let mut taken = 0_usize;
        loop {
            let part = self.wire.line()?;
            let part = String::from_utf8_lossy(&part);
            let literal = part
                .strip_suffix('}')
                .and_then(|rest| rest.rsplit_once('{'))
                .and_then(|(before, length)| Some((before, length.parse::<usize>().ok()?)));
            let Some((before, length)) = literal else {
                line.said.push_str(&part);
                return Ok(line);
            };
            // The length is the server's word: it may be any number.
            taken = taken.saturating_add(length.max(1));
            if taken > most || line.said.len() > MOST_SAID {
                return Err(Error::TooLarge);
            }
            line.said.push_str(before);
            line.said.push_str("{}");
            line.literals.push(self.wire.exactly(length)?);
        }
    }

    /// Reads up to the answer that ends the command `tag`, and gives the untagged lines before it.
    fn answer(&mut self, tag: &str, most: usize) -> Result<Vec<Line>, Error> {
        let mut lines = Vec::new();
        let mut taken = 0;
        for _ in 0..MOST_LINES {
            let line = self.line(most)?;
            if let Some(done) = line.said.strip_prefix(tag) {
                let done = done.trim_start();
                if done
                    .get(..2)
                    .is_some_and(|ok| ok.eq_ignore_ascii_case("OK"))
                {
                    return Ok(lines);
                }
                return Err(Error::Refused(text(done.as_bytes())));
            }
            taken += line.said.len() + line.literals.iter().map(Vec::len).sum::<usize>();
            if taken > most.saturating_add(MOST_LINES * 100) {
                return Err(Error::TooLarge);
            }
            lines.push(line);
        }
        Err(Error::TooLarge)
    }

    fn tag(&mut self) -> String {
        self.commands += 1;
        format!("a{}", self.commands)
    }

    fn command(&mut self, command: &str, most: usize) -> Result<Vec<Line>, Error> {
        let tag = self.tag();
        self.wire.send(format!("{tag} {command}\r\n").as_bytes())?;
        self.answer(&tag, most)
    }

    /// Asks for TLS and gives the stream back for it.
    ///
    /// # Errors
    ///
    /// When the server refuses, or sends more before the TLS.
    pub fn starttls(mut self) -> Result<S, Error> {
        self.command("STARTTLS", 0)?;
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
        let tag = self.tag();
        let mut command = format!("{tag} LOGIN").into_bytes();
        for word in [user, password] {
            if word.is_ascii() {
                let escaped = word.replace('\\', "\\\\").replace('"', "\\\"");
                command.extend_from_slice(format!(" \"{escaped}\"").as_bytes());
            } else {
                // A literal: its length, then, once the server says so, its bytes.
                command.extend_from_slice(format!(" {{{}}}\r\n", word.len()).as_bytes());
                self.wire.send(&command)?;
                command.clear();
                let go_on = self.wire.line()?;
                if !go_on.starts_with(b"+") {
                    return Err(Error::SignIn(text(&go_on)));
                }
                command.extend_from_slice(word.as_bytes());
            }
        }
        command.extend_from_slice(b"\r\n");
        self.wire.send(&command)?;
        match self.answer(&tag, 0) {
            Err(Error::Refused(said)) if !PASSING.iter().any(|code| said.contains(code)) => {
                Err(Error::SignIn(said))
            }
            done => done.map(drop),
        }
    }

    /// Opens the inbox to read only.
    ///
    /// # Errors
    ///
    /// When it cannot be opened, or does not say its numbers.
    pub fn examine_inbox(&mut self) -> Result<Mailbox, Error> {
        let lines = self.command("EXAMINE INBOX", 0)?;
        let code = |name: &str| {
            lines.iter().find_map(|line| {
                let (_, after) = line.said.split_once(name)?;
                let digits: String = after
                    .trim_start()
                    .chars()
                    .take_while(char::is_ascii_digit)
                    .collect();
                digits.parse().ok()
            })
        };
        Ok(Mailbox {
            validity: code("[UIDVALIDITY ").ok_or(Error::Protocol("no UIDVALIDITY"))?,
            next: code("[UIDNEXT ").ok_or(Error::Protocol("no UIDNEXT"))?,
        })
    }

    /// The numbers, from `first` on, of the messages whose sender holds `from`.
    ///
    /// # Errors
    ///
    /// When the server cannot search.
    pub fn search_from(&mut self, from: &str, first: u32) -> Result<Vec<u32>, Error> {
        let from = crate::smtp::address(from)?;
        let first = first.max(1);
        let lines = self.command(&format!("UID SEARCH UID {first}:* FROM \"{from}\""), 0)?;
        let mut found: Vec<u32> = lines
            .iter()
            .filter_map(|line| line.said.strip_prefix("* SEARCH"))
            .flat_map(str::split_whitespace)
            .filter_map(|number| number.parse().ok())
            // `n:*` takes in the last message whatever its number.
            .filter(|&number| number >= first)
            .collect();
        found.sort_unstable();
        Ok(found)
    }

    fn fetch(&mut self, uid: u32, what: &str, most: usize) -> Result<Vec<u8>, Error> {
        let lines = self.command(&format!("UID FETCH {uid} ({what})"), most)?;
        lines
            .into_iter()
            .filter(|line| line.said.contains(" FETCH "))
            .find_map(|line| line.literals.into_iter().next())
            .ok_or(Error::Protocol("a message that was not sent"))
    }

    /// The sender, subject and date of a message.
    ///
    /// # Errors
    ///
    /// When there is none.
    pub fn header(&mut self, uid: u32, most: usize) -> Result<Vec<u8>, Error> {
        self.fetch(uid, "BODY.PEEK[HEADER.FIELDS (FROM SUBJECT DATE)]", most)
    }

    /// A whole message.
    ///
    /// # Errors
    ///
    /// When there is none, or it is over `most` bytes.
    pub fn retrieve(&mut self, uid: u32, most: usize) -> Result<Vec<u8>, Error> {
        self.fetch(uid, "BODY.PEEK[]", most)
    }

    /// Ends the conversation.
    pub fn logout(mut self) {
        let _ = self.command("LOGOUT", 0);
    }
}
