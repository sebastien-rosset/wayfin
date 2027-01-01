//! Where the marks of the ruler are: round times of the zone.

use super::calendar::{MONTHS, civil, clock, date, first_of};
use super::{APART, DAY, HOUR, MONTHS_APART};

/// The distances between marks, shortest first.
const STEPS: [i64; 10] = [
    HOUR / 4,
    HOUR / 2,
    HOUR,
    2 * HOUR,
    3 * HOUR,
    6 * HOUR,
    12 * HOUR,
    DAY,
    2 * DAY,
    5 * DAY,
];

/// The marks from `first` to `last`, on a ruler of `scale` pixels to a millisecond: each one's
/// time, its words, and whether it starts a day or a year.
pub(super) fn marks(
    first: i64,
    last: i64,
    scale: f64,
    offset: &dyn Fn(i64) -> i32,
) -> Vec<(i64, String, bool)> {
    #[allow(clippy::cast_precision_loss)]
    let fits = |step: i64| step as f64 * scale >= APART;
    match STEPS.into_iter().find(|step| fits(*step)) {
        Some(step) => times(first, last, step, offset),
        None => {
            #[allow(clippy::cast_precision_loss)]
            let every = (28 * DAY) as f64 * scale >= MONTHS_APART;
            months(first, last, every, offset)
        }
    }
}

/// The instant at which a clock of the zone shows `local`; none when it never does, in the hour
/// that daylight saving time leaves out.
fn instant(local: i64, offset: &dyn Fn(i64) -> i32) -> Option<i64> {
    let shift = |at: i64| i64::from(offset(at)) * 1000;
    // The offset a little way off is corrected by the offset where that leads.
    let guess = local.saturating_sub(shift(local));
    let at = local.saturating_sub(shift(guess));
    (at.saturating_add(shift(at)) == local).then_some(at)
}

fn times(
    first: i64,
    last: i64,
    step: i64,
    offset: &dyn Fn(i64) -> i32,
) -> Vec<(i64, String, bool)> {
    // A day more at each end than the ruler, which no offset passes.
    let from = (first - DAY).div_euclid(step) * step;
    (0..)
        .map(|n| from + n * step)
        .take_while(|local| *local <= last + DAY)
        .filter_map(|local| instant(local, offset))
        .filter(|at| (first..=last).contains(at))
        .map(|at| {
            let shown = offset(at);
            let midnight = (at + i64::from(shown) * 1000).rem_euclid(DAY) == 0;
            let label = if midnight {
                date(at, shown)
            } else {
                clock(at, shown)
            };
            (at, label, midnight)
        })
        .collect()
}

/// A mark at the start of each month, or of each second month where `every` says they do not fit.
fn months(
    first: i64,
    last: i64,
    every: bool,
    offset: &dyn Fn(i64) -> i32,
) -> Vec<(i64, String, bool)> {
    let (year, month, _) = civil(first.div_euclid(DAY));
    (0..)
        .map(|n| {
            let month = month - 1 + n;
            (year + month.div_euclid(12), month.rem_euclid(12) + 1)
        })
        .map(|(year, month)| (year, month, first_of(year, month) * DAY))
        .take_while(|(.., local)| *local <= last + DAY)
        .filter(|(_, month, _)| every || month % 2 == 1)
        .filter_map(|(year, month, local)| Some((year, month, instant(local, offset)?)))
        .filter(|(.., at)| (first..=last).contains(at))
        .map(|(year, month, at)| {
            let name = usize::try_from(month - 1).unwrap_or(0);
            let label = if month == 1 {
                year.to_string()
            } else {
                MONTHS[name].to_owned()
            };
            (at, label, month == 1)
        })
        .collect()
}
