//! What was built of the areas last solved (SPEC-0199, criterion 14; ADR-0020). Only an area that
//! is exactly one of an earlier solve is taken: a wider index would hold other triangles, and the
//! answer would depend on what was solved before.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::sync::Arc;

use engine_api::Area;

use super::water::Built;
use crate::check::Revision;

/// The most memory that is kept, of the 500 MB of `goals/budgets.toml`: one or two passage areas of
/// up to 25 NM on San Francisco Bay, which took 50 to 80 MB each.
const MOST_BYTES: usize = 150_000_000;

#[derive(Debug)]
struct Entry {
    area: Area,
    revision: Revision,
    /// Whether what the traffic rules use was built.
    traffic: bool,
    built: Arc<Built>,
}

/// The routing indexes of the areas last solved, the longest unused first.
#[derive(Debug)]
pub struct Kept {
    most: usize,
    held: RefCell<VecDeque<Entry>>,
}

impl Default for Kept {
    fn default() -> Self {
        Self::holding(MOST_BYTES)
    }
}

impl Kept {
    /// Keeps no more than about this many bytes.
    #[must_use]
    pub fn holding(most: usize) -> Self {
        Self {
            most,
            held: RefCell::default(),
        }
    }

    /// About how many bytes are kept.
    #[must_use]
    pub fn bytes(&self) -> usize {
        self.held.borrow().iter().map(|e| e.built.bytes()).sum()
    }

    /// What was built of the area, if the source is as it was then. What was built of a source
    /// that has changed since is let go.
    pub(super) fn get(&self, area: &Area, revision: Revision, traffic: bool) -> Option<Arc<Built>> {
        let mut held = self.held.borrow_mut();
        held.retain(|entry| entry.revision == revision);
        let at = held
            .iter()
            .position(|entry| entry.area == *area && entry.traffic == traffic)?;
        let entry = held.remove(at)?;
        let built = Arc::clone(&entry.built);
        held.push_back(entry);
        Some(built)
    }

    pub(super) fn put(&self, area: Area, revision: Revision, traffic: bool, built: Arc<Built>) {
        if built.bytes() > self.most {
            return;
        }
        let mut held = self.held.borrow_mut();
        held.push_back(Entry {
            area,
            revision,
            traffic,
            built,
        });
        let mut total: usize = held.iter().map(|entry| entry.built.bytes()).sum();
        while total > self.most {
            let Some(gone) = held.pop_front() else {
                break;
            };
            total -= gone.built.bytes();
        }
    }
}
