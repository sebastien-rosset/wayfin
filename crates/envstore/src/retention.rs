//! Which forecast datasets may be removed (SPEC-0340).

use engine_api::{DatasetId, DatasetSummary};

/// The datasets to remove at `now`, in milliseconds since 1970.
#[must_use]
pub fn outdated(datasets: &[DatasetSummary], now: i64) -> Vec<DatasetId> {
    let _ = (datasets, now);
    Vec::new()
}

#[cfg(test)]
mod tests;
