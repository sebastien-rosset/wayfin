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

/// One connection's state.
#[derive(Debug, Clone)]
pub struct Link {
    policy: LinkPolicy,
}

impl Link {
    /// A link that has never been opened.
    pub fn new(policy: LinkPolicy) -> Self {
        Self { policy }
    }

    /// What to do at time `now`.
    pub fn poll(&mut self, now: Duration) -> Action {
        let _ = now;
        Action::Idle
    }

    /// The open succeeded.
    pub fn opened(&mut self, now: Duration) {
        let _ = (now, self.policy);
    }

    /// The open failed.
    pub fn open_failed(&mut self, now: Duration, jitter: u32) {
        let _ = (now, jitter);
    }

    /// Bytes arrived.
    pub fn data(&mut self, now: Duration) {
        let _ = now;
    }

    /// The connection ended (the peer closed it, a read failed, or the caller closed it after `Close`).
    pub fn lost(&mut self, now: Duration, jitter: u32) {
        let _ = (now, jitter);
    }
}

#[cfg(test)]
mod tests;
