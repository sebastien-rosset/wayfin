//! High and low water, slack water and maximum stream (SPEC-0300): the turns of the prediction.

use super::Harmonics;

/// What happens at an [`Event`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// High water.
    High,
    /// Low water.
    Low,
    /// The stream passes zero.
    Slack,
    /// The flood is strongest.
    MaxFlood,
    /// The ebb is strongest.
    MaxEbb,
}

/// One turn of the water.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Event {
    /// Milliseconds since 1970 UTC, to a second.
    pub time: i64,
    /// What happens.
    pub kind: Kind,
    /// The height, or the speed along the flood axis, then.
    pub value: f64,
}

/// The longest span asked about, ms: 366 days.
pub const LONGEST_SPAN: i64 = 366 * 24 * 3_600_000;

/// How often the prediction is looked at for a turn: closer turns than this are not seen.
const STEP: i64 = 6 * 60_000;

/// A top or a bottom is an event only where the water moves this far from it on both sides, m or
/// m/s, before it goes beyond it; less is a wiggle. A slack is one only where the stream reaches half
/// of this each way.
const WIGGLE: f64 = 0.01;

/// How far on each side of a turn the water is looked at to tell it from a wiggle. It is also how
/// far beyond what is asked turns are found, so that an event does not depend on the span asked.
const AROUND: i64 = 24 * 3_600_000;

/// How closely the time of a turn is found.
const SECOND: i64 = 1_000;

#[derive(Clone, Copy, PartialEq)]
enum Turn {
    Top,
    Bottom,
    Zero,
}

impl Harmonics {
    /// The high and low waters from one instant to another, both included, in order; `None` for a
    /// span that is backwards or longer than [`LONGEST_SPAN`].
    #[must_use]
    pub fn highs_and_lows(&self, from: i64, to: i64) -> Option<Vec<Event>> {
        within_longest(from, to).then(|| self.highs_and_lows_between(from, to))
    }

    pub(super) fn highs_and_lows_between(&self, from: i64, to: i64) -> Vec<Event> {
        self.events(from, to, false, |turn, _| match turn {
            Turn::Top => Some(Kind::High),
            Turn::Bottom => Some(Kind::Low),
            Turn::Zero => None,
        })
    }

    /// The slacks, maximum floods and maximum ebbs of a stream, as [`Self::highs_and_lows`].
    #[must_use]
    pub fn slacks_and_maxima(&self, from: i64, to: i64) -> Option<Vec<Event>> {
        within_longest(from, to).then(|| self.slacks_and_maxima_between(from, to))
    }

    pub(super) fn slacks_and_maxima_between(&self, from: i64, to: i64) -> Vec<Event> {
        self.events(from, to, true, |turn, value| match turn {
            Turn::Zero => Some(Kind::Slack),
            Turn::Top if value > 0.0 => Some(Kind::MaxFlood),
            Turn::Bottom if value < 0.0 => Some(Kind::MaxEbb),
            Turn::Top | Turn::Bottom => None,
        })
    }

    fn events(
        &self,
        from: i64,
        to: i64,
        zeros: bool,
        kind: impl Fn(Turn, f64) -> Option<Kind>,
    ) -> Vec<Event> {
        let turns = self.turns(
            from.saturating_sub(AROUND),
            to.saturating_add(AROUND),
            zeros,
        );
        turns
            .iter()
            .enumerate()
            .filter(|&(_, &(_, time, _))| (from..=to).contains(&time))
            .filter(|&(at, _)| stands_out(&turns, at))
            .filter_map(|(_, &(turn, time, value))| {
                kind(turn, value).map(|kind| Event { time, kind, value })
            })
            .collect()
    }

