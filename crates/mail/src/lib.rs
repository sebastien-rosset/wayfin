//! SMTP, IMAP and POP3 over a stream the caller opens, and the messages they carry (ADR-0055,
//! SPEC-0287). It opens no socket and knows no TLS: to change to TLS, the caller takes the stream
//! back after `starttls`, wraps it and resumes.

use std::fmt;
use std::io::{self, Read, Write};

pub mod imap;
pub mod message;
pub mod pop3;
pub mod smtp;
#[cfg(test)]
mod testing;

/// The longest line of a server that is read: an answer to a search names many messages on one.
const MOST_LINE: usize = 1 << 20;

/// Why a conversation with a server failed.
#[derive(Debug)]
pub enum Error {
    /// The connection failed.
    Io(io::Error),
    /// The server ended the conversation.
    Closed,
    /// What came is not what the protocol says.
    Protocol(&'static str),
    /// The server would not sign in; what it said.
    SignIn(String),
    /// The server would not do what was asked; what it said.
    Refused(String),
    /// A message or a line is larger than is taken.
    TooLarge,
    /// Something to be sent cannot be: an address or a name with a line break, say.
    Unsendable(&'static str),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "the connection failed: {error}"),
            Self::Closed => f.write_str("the server ended the connection"),
            Self::Protocol(what) => write!(f, "the server did not answer as it should: {what}"),
            Self::SignIn(said) => write!(f, "the sign-in was refused: {said}"),
            Self::Refused(said) => write!(f, "the server refused: {said}"),
            Self::TooLarge => f.write_str("it is larger than is taken"),
            Self::Unsendable(what) => write!(f, "{what} cannot be sent"),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

/// The lines of a server, read through a buffer of their own so that the stream can be handed back.
#[derive(Debug)]
struct Wire<S> {
    stream: S,
    buffered: Vec<u8>,
}

impl<S: Read + Write> Wire<S> {
    fn new(stream: S) -> Self {
        Self {
            stream,
            buffered: Vec::new(),
        }
    }

    fn fill(&mut self) -> Result<(), Error> {
        let mut more = [0; 4096];
        let read = self.stream.read(&mut more)?;
        if read == 0 {
            return Err(Error::Closed);
        }
        self.buffered.extend_from_slice(&more[..read]);
        Ok(())
    }

    /// The next line, without its end.
    fn line(&mut self) -> Result<Vec<u8>, Error> {
        let mut searched = 0;
        // Each pass reads at least a byte, so the passes are counted too: nothing here can spin.
        for _ in 0..=MOST_LINE {
            if let Some(at) = self.buffered[searched..].iter().position(|&b| b == b'\n') {
                let mut line: Vec<u8> = self.buffered.drain(..=searched + at).collect();
                line.pop();
                if line.last() == Some(&b'\r') {
                    line.pop();
                }
                return Ok(line);
            }
            if self.buffered.len() > MOST_LINE {
                break;
            }
            searched = self.buffered.len();
            self.fill()?;
        }
        Err(Error::TooLarge)
    }

    /// Exactly `length` bytes.
    fn exactly(&mut self, length: usize) -> Result<Vec<u8>, Error> {
        for _ in 0..=length {
            if self.buffered.len() >= length {
                return Ok(self.buffered.drain(..length).collect());
            }
            self.fill()?;
        }
        Err(Error::Closed)
    }

    fn send(&mut self, bytes: &[u8]) -> Result<(), Error> {
        self.stream.write_all(bytes)?;
        Ok(self.stream.flush()?)
    }

    /// The stream, to be wrapped in TLS. Anything already read past the answer was sent without
    /// it, by whoever could write to the connection, and must not be taken as said inside it.
    fn into_stream(self) -> Result<S, Error> {
        if self.buffered.is_empty() {
            Ok(self.stream)
        } else {
            Err(Error::Protocol(
                "more was sent before the connection was secured",
            ))
        }
    }
}

/// Text that can be put in a command line.
fn plain<'a>(text: &'a str, what: &'static str) -> Result<&'a str, Error> {
    if text.chars().any(char::is_control) {
        return Err(Error::Unsendable(what));
    }
    Ok(text)
}

fn text(line: &[u8]) -> String {
    String::from_utf8_lossy(line).chars().take(300).collect()
}

/// RFC 4648, for sign-ins and subjects that are not ASCII.
fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let mut three = [0; 3];
        three[..chunk.len()].copy_from_slice(chunk);
        let all = u32::from_be_bytes([0, three[0], three[1], three[2]]);
        for at in 0..4 {
            if at <= chunk.len() {
                out.push(char::from(ALPHABET[(all >> (18 - 6 * at) & 63) as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{Error, MOST_LINE, Wire, base64};
    use crate::testing::Script;

    /// SPEC-0287, criterion 8: a line of a server is read up to its limit, and what was said to
    /// follow is read whole.
    #[test]
    fn a_line_is_read_up_to_its_limit() {
        let line = |length| {
            let said = format!("ab\r\n{}\r\n", "x".repeat(length));
            let mut script = Script::new(&said, &[]);
            let mut wire = Wire::new(&mut script);
            wire.line().unwrap();
            wire.line().map(|line| line.len())
        };
        // Read in pieces, so the limit is looked at between them.
        assert_eq!(line(MOST_LINE - 100).unwrap(), MOST_LINE - 100);
        assert!(matches!(line(2 * MOST_LINE), Err(Error::TooLarge)));

        let mut script = Script::new(&"x".repeat(MOST_LINE), &[]);
        let mut wire = Wire::new(&mut script);
        // With no end in sight at exactly the limit, more is still awaited.
        assert!(matches!(wire.line(), Err(Error::Closed)));

        let mut script = Script::new(&"y".repeat(5_000), &[]);
        assert_eq!(Wire::new(&mut script).exactly(5_000).unwrap().len(), 5_000);
    }

    #[test]
    fn base64_is_as_rfc_4648_says() {
        for (bytes, written) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="),
            ("\0user\0pass", "AHVzZXIAcGFzcw=="),
        ] {
            assert_eq!(base64(bytes.as_bytes()), written);
        }
    }
}
