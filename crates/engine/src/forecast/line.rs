//! The requests of a download: a failure that can pass is tried again, and the caller is heard
//! between them (SPEC-0254).

use std::time::Duration;

use crate::download::{self, Failed};

/// How long before the second and the third try, in pauses.
const WAITS: [u32; 2] = [2, 8];

pub(crate) struct Line<'a> {
    agent: ureq::Agent,
    pause: Duration,
    /// Answers done and to come, as the caller is told.
    pub done: usize,
    pub total: usize,
    progress: &'a mut dyn FnMut(usize, usize) -> bool,
    pub stopped: bool,
    /// Whether the answer in hand has had a request.
    begun: bool,
    /// The bytes of the answer in hand that have come.
    pub received: u64,
}

impl<'a> Line<'a> {
    pub fn new(
        agent: ureq::Agent,
        pause: Duration,
        total: usize,
        progress: &'a mut dyn FnMut(usize, usize) -> bool,
    ) -> Self {
        Self {
            agent,
            pause,
            done: 0,
            total,
            progress,
            stopped: false,
            begun: false,
            received: 0,
        }
    }

    /// Tells the caller how far it is, and hears whether to go on.
    pub fn told(&mut self, answered: usize) {
        self.done += answered;
        // The last answer leaves nothing to stop.
        let more = self.done < self.total || self.total == 0;
        if !(self.progress)(self.done, self.total) && more {
            self.stopped = true;
        }
    }

    /// What is asked next is for another answer.
    pub fn answer_begins(&mut self) {
        self.begun = false;
        self.received = 0;
    }

    /// As [`download::get`].
    pub fn get(&mut self, address: &str, most: u64) -> Result<Vec<u8>, Failed> {
        self.ask(|agent| download::get(agent, address, most))
    }

    /// As [`download::get_range`].
    pub fn get_range(
        &mut self,
        address: &str,
        offset: u64,
        length: u64,
    ) -> Result<Vec<u8>, Failed> {
        self.ask(|agent| download::get_range(agent, address, offset, length))
    }

    /// As [`download::get_start`].
    pub fn get_start(&mut self, address: &str, offset: u64, most: u64) -> Result<Vec<u8>, Failed> {
        self.ask(|agent| download::get_start(agent, address, offset, most))
    }

    /// A large file, as [`download::get_while`]: the caller is heard while it comes, at most
    /// once for each part.
    pub fn get_large(
        &mut self,
        address: &str,
        most: u64,
        within: Duration,
    ) -> Result<Vec<u8>, Failed> {
        let (done, total) = (self.done, self.total);
        let progress = &mut self.progress;
        let mut stopped = false;
        let answer = download::get_while(&self.agent, address, most, within, &mut || {
            stopped = !progress(done, total);
            !stopped
        });
        self.stopped |= stopped;
        answer
    }

    fn ask(
        &mut self,
        request: impl Fn(&ureq::Agent) -> Result<Vec<u8>, Failed>,
    ) -> Result<Vec<u8>, Failed> {
        if self.begun {
            self.hear()?;
        }
        self.begun = true;
        let mut waits = WAITS.into_iter();
        loop {
            match request(&self.agent) {
                Err(why) if why.may_pass() => {
                    let Some(wait) = waits.next() else {
                        return Err(why);
                    };
                    // Heard before the wait, so that a stop is not waited out, and after it.
                    self.hear()?;
                    pause(self.pause * wait);
                    self.hear()?;
                }
                answer => {
                    if let Ok(bytes) = &answer {
                        self.received += bytes.len() as u64;
                    }
                    return answer;
                }
            }
        }
    }

    fn hear(&mut self) -> Result<(), Failed> {
        self.told(0);
        if self.stopped {
            Err(Failed::Stopped)
        } else {
            Ok(())
        }
    }
}

// The requests are spaced out, as the servers ask of their clients.
#[allow(clippy::disallowed_methods)]
pub(crate) fn pause(length: Duration) {
    std::thread::sleep(length);
}