    /// The tops, bottoms and, with `zeros`, the passings of zero around a span, in order.
    fn turns(&self, from: i64, to: i64, zeros: bool) -> Vec<(Turn, i64, f64)> {
        // The instants looked at are the same whatever is asked, so that a span asked in parts
        // gives the same events.
        let start = from.div_euclid(STEP).saturating_mul(STEP);
        let steps = to.saturating_sub(start) / STEP + 2;
        let mut turns = Vec::new();
        let mut add = |turn: Turn, time: i64| turns.push((turn, time, self.at(time)));
        let mut last = (start, self.at(start));
        let mut before = None;
        for step in 1..=steps {
            let time = start.saturating_add(step * STEP);
            let next = (time, self.at(time));
            if let Some((first, first_value)) = before {
                if last.1 > first_value && next.1 <= last.1 {
                    add(Turn::Top, self.peak(first, next.0, 1.0));
                } else if last.1 < first_value && next.1 >= last.1 {
                    add(Turn::Bottom, self.peak(first, next.0, -1.0));
                }
            }
            if zeros && (last.1 < 0.0) != (next.1 < 0.0) {
                add(Turn::Zero, self.zero(last.0, next.0));
            }
            before = Some(last);
            last = next;
        }
        turns.sort_by_key(|&(_, time, _)| time);
        turns
    }

    /// Where between two instants the prediction times `sign` is highest; it rises and then falls
    /// there.
    fn peak(&self, mut low: i64, mut high: i64, sign: f64) -> i64 {
        while high.saturating_sub(low) > SECOND {
            let third = (high - low) / 3;
            let (left, right) = (low + third, high - third);
            if self.at(left) * sign < self.at(right) * sign {
                low = left;
            } else {
                high = right;
            }
        }
        low.midpoint(high)
    }

    /// Where between two instants, with the prediction on two sides of zero, it passes zero.
    fn zero(&self, mut low: i64, mut high: i64) -> i64 {
        let below = self.at(low) < 0.0;
        while high.saturating_sub(low) > SECOND {
            let middle = low.midpoint(high);
            if (self.at(middle) < 0.0) == below {
                low = middle;
            } else {
                high = middle;
            }
        }
        low.midpoint(high)
    }
}

/// Whether a span is one that may be asked about.
fn within_longest(from: i64, to: i64) -> bool {
    to.checked_sub(from)
        .is_some_and(|span| (0..=LONGEST_SPAN).contains(&span))
}

/// Whether a turn is more than a wiggle, judged by the turns within [`AROUND`] of it.
fn stands_out(turns: &[(Turn, i64, f64)], at: usize) -> bool {
    let (turn, time, value) = turns[at];
    let near = |other: &&(Turn, i64, f64)| other.1.abs_diff(time) <= AROUND.unsigned_abs();
    let before = turns[..at].iter().rev().take_while(near);
    let after = turns[at + 1..].iter().take_while(near);
    match turn {
        // Of two equal tops or bottoms, the first is the one.
        Turn::Top => {
            moves_away(before, |v| value - v, true) && moves_away(after, |v| value - v, false)
        }
        Turn::Bottom => {
            moves_away(before, |v| v - value, true) && moves_away(after, |v| v - value, false)
        }
        // Of several passings between the same two strong streams, the first is the one: a
        // passing between it and the strong stream before makes this one not it.
        Turn::Zero => {
            let strong = |other: &&(Turn, i64, f64)| other.2.abs() >= WIGGLE / 2.0;
            let mut before = before;
            let mut after = after.filter(|other| other.0 != Turn::Zero);
            let before = before.find(|other| other.0 == Turn::Zero || strong(other));
            let after = after.find(strong);
            before.zip(after).is_some_and(|(before, after)| {
                before.0 != Turn::Zero && (before.2 < 0.0) != (after.2 < 0.0)
            })
        }
    }
}

/// Whether the water goes [`WIGGLE`] from a turn before it goes beyond it; `drop` is how far a
/// value is back from the turn's.
fn moves_away<'a>(
    side: impl Iterator<Item = &'a (Turn, i64, f64)>,
    drop: impl Fn(f64) -> f64,
    equal_is_beyond: bool,
) -> bool {
    for &(turn, _, value) in side {
        if turn == Turn::Zero {
            continue;
        }
        let back = drop(value);
        if back >= WIGGLE {
            return true;
        }
        if back < 0.0 || (equal_is_beyond && back <= 0.0) {
            return false;
        }
    }
    false
}
