//! The records that a crew's watch writes to the boat, what the boat confirms of them
//! (SPEC-0232), and the messages of the boat's values (SPEC-0234). Pure logic: the radio is
//! `transport`'s, the file and the choice of values are `engine`'s.

use std::collections::{HashMap, VecDeque};

/// The service that the boat offers.
pub const SERVICE: u128 = 0x0bbcbb14_90f9_4097_b989_4d7742c36cbf;
/// What a watch writes a record to.
pub const RECORD: u128 = 0x2fd5e58f_c6f7_4a67_add1_79d215a51150;
/// What the boat notifies a confirmation on.
pub const CONFIRMATION: u128 = 0xd63fc13a_dabc_46e4_aa10_b972562ec43a;

/// What the boat notifies its values on.
pub const VALUES: u128 = 0x8d3169ba_5717_4326_b9ce_7bfdbb8cbb73;

/// The bytes of one record, and the most of any message.
pub const LENGTH: usize = 20;

/// The means of one window of a watch's sensors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Record {
    /// The watch's own number.
    pub watch: u8,
    /// Counts the watch's records, and wraps.
    pub sequence: u16,
    /// UTC seconds since 1970.
    pub second: u32,
    /// Tenths of a second after `second`.
    pub tenth: u8,
    /// Whether the wearer had said they were at the helm (SPEC-0236).
    pub helm: Helm,
    /// The watch keeps no record older than this one.
    pub oldest: bool,
    /// Mean acceleration on three axes, in thousandths of standard gravity, as the watch sends it.
    pub acceleration: [i16; 3],
    /// Mean turning rate on three axes, in tenths of a degree a second, as the watch sends it.
    pub turning: [i16; 3],
}

/// What a watch's wearer has said of the helm.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Helm {
    /// Nothing yet.
    NotSaid,
    /// At the helm.
    At,
    /// Off the helm.
    Off,
}

/// The bytes are not a record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotARecord;

impl Record {
    /// Reads what a watch wrote.
    ///
    /// # Errors
    ///
    /// When the bytes are not a record.
    pub fn parse(bytes: &[u8]) -> Result<Self, NotARecord> {
        let &[watch, a, b, c, d, e, f, mark, ref means @ ..] = bytes else {
            return Err(NotARecord);
        };
        let &[g, h, i, j, k, l, m, n, o, p, q, r] = means else {
            return Err(NotARecord);
        };
        // Bit 6 is zero, so it stays in the tenth and is refused with a high one.
        let tenth = mark & !(OLDEST | HELM);
        let helm = match (mark & HELM) >> 4 {
            0 => Helm::NotSaid,
            1 => Helm::At,
            2 => Helm::Off,
            _ => return Err(NotARecord),
        };
        if tenth > 9 {
            return Err(NotARecord);
        }
        Ok(Self {
            watch,
            sequence: u16::from_le_bytes([a, b]),
            second: u32::from_le_bytes([c, d, e, f]),
            tenth,
            helm,
            oldest: mark & OLDEST != 0,
            acceleration: [[g, h], [i, j], [k, l]].map(i16::from_le_bytes),
            turning: [[m, n], [o, p], [q, r]].map(i16::from_le_bytes),
        })
    }
}

/// The bit of the tenth's byte that says the watch keeps no older record.
const OLDEST: u8 = 0x80;
/// The bits of the same byte with the helm mark.
const HELM: u8 = 0x30;

/// How many records of a watch are remembered. A watch keeps 1200 (ten minutes), so anything it
/// sends again is among these.
const REMEMBERED: usize = 4096;

/// What has been received from one watch.
#[derive(Debug, Default)]
struct Watch {
    /// The second and tenth of the records received, by sequence number.
    received: HashMap<u16, (u32, u8)>,
    /// The sequence numbers in `received`, the earliest first.
    order: VecDeque<u16>,
    /// The newest record with none missing before it, and the time from which records count: that
    /// of the last oldest record, so that an earlier run of the watch's app is left out.
    mark: Option<(u16, (u32, u8))>,
}

/// What has been received from each watch.
#[derive(Debug, Default)]
pub struct Received {
    watches: HashMap<u8, Watch>,
}

impl Received {
    /// Takes a record, and says whether it is one that was not received before.
    pub fn take(&mut self, record: &Record) -> bool {
        let watch = self.watches.entry(record.watch).or_default();
        let at = (record.second, record.tenth);
        let before = watch.received.insert(record.sequence, at);
        if before.is_none() {
            watch.order.push_back(record.sequence);
            if watch.order.len() > REMEMBERED
                && let Some(gone) = watch.order.pop_front()
            {
                watch.received.remove(&gone);
            }
        }
        if record.oldest {
            watch.mark = Some((record.sequence, at));
        }
        if let Some((mark, since)) = &mut watch.mark {
            // Bounded: a whole circle of the numbers cannot be remembered.
            for _ in 0..REMEMBERED {
                let next = mark.wrapping_add(1);
                if watch.received.get(&next).is_none_or(|at| at < since) {
                    break;
                }
                *mark = next;
            }
        }
        before != Some(at)
    }

    /// What to notify for a watch: its number, and the sequence number of the newest record
    /// received with none missing before it. Nothing until the watch has said which record is the
    /// oldest it keeps.
    #[must_use]
    pub fn confirmation(&self, watch: u8) -> Option<[u8; 3]> {
        let (mark, _) = self.watches.get(&watch)?.mark?;
        let [low, high] = mark.to_le_bytes();
        Some([watch, low, high])
    }
}

/// The first byte of a message of values.
const KIND_VALUES: u8 = 1;
/// The first byte of the message with the next point's name.
const KIND_NAME: u8 = 2;
/// The first byte of a message of values from a replayed log.
const KIND_REPLAYED: u8 = 3;
/// The bytes of one entry of a message of values: a number and a count.
const ENTRY: usize = 4;

/// A value as a count of its step, to the nearest; `None` when 24 bits do not hold it.
#[must_use]
pub fn in_steps(value: f64, step: f64) -> Option<i32> {
    let count = (value / step).round();
    // NaN is in no range.
    (-8_388_608.0..=8_388_607.0)
        .contains(&count)
        .then_some(count as i32)
}

/// The messages that carry these values: each a number and a count from [`in_steps`]. Values of a
/// `replayed` log say so in every message.
#[must_use]
pub fn values_messages(values: &[(u8, i32)], replayed: bool) -> Vec<Vec<u8>> {
    let kind = if replayed { KIND_REPLAYED } else { KIND_VALUES };
    values
        .chunks((LENGTH - 1) / ENTRY)
        .map(|chunk| {
            let mut message = vec![kind];
            for &(number, count) in chunk {
                let [a, b, c, _] = count.to_le_bytes();
                message.extend([number, a, b, c]);
            }
            message
        })
        .collect()
}

/// The message with the name of the next point, cut between characters to fit; none for no name.
#[must_use]
pub fn name_message(name: &str) -> Option<Vec<u8>> {
    let mut end = name.len().min(LENGTH - 1);
    while !name.is_char_boundary(end) {
        end -= 1;
    }
    let name = name.get(..end).filter(|name| !name.is_empty())?;
    let mut message = vec![KIND_NAME];
    message.extend(name.bytes());
    Some(message)
}

#[cfg(test)]
mod tests;
