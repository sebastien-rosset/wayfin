//! Tests for SPEC-0070 criteria 1, 4, 5, 8 and 12 over every message, and the helpers of the tests of
//! each group. Every message is built by `W` field by field, as the tables of the reference say.

use super::super::tests::W;
use super::super::{AisMessage, decode};
use super::*;

pub(super) const BROADCAST: Carrier = Carrier {
    addressed: false,
    slot: false,
};
pub(super) const ADDRESSED: Carrier = Carrier {
    addressed: true,
    slot: false,
};

/// A message with a value in every field, and how it is sent.
pub(super) struct Sample {
    pub carrier: Carrier,
    pub area: u16,
    pub function: u8,
    pub bits: W,
}

impl Sample {
    pub(super) fn read(&self) -> Option<Application> {
        read(self.carrier, self.area, self.function, &self.bits.bits())
    }

    pub(super) fn with(&self, bits: W) -> Option<Application> {
        read(self.carrier, self.area, self.function, &bits.bits())
    }

    /// Criterion 4: `bits` ends with the last named field, and `spare` bits follow it.
    pub(super) fn check_length(&self, spare: usize) {
        let whole = self.read();
        assert!(whole.is_some(), "{}/{}", self.area, self.function);
        let changed = |cut: usize, more: &[bool]| {
            let mut bits = self.bits.0.clone();
            bits.truncate(bits.len() - cut);
            bits.extend(more);
            self.with(W(bits))
        };
        assert_eq!(changed(1, &[]), None, "one bit short");
        let set = vec![true; spare];
        assert_eq!(changed(0, &set), whole, "the spare bits are not looked at");
        let zeros = [set.clone(), vec![false; 8]].concat();
        assert_eq!(changed(0, &zeros), whole, "zeros after the spare bits");
        let one = [vec![false; spare], vec![true]].concat();
        assert_eq!(changed(0, &one), None, "a 1 after the spare bits");
        let late = [zeros, vec![true]].concat();
        assert_eq!(changed(0, &late), None, "a 1 after zeros");
    }

    /// Criterion 5: `bits` ends before the first part; `part` is one part that starts with a 1 or
    /// has one near its start, and `count` tells how many were read.
    pub(super) fn check_parts(&self, part: &W, most: usize, count: impl Fn(&Application) -> usize) {
        let parts = |number: usize, more: &[bool]| {
            let mut bits = self.bits.0.clone();
            (0..number).for_each(|_| bits.extend(&part.0));
            bits.extend(more);
            self.with(W(bits)).map(|application| count(&application))
        };
        let size = part.len();
        assert_eq!(parts(0, &[]), None);
        assert_eq!(parts(1, &[]), Some(1));
        assert_eq!(parts(most, &[]), Some(most));
        assert_eq!(parts(most + 1, &[]), None);
        assert_eq!(parts(1, &vec![false; size]), Some(1), "a part of zeros");
        assert_eq!(
            parts(1, &vec![false; size - 1]),
            Some(1),
            "zeros at the end"
        );
        assert_eq!(parts(most, &vec![false; size * 2]), Some(most));
        let cut = &part.0[..size - 1];
        assert!(cut.contains(&true));
        assert_eq!(parts(1, cut), None, "a part cut short");
        assert_eq!(parts(0, cut), None, "the first part cut short");
    }
}

/// `bits` with the field at `start` replaced.
pub(super) fn change(mut bits: W, start: usize, len: usize, value: i64) -> W {
    let mut field = W::default();
    field.i(value, len);
    bits.0.splice(start..start + len, field.0);
    bits
}

/// `value`, exactly.
pub(super) fn exact(value: f64) -> Option<Reading> {
    marked(value, Bound::Exact)
}

pub(super) fn or_more(value: f64) -> Option<Reading> {
    marked(value, Bound::OrMore)
}

pub(super) fn or_less(value: f64) -> Option<Reading> {
    marked(value, Bound::OrLess)
}

fn marked(value: f64, bound: Bound) -> Option<Reading> {
    Some(Reading { value, bound })
}

pub(super) fn degrees(value: f64) -> Option<Angle> {
    Some(Angle::from_degrees(value))
}

pub(super) fn place(latitude: f64, longitude: f64) -> Option<Position> {
    Some(Position::from_degrees(latitude, longitude).unwrap())
}

/// A time without a month.
pub(super) fn day_time(day: u8, hour: u8, minute: u8) -> Moment {
    Moment {
        day: Some(day),
        hour: Some(hour),
        minute: Some(minute),
        ..Moment::default()
    }
}

pub(super) fn month_day_time(month: u8, day: u8, hour: u8, minute: u8) -> Moment {
    Moment {
        month: Some(month),
        ..day_time(day, hour, minute)
    }
}

/// Every message of the table with a value in every field.
fn samples() -> Vec<Sample> {
    [
        weather::tests::samples(),
        notices::tests::samples(),
        ports::tests::samples(),
        inland::tests::samples(),
    ]
    .into_iter()
    .flatten()
    .collect()
}

