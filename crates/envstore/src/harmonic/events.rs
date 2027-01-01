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

/// A top and a bottom next to each other that differ by less than this, m or m/s, are a wiggle and
/// neither is an event.
const WIGGLE: f64 = 0.01;

/// How far beyond what is asked turns are looked for, so that a wiggle at an end is seen whole.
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
        self.events(from, to, false, |turn, _| match turn {
            Turn::Top => Some(Kind::High),
            Turn::Bottom => Some(Kind::Low),
            Turn::Zero => None,
        })
    }

    /// The slacks, maximum floods and maximum ebbs of a stream, as [`Self::highs_and_lows`].
    #[must_use]
    pub fn slacks_and_maxima(&self, from: i64, to: i64) -> Option<Vec<Event>> {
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
    ) -> Option<Vec<Event>> {
        let span = to.checked_sub(from)?;
        if !(0..=LONGEST_SPAN).contains(&span) {
            return None;
        }
        let mut turns = self.turns(
            from.saturating_sub(AROUND),
            to.saturating_add(AROUND),
            zeros,
        );
        without_wiggles(&mut turns);
        Some(
            turns
                .into_iter()
                .filter(|&(_, time, _)| (from..=to).contains(&time))
                .filter_map(|(turn, time, value)| {
                    kind(turn, value).map(|kind| Event { time, kind, value })
                })
                .collect(),
        )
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

/// Takes out each top and bottom next to each other that hardly differ, the closest first.
fn without_wiggles(turns: &mut Vec<(Turn, i64, f64)>) {
    loop {
        let closest = turns
            .windows(2)
            .enumerate()
            .filter(|(_, pair)| pair[0].0 != Turn::Zero && pair[1].0 != Turn::Zero)
            .map(|(at, pair)| (at, (pair[0].2 - pair[1].2).abs()))
            .filter(|&(_, apart)| apart < WIGGLE)
            .min_by(|a, b| a.1.total_cmp(&b.1));
        let Some((at, _)) = closest else { break };
        turns.drain(at..at + 2);
    }
}
