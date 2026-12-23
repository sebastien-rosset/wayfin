//! The safety messages that AIS stations sent (SPEC-0079).

use std::sync::Arc;
use std::time::Duration;

use crate::store::{Monotonic, SourceId};

/// Most messages the store holds.
pub const MAX_MESSAGES: usize = 100;
/// How long a message is kept after it was last heard.
pub const KEPT_MESSAGES_FOR: Duration = Duration::from_secs(24 * 60 * 60);

/// A safety message as a source tells it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SafetyText {
    /// The station it is for; `None` for a broadcast.
    pub to: Option<u32>,
    /// The text.
    pub text: Arc<str>,
}

/// A safety message as it is held.
#[derive(Debug, Clone, PartialEq)]
pub struct SafetyMessage {
    /// The sender.
    pub from: u32,
    /// The station it is for; `None` for a broadcast.
    pub to: Option<u32>,
    /// The text.
    pub text: Arc<str>,
    /// The source that heard it last.
    pub source: SourceId,
    /// When it was first heard.
    pub first_heard: Monotonic,
    /// When it was last heard.
    pub last_heard: Monotonic,
}

/// Every message, as the writer of the store keeps them.
#[derive(Debug, Default)]
pub(crate) struct Messages {
    /// In the order they were last heard, oldest first.
    held: Vec<SafetyMessage>,
    /// The last list that was published, until something changes.
    published: Option<Arc<[SafetyMessage]>>,
}

impl Messages {
    /// Takes a message that `from` sent.
    pub(crate) fn apply(&mut self, at: Monotonic, from: u32, source: &SourceId, said: SafetyText) {
        let known = self.held.iter().position(|message| {
            message.from == from && message.to == said.to && message.text == said.text
        });
        let message = match known {
            Some(index) => {
                let mut message = self.held.remove(index);
                message.first_heard = message.first_heard.min(at);
                if at >= message.last_heard {
                    message.last_heard = at;
                    message.source = source.clone();
                }
                message
            }
            None => SafetyMessage {
                from,
                to: said.to,
                text: said.text,
                source: source.clone(),
                first_heard: at,
                last_heard: at,
            },
        };
        let place = self
            .held
            .partition_point(|held| held.last_heard <= message.last_heard);
        self.held.insert(place, message);
        if self.held.len() > MAX_MESSAGES {
            self.held.remove(0);
        }
        self.published = None;
    }

    /// Drops what has not been heard for too long. Returns whether anything is to be published.
    pub(crate) fn tick(&mut self, now: Monotonic) -> bool {
        let old = self
            .held
            .partition_point(|message| now.since(message.last_heard) > KEPT_MESSAGES_FOR);
        if old > 0 {
            self.held.drain(..old);
            self.published = None;
        }
        self.published.is_none() && (old > 0 || !self.held.is_empty())
    }

    /// The list for a snapshot: the same one until something changes.
    pub(crate) fn list(&mut self) -> Arc<[SafetyMessage]> {
        Arc::clone(
            self.published
                .get_or_insert_with(|| self.held.as_slice().into()),
        )
    }
}
