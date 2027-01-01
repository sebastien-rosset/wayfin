//! A server of a script: each thing sent gets the next answer.

use std::collections::VecDeque;
use std::io::{self, Read, Write};

#[derive(Debug)]
pub(crate) struct Script {
    answers: VecDeque<Vec<u8>>,
    ready: Vec<u8>,
    pub sent: Vec<u8>,
}

impl Script {
    /// `greeting` is said at once, and each of `answers` after one more write.
    pub fn new(greeting: &str, answers: &[&str]) -> Self {
        Self {
            answers: answers.iter().map(|a| a.as_bytes().to_vec()).collect(),
            ready: greeting.as_bytes().to_vec(),
            sent: Vec::new(),
        }
    }

    pub fn sent(&self) -> &str {
        std::str::from_utf8(&self.sent).unwrap_or("not UTF-8")
    }
}

impl Read for Script {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        let length = into.len().min(self.ready.len());
        into[..length].copy_from_slice(&self.ready[..length]);
        self.ready.drain(..length);
        Ok(length)
    }
}

impl Write for Script {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.sent.extend_from_slice(bytes);
        if let Some(answer) = self.answers.pop_front() {
            self.ready.extend_from_slice(&answer);
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
