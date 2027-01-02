//! Which forecast datasets may be removed (SPEC-0340).

use engine_api::{Area, DatasetId, DatasetSummary, Source};

/// How long after its last valid time a run with a later one is kept, in milliseconds.
const PAST: i64 = 48 * 3_600_000;

/// How many later runs that cover a run replace it: one is kept beside the newest, to compare.
const REPLACED_BY: usize = 2;

/// What a grid's edge can be off by, in degrees.
const EDGE: f64 = 1e-6;

/// The datasets to remove at `now`, in milliseconds since 1970.
#[must_use]
pub fn outdated(datasets: &[DatasetSummary], now: i64) -> Vec<DatasetId> {
    datasets
        .iter()
        .filter(|old| {
            let mut later = datasets
                .iter()
                .filter(|new| {
                    same_series(&old.source, &new.source) && new.source.run() > old.source.run()
                })
                .peekable();
            if later.peek().is_none() {
                return false;
            }
            old.last < now.saturating_sub(PAST)
                || later.filter(|new| covers(new, old)).count() >= REPLACED_BY
        })
        .map(|old| old.id)
        .collect()
}

fn same_series(a: &Source, b: &Source) -> bool {
    match (a, b) {
        (Source::Model(a), Source::Model(b)) => {
            (a.centre, a.process, a.member) == (b.centre, b.process, b.member)
        }
        (Source::Water(a), Source::Water(b)) => a.product == b.product && a.area == b.area,
        _ => false,
    }
}

/// Whether `new` has all that `old` has: its quantities, its area and its last valid time.
fn covers(new: &DatasetSummary, old: &DatasetSummary) -> bool {
    new.last >= old.last
        && old.measures.iter().all(|m| new.measures.contains(m))
        && holds(new.area, old.area)
}

fn holds(outer: Area, inner: Area) -> bool {
    let width = |area: Area| {
        if area.west > area.east {
            area.east - area.west + 360.0
        } else {
            area.east - area.west
        }
    };
    if outer.south > inner.south + EDGE || outer.north < inner.north - EDGE {
        return false;
    }
    if width(outer) >= 360.0 - EDGE {
        return true;
    }
    let from = (inner.west - outer.west + EDGE).rem_euclid(360.0) - EDGE;
    from + width(inner) <= width(outer) + EDGE
}

#[cfg(test)]
mod tests;
