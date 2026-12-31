//! The history of the alerts (SPEC-0214): every transition, kept across restarts.

use crate::{Alert, AlertId, Change};

/// The most transitions that are kept; older ones go.
pub const KEPT_ALERT_HISTORY: usize = 100_000;

/// The most transitions in one page.
pub const MAX_ALERT_HISTORY_PAGE: usize = 1000;

/// Which transitions to read. Every filter that is given applies.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AlertHistoryRequest {
    /// The earliest time, in milliseconds since 1970.
    pub from: Option<i64>,
    /// The latest time, in milliseconds since 1970.
    pub to: Option<i64>,
    /// Only alerts of this kind.
    pub kind: Option<String>,
    /// Only this alert.
    pub id: Option<AlertId>,
    /// Only those before the one with this number: [`AlertHistoryPage::next`] of the page before.
    pub before: Option<u64>,
    /// At most this many; `None` or more than [`MAX_ALERT_HISTORY_PAGE`] is that many.
    pub limit: Option<usize>,
}

/// One transition as it was kept.
#[derive(Debug, Clone, PartialEq)]
pub struct AlertRecord {
    /// Larger for every transition that was kept, also across restarts.
    pub number: u64,
    /// The wall clock time of it, in milliseconds since 1970.
    pub time: i64,
    /// What happened.
    pub change: Change,
    /// The alert after it. Who acknowledged or silenced it is in it.
    pub alert: Alert,
}

/// A page of the history, newest first.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AlertHistoryPage {
    /// The transitions.
    pub records: Vec<AlertRecord>,
    /// What to ask for the next page with; `None` when there is no more.
    pub next: Option<u64>,
}

/// Why the history cannot be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AlertHistoryError {
    /// The file is there and cannot be read, or is of another schema version.
    Unreadable(String),
    /// The database failed.
    Failed(String),
}

impl std::fmt::Display for AlertHistoryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unreadable(why) | Self::Failed(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for AlertHistoryError {}

/// Reads the history of the alerts.
pub trait AlertHistory {
    /// The transitions that the request asks for, newest first.
    ///
    /// # Errors
    ///
    /// Why they cannot be read.
    fn alert_history(
        &self,
        request: &AlertHistoryRequest,
    ) -> Result<AlertHistoryPage, AlertHistoryError>;
}
