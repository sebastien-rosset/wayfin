//! The reconnect, back-off and silence policy of one connection (SPEC-0020 criteria 19 to 23).

use std::time::Duration;

/// The numbers of the policy (SPEC-0020, Decision 6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LinkPolicy {
    /// The first delay after a failure.
    pub initial_backoff: Duration,
    /// The longest delay.
    pub max_backoff: Duration,
    /// A connection this long up resets the back-off when it is lost.
    pub stable_after: Duration,
    /// An open connection with no data for this long is closed; `None` never closes.
    pub silence_timeout: Option<Duration>,
    /// How far the jitter may move a delay, in percent of the delay.
    pub jitter_percent: u8,
}

impl Default for LinkPolicy {
    fn default() -> Self {
        Self {
            initial_backoff: Duration::from_secs(1),
            max_backoff: Duration::from_secs(30),
            stable_after: Duration::from_secs(10),
            silence_timeout: Some(Duration::from_secs(10)),
            jitter_percent: 20,
        }
    }
}

/// What the caller should do now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Open the connection, then call `opened` or `open_failed`.
    Open,
    /// Nothing to do until something happens.
    Idle,
    /// Nothing to do until this time.
    WaitUntil(Duration),
    /// Close the connection, then call `lost`.
    Close,
}

/// Where the connection is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    /// Closed; open again at `retry_at`.
    Down { retry_at: Duration },
    /// The caller is opening it.
    Opening,
    /// Open since `since`, with the last bytes at `last_data`.
    Up {
        since: Duration,
        last_data: Duration,
    },
    /// The caller was told to close it and has not yet said that it did.
    Closing { since: Duration },
}

/// One connection's state.
///
/// The caller does what [`Link::poll`] says and reports what happened with `opened`, `open_failed`,
/// `data` and `lost`. Events that do not fit the state (data before an open, say) are ignored.
#[derive(Debug, Clone)]
pub struct Link {
    policy: LinkPolicy,
    state: State,
    /// Failures since the last stable connection; the next delay is the initial one doubled this often.
    failures: u32,
}

impl Link {
    /// A link that has never been opened.
    pub fn new(policy: LinkPolicy) -> Self {
        Self {
            policy,
            state: State::Down {
                retry_at: Duration::ZERO,
            },
            failures: 0,
        }
    }

    /// What to do at time `now`.
    pub fn poll(&mut self, now: Duration) -> Action {
        match self.state {
            State::Down { retry_at } if now >= retry_at => {
                self.state = State::Opening;
                Action::Open
            }
            State::Down { retry_at } => Action::WaitUntil(retry_at),
            State::Opening | State::Closing { .. } => Action::Idle,
            State::Up { since, last_data } => match self.policy.silence_timeout {
                None => Action::Idle,
                Some(timeout) => {
                    let deadline = last_data.saturating_add(timeout);
                    if now >= deadline {
                        self.state = State::Closing { since };
                        Action::Close
                    } else {
                        Action::WaitUntil(deadline)
                    }
                }
            },
        }
    }

    /// The open succeeded.
    pub fn opened(&mut self, now: Duration) {
        if self.state == State::Opening {
            self.state = State::Up {
                since: now,
                last_data: now,
            };
        }
    }

    /// There was nothing to open yet (a server with no peer): not a failure, so no back-off and no
    /// count; the next `poll` says `Open` again at once (SPEC-0030, criterion 13).
    pub fn not_ready(&mut self) {
        if self.state == State::Opening {
            self.state = State::Down {
                retry_at: Duration::ZERO,
            };
        }
    }

    /// The open failed.
    pub fn open_failed(&mut self, now: Duration, jitter: u32) {
        if self.state == State::Opening {
            self.back_off(now, jitter);
        }
    }

    /// Bytes arrived.
    pub fn data(&mut self, now: Duration) {
        if let State::Up { last_data, .. } = &mut self.state {
            *last_data = (*last_data).max(now);
        }
    }

    /// The connection ended (the peer closed it, a read failed, or the caller closed it after `Close`).
    pub fn lost(&mut self, now: Duration, jitter: u32) {
        match self.state {
            State::Up { since, .. } | State::Closing { since } => {
                if now.saturating_sub(since) >= self.policy.stable_after {
                    self.failures = 0;
                }
                self.back_off(now, jitter);
            }
            State::Opening => self.back_off(now, jitter),
            State::Down { .. } => {}
        }
    }

    /// Schedules the next open one delay from `now`.
    fn back_off(&mut self, now: Duration, jitter: u32) {
        let policy = &self.policy;
        let mut nominal = policy.initial_backoff.min(policy.max_backoff);
        for _ in 0..self.failures.min(64) {
            nominal = nominal.saturating_mul(2).min(policy.max_backoff);
        }
        self.failures = self.failures.saturating_add(1);
        // Jitter in whole percent, from `jitter` alone: -p to +p.
        let percent = u128::from(policy.jitter_percent.min(100));
        let offset = u128::from(jitter) % (2 * percent + 1);
        let scaled = nominal.as_nanos() * (100 - percent + offset) / 100;
        let seconds = u64::try_from(scaled / 1_000_000_000).unwrap_or(u64::MAX);
        let delay = Duration::new(seconds, (scaled % 1_000_000_000) as u32).min(policy.max_backoff);
        self.state = State::Down {
            retry_at: now.saturating_add(delay),
        };
    }
}

#[cfg(test)]
mod tests;