#[test]
fn every_message_of_the_table_is_read_in_its_form_only() {
    let mut known: Vec<(u16, u8, bool)> = samples()
        .iter()
        .map(|sample| (sample.area, sample.function, sample.carrier.addressed))
        .collect();
    known.sort_unstable();
    known.dedup();
    let expected: Vec<(u16, u8, bool)> = [
        (1, 0, "both"),
        (1, 11, "8"),
        (1, 12, "6"),
        (1, 13, "8"),
        (1, 14, "6"),
        (1, 15, "8"),
        (1, 16, "both"),
        (1, 17, "8"),
        (1, 18, "6"),
        (1, 19, "8"),
        (1, 20, "6"),
        (1, 21, "8"),
        (1, 22, "8"),
        (1, 23, "6"),
        (1, 24, "8"),
        (1, 25, "6"),
        (1, 26, "8"),
        (1, 27, "8"),
        (1, 28, "6"),
        (1, 29, "8"),
        (1, 30, "6"),
        (1, 31, "8"),
        (1, 32, "6"),
        (1, 40, "6"),
        (200, 10, "8"),
        (200, 21, "6"),
        (200, 22, "6"),
        (200, 23, "8"),
        (200, 24, "8"),
        (200, 40, "8"),
        (200, 55, "6"),
        (235, 10, "both"),
        (250, 10, "both"),
    ]
    .into_iter()
    .flat_map(|(area, function, form)| {
        [("8", false), ("6", true)]
            .into_iter()
            .filter(move |(name, _)| form == *name || form == "both")
            .map(move |(_, addressed)| (area, function, addressed))
    })
    .collect();
    assert_eq!(known, expected);

    for sample in samples() {
        let bits = sample.bits.bits();
        for addressed in [false, true] {
            for area in [0, 1, 2, 200, 235, 250, 316, 366, 367, 1023] {
                for function in 0..64 {
                    if known.contains(&(area, function, addressed)) {
                        continue;
                    }
                    for slot in [false, true] {
                        let carrier = Carrier { addressed, slot };
                        assert_eq!(read(carrier, area, function, &bits), None);
                    }
                }
            }
        }
    }
}

#[test]
fn a_slot_message_gives_what_a_type_6_or_8_gives() {
    for sample in samples() {
        let label = format!("{}/{}", sample.area, sample.function);
        let expected = sample.read();
        assert!(expected.is_some(), "{label}");
        let addressed = sample.carrier.addressed;
        let application = |w: &mut W| {
            w.u(u64::from(sample.area), 10)
                .u(u64::from(sample.function), 6);
        };

        let mut plain = W::default();
        plain.u(if addressed { 6 } else { 8 }, 6).u(0, 2);
        plain.u(2_442_000, 30).u(0, 2);
        if addressed {
            plain.u(2_443_000, 30).u(0, 2);
        }
        application(&mut plain);
        plain.0.extend(&sample.bits.0);
        let Ok(AisMessage::Binary(message)) = decode(&plain.bits()) else {
            panic!("{label}: not a binary message");
        };
        assert_eq!(message.content(), expected, "{label}");
        // Criterion 12: what was sent is still there.
        assert_eq!(message.area_code, sample.area);
        assert_eq!(message.function, sample.function);
        assert_eq!(message.data, sample.bits.bits());

        for message_type in [25, 26] {
            if sample.function == 0 {
                // Without the bit that asks for a receipt; it has a test of its own.
                continue;
            }
            let mut slot = W::default();
            slot.u(message_type, 6).u(0, 2).u(2_442_000, 30);
            slot.u(u64::from(addressed), 1).u(1, 1);
            if addressed {
                slot.u(2_443_000, 30).u(0, 2);
            }
            application(&mut slot);
            slot.0.extend(&sample.bits.0);
            if message_type == 26 {
                // The state of the radio link, after the bits that fill the data up.
                slot.u(0, 4).u(0, 20);
            }
            let Ok(AisMessage::SlotBinary(message)) = decode(&slot.bits()) else {
                panic!("{label}: not a slot message");
            };
            assert_eq!(message.application, Some((sample.area, sample.function)));
            assert_eq!(message.content(), expected, "{label} in a {message_type}");
        }
    }
}

#[test]
fn a_slot_message_without_numbers_has_no_content() {
    let mut slot = W::default();
    slot.u(25, 6).u(0, 2).u(2_442_000, 30).u(0, 2).u(5, 60);
    let Ok(AisMessage::SlotBinary(message)) = decode(&slot.bits()) else {
        panic!("not a slot message");
    };
    assert_eq!(message.content(), None);
}

proptest::proptest! {
    #[test]
    fn any_bits_with_any_numbers_do_not_panic(
        bits in proptest::collection::vec(proptest::bool::ANY, 0..1200),
        addressed: bool,
        slot: bool,
    ) {
        let bits = super::super::Bits::from_bits(bits);
        for area in [1, 200, 235, 250] {
            for function in 0..64 {
                let _ = read(Carrier { addressed, slot }, area, function, &bits);
            }
        }
    }
}
