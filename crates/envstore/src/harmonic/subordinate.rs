//! The turns of a subordinate station (SPEC-0342): those of its reference, moved and scaled by the
//! station's offsets.

use super::{Event, Harmonics, Kind, LONGEST_SPAN};

/// How far beyond what is asked the reference's turns are found: more than any offset, and far
/// enough that a slack near an end has the maximum after it.
const PAD: i64 = 48 * 3_600_000;

/// What moves one kind of turn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shift {
    /// Added to the time, ms.
    pub time: i64,
    /// A ratio of the value, or what is added to it where the offsets say so.
    pub value: f64,
}

/// A subordinate station's offsets from its reference.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Offsets {
    /// Of high and low water; `ratio` multiplies heights, otherwise the values are metres added.
    Tide {
        /// Of high water.
        high: Shift,
        /// Of low water.
        low: Shift,
        /// Whether the values multiply.
        ratio: bool,
    },
    /// Of a stream: the slacks before flood and before ebb (ms), and the two maxima, whose values
    /// are ratios of speed.
    Stream {
        /// Of a slack before a flood.
        before_flood: i64,
        /// Of a maximum flood.
        flood: Shift,
        /// Of a slack before an ebb.
        before_ebb: i64,
        /// Of a maximum ebb.
        ebb: Shift,
    },
}

impl Harmonics {
    /// The turns of a subordinate station with this one as its reference, from one instant to
    /// another, both included, in order; `None` for a span that is backwards or longer than
    /// [`LONGEST_SPAN`].
    #[must_use]
    pub fn subordinate(&self, offsets: &Offsets, from: i64, to: i64) -> Option<Vec<Event>> {
        let span = to.checked_sub(from)?;
        if !(0..=LONGEST_SPAN).contains(&span) {
            return None;
        }
        let (start, end) = (from.saturating_sub(PAD), to.saturating_add(PAD));
        let reference = match offsets {
            Offsets::Tide { .. } => self.highs_and_lows_between(start, end),
            Offsets::Stream { .. } => self.slacks_and_maxima_between(start, end),
        };
        let mut events: Vec<Event> = reference
            .iter()
            .enumerate()
            .filter_map(|(at, event)| shifted(*offsets, *event, &reference[at + 1..]))
            .filter(|event| (from..=to).contains(&event.time))
            .collect();
        events.sort_by_key(|event| event.time);
        Some(events)
    }
}

/// One turn of the reference as the station has it; `None` for a slack with no maximum after it to
/// say which kind of slack it is.
fn shifted(offsets: Offsets, event: Event, after: &[Event]) -> Option<Event> {
    let (time, value) = match offsets {
        Offsets::Tide { high, low, ratio } => {
            let shift = if event.kind == Kind::High { high } else { low };
            let value = if ratio {
                event.value * shift.value
            } else {
                event.value + shift.value
            };
            (shift.time, value)
        }
        Offsets::Stream {
            before_flood,
            flood,
            before_ebb,
            ebb,
        } => match event.kind {
            Kind::MaxFlood => (flood.time, event.value * flood.value),
            Kind::MaxEbb => (ebb.time, event.value * ebb.value),
            _ => {
                let next = after.iter().find(|next| next.kind != Kind::Slack)?;
                let time = if next.kind == Kind::MaxFlood {
                    before_flood
                } else {
                    before_ebb
                };
                (time, event.value)
            }
        },
    };
    Some(Event {
        time: event.time.saturating_add(time),
        value,
        ..event
    })
}
