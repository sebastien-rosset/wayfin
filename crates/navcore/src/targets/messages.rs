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
pub(crate) struct Messages;
