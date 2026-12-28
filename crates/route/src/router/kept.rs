//! What was built of the areas last solved (SPEC-0199, criterion 14; ADR-0020). Only an area that
//! is exactly one of an earlier solve is taken: a wider index would hold other triangles, and the
//! answer would depend on what was solved before.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::sync::Arc;

use engine_api::Area;

use super::water::Built;
use crate::check::Revision;

/// The most triangles that are kept: about 100 MB of the 500 MB of `goals/budgets.toml`, and more
/// than any one of the areas of up to 25 NM measured on San Francisco Bay.
const MOST_TRIANGLES: usize = 200_000;

#[derive(Debug)]
struct Entry {
    area: Area,
    revision: Revision,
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
        Self::holding(MOST_TRIANGLES)
    }
}

impl Kept {
    /// Keeps no more than this many triangles.
    #[must_use]
    pub fn holding(most: usize) -> Self {
        Self {
            most,
            held: RefCell::default(),
        }
    }

    /// What was built of the area, if the source is as it was then. What was built of a source
    /// that has changed since is let go.
    pub(super) fn get(&self, area: &Area, revision: Revision) -> Option<Arc<Built>> {
        let mut held = self.held.borrow_mut();
        held.retain(|entry| entry.revision == revision);
        let at = held.iter().position(|entry| entry.area == *area)?;
        let entry = held.remove(at)?;
        let built = Arc::clone(&entry.built);
        held.push_back(entry);
        Some(built)
    }

    pub(super) fn put(&self, area: Area, revision: Revision, built: Arc<Built>) {
        if built.triangles() > self.most {
            return;
        }
        let mut held = self.held.borrow_mut();
        held.push_back(Entry {
            area,
            revision,
            built,
        });
        let mut total: usize = held.iter().map(|entry| entry.built.triangles()).sum();
        while total > self.most {
            let Some(gone) = held.pop_front() else {
                break;
            };
            total -= gone.built.triangles();
        }
    }
}
