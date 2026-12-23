//! Tests for SPEC-0019 criteria 5, 6, 12 to 21 and 22 (bits, messages, MMSI classes).
//!
//! Written before the implementation: they fail against the stubs in `ais.rs` by design. Every
//! message but the public fixtures is built by `W`, a small encoder that writes the fields into bits
//! as the layouts of the spec's Sources section say, so the decoder is checked against the layouts
//! and not against itself.

use proptest::prelude::*;

use super::*;
use crate::nmea0183::parse::KNOT;

// --- an encoder for the tests -------------------------------------------------------------------

/// Writes fields into bits, most significant bit first.
#[derive(Default)]
pub(super) struct W(pub(super) Vec<bool>);

impl W {
    pub(super) fn u(&mut self, value: u64, len: usize) -> &mut Self {
        for shift in (0..len).rev() {
            self.0.push(value >> shift & 1 == 1);
        }
        self
    }

    pub(super) fn i(&mut self, value: i64, len: usize) -> &mut Self {
        let mask = if len == 64 {
            u64::MAX
        } else {
            (1u64 << len) - 1
        };
        self.u(value as u64 & mask, len)
    }

    /// Six-bit text of exactly `chars` characters, padded with `@`.
    pub(super) fn t(&mut self, text: &str, chars: usize) -> &mut Self {
        let mut written = 0;
        for c in text.chars().take(chars) {
            let value = match c {
                '@'..='_' => c as u64 - 64,
                ' '..='?' => c as u64,
                other => panic!("not six-bit text: {other:?}"),
            };
            self.u(value, 6);
            written += 1;
        }
        for _ in written..chars {
            self.u(0, 6);
        }
        self
    }

    pub(super) fn bits(&self) -> Bits {
        Bits::from_bits(self.0.iter().copied())
    }

    pub(super) fn len(&self) -> usize {
        self.0.len()
    }
}

/// Bits of the header every message starts with.
fn header(w: &mut W, message_type: u64, repeat: u64, mmsi: u64) {
    w.u(message_type, 6).u(repeat, 2).u(mmsi, 30);
}

/// Armors bits the way a sender does: the characters, and the number of padding bits.
fn armor(bits: &Bits) -> (String, u8) {
    let mut text = String::new();
    let mut at = 0;
    while at < bits.len() {
        let mut value = 0u8;
        for i in 0..6 {
            value <<= 1;
            if bits.unsigned(at + i, 1) == Some(1) {
                value |= 1;
            }
        }
        // Past the end the missing bits are zero padding.
        let c = if value < 40 { value + 48 } else { value + 56 };
        text.push(c as char);
        at += 6;
    }
    let fill = (text.len() * 6 - bits.len()) as u8;
    (text, fill)
}

const KN: f64 = KNOT;

fn near(a: f64, b: f64, tolerance: f64) -> bool {
    (a - b).abs() <= tolerance
}

fn lon_lat(position: Option<Position>) -> Option<(f64, f64)> {
    position.map(|p| (p.longitude_degrees(), p.latitude_degrees()))
}

fn degrees(angle: Option<Angle>) -> Option<f64> {
    angle.map(Angle::degrees)
}

/// Degrees to the wire's units: tenths of a minute times `per_degree` / 600.
fn raw(degrees: f64, per_degree: f64) -> i64 {
    (degrees * per_degree).round() as i64
}

const PER_DEGREE: f64 = 600_000.0;

fn mmsi(n: u32) -> Mmsi {
    Mmsi(n)
}

fn decoded(bits: &Bits) -> AisMessage {
    decode(bits).expect("the message decodes")
}

// --- criterion 6: reading bits ------------------------------------------------------------------

#[test]
fn bits_read_unsigned_and_signed() {
    let bits = Bits::from_bits([
        true, false, true, true, false, false, true, false, true, true,
    ]);
    assert_eq!(bits.len(), 10);
    assert!(!bits.is_empty());
    assert!(Bits::default().is_empty());
    assert_eq!(bits.unsigned(0, 4), Some(0b1011));
    assert_eq!(bits.unsigned(2, 6), Some(0b110010));
    assert_eq!(bits.unsigned(8, 2), Some(0b11));
    assert_eq!(bits.unsigned(0, 10), Some(0b1011001011));
    assert_eq!(bits.unsigned(9, 1), Some(1));
    assert_eq!(bits.unsigned(0, 0), Some(0));
    // Signed: two's complement of the given width.
    assert_eq!(bits.signed(0, 4), Some(-5));
    assert_eq!(bits.signed(1, 3), Some(3));
    assert_eq!(bits.signed(2, 2), Some(-1));
    assert_eq!(bits.signed(8, 2), Some(-1));
    assert_eq!(bits.signed(0, 10), Some(0b1011001011 - 1024));
    assert_eq!(bits.signed(1, 1), Some(0));
    assert_eq!(bits.signed(0, 1), Some(-1));
    // Out of the message or too wide.
    assert_eq!(bits.unsigned(0, 11), None);
    assert_eq!(bits.unsigned(10, 1), None);
    assert_eq!(bits.unsigned(11, 0), None);
    assert_eq!(bits.signed(5, 6), None);
    assert_eq!(bits.unsigned(usize::MAX, 2), None);
    assert_eq!(bits.unsigned(0, 65), None);
    assert_eq!(bits.signed(0, 0), Some(0));
}

#[test]
fn bits_read_wide_fields() {
    let mut w = W::default();
    w.u(u64::MAX, 64).u(0b101, 3);
    let bits = w.bits();
    assert_eq!(bits.unsigned(0, 64), Some(u64::MAX));
    assert_eq!(bits.signed(0, 64), Some(-1));
    assert_eq!(bits.unsigned(64, 3), Some(5));
    assert_eq!(bits.unsigned(3, 64), Some(u64::MAX >> 3 << 3 | 0b101));
    assert_eq!(bits.unsigned(4, 64), None);
}

#[test]
fn six_bit_text() {
    let mut w = W::default();
    w.t("HELLO 123", 9).t("AB  ", 4).t("", 3).t("X@Y", 3);
    let bits = w.bits();
    assert_eq!(bits.text(0, 54).as_deref(), Some("HELLO 123"));
    // Trailing spaces go; an embedded space stays.
    assert_eq!(bits.text(54, 24).as_deref(), Some("AB"));
    // Nothing but padding.
    assert_eq!(bits.text(78, 18), None);
    // The first `@` ends the text.
    assert_eq!(bits.text(96, 18).as_deref(), Some("X"));
    // Only whole characters that exist are read: 5 bits of the second character are not.
    assert_eq!(bits.text(0, 11).as_deref(), Some("H"));
    assert_eq!(bits.text(0, 12).as_deref(), Some("HE"));
    assert_eq!(bits.text(48, 100).as_deref(), Some("3AB"));
    assert_eq!(bits.text(1000, 60), None);
    assert_eq!(bits.text(0, 5), None);
    // A text of only spaces is nothing.
    let mut spaces = W::default();
    spaces.t("   ", 3);
    assert_eq!(spaces.bits().text(0, 18), None);
    // Every character of the table: values 0..=31 are `@` to `_`, 32..=63 are space to `?`.
    let mut table = W::default();
    for value in 1..=63u64 {
        table.u(value, 6);
    }
    let text = table.bits().text(0, 63 * 6).expect("a text");
    assert_eq!(
        text,
        "ABCDEFGHIJKLMNOPQRSTUVWXYZ[\\]^_ !\"#$%&'()*+,-./0123456789:;<=>?"
    );
}

// --- criterion 5: armoring ----------------------------------------------------------------------

#[test]
fn unarmor_reads_six_bits_per_character() {
    // '0' is 0, 'W' is 39, '`' is 40, 'w' is 63.
    let bits = unarmor("0W`w", 0).expect("valid");
    assert_eq!(bits.len(), 24);
    assert_eq!(bits.unsigned(0, 6), Some(0));
    assert_eq!(bits.unsigned(6, 6), Some(39));
    assert_eq!(bits.unsigned(12, 6), Some(40));
    assert_eq!(bits.unsigned(18, 6), Some(63));
    // '1' is 1, '@' is 16, 'P' is 32 ('P' is 80, 80-48 = 32), 'a' is 41 (97-48-8).
    let more = unarmor("1@Pa", 0).expect("valid");
    assert_eq!(more.unsigned(0, 6), Some(1));
    assert_eq!(more.unsigned(6, 6), Some(16));
    assert_eq!(more.unsigned(12, 6), Some(32));
    assert_eq!(more.unsigned(18, 6), Some(41));
}

#[test]
fn unarmor_drops_the_fill_bits() {
    let bits = unarmor("ww", 2).expect("valid");
    assert_eq!(bits.len(), 10);
    assert_eq!(bits.unsigned(0, 10), Some(0x3FF));
    for fill in 0..=5u8 {
        assert_eq!(
            unarmor("wwww", fill).expect("valid").len(),
            24 - fill as usize
        );
    }
    assert_eq!(unarmor("", 0).expect("valid").len(), 0);
}

#[test]
fn unarmor_rejects_what_is_not_a_payload() {
    assert_eq!(unarmor("w", 6), Err(AisError::FillTooLarge));
    assert_eq!(unarmor("ww", 13), Err(AisError::FillTooLarge));
    assert_eq!(unarmor("", 1), Err(AisError::FillTooLarge));
    // The characters between `W` and `` ` ``, and anything outside `0` to `w`.
    for bad in ["X", "Y", "_", "/", "x", "~", " ", "é", "0X0", "w\u{7f}"] {
        assert_eq!(unarmor(bad, 0), Err(AisError::InvalidCharacter), "{bad:?}");
    }
    for ok in ["0", "W", "`", "w", "9", ":", "@"] {
        assert!(unarmor(ok, 0).is_ok(), "{ok:?}");
    }
}

#[test]
fn armor_and_unarmor_round_trip() {
    let mut w = W::default();
    w.u(0x5A5A5A, 24).u(0b101, 3);
    let bits = w.bits();
    let (text, fill) = armor(&bits);
    assert_eq!(fill, 3);
    assert_eq!(unarmor(&text, fill), Ok(bits));
}

// --- criterion 21: MMSI classes -----------------------------------------------------------------

#[test]
fn mmsi_classes() {
    use MmsiClass::*;
    for (value, class) in [
        (366_913_120, Ship),
        (200_000_000, Ship),
        (777_777_777, Ship),
        (970_123_456, AisSart),
        (970_000_000, AisSart),
        (972_123_456, ManOverboard),
        (974_123_456, EpirbAis),
        (111_232_511, SarAircraft),
        (991_234_567, AidToNavigation),
        (990_000_000, AidToNavigation),
        (982_345_678, AssociatedCraft),
        (3_669_999, CoastStation),
        (3_660_000, CoastStation),
        (1_000_000, CoastStation),
        (12_345_678, Group),
        (99_999_999, Group),
        (812_345_678, Handheld),
        (1, CoastStation),
        (0, Other),
        (100_000_000, Other),
        (110_999_999, Other),
        (112_000_000, Other),
        (971_000_000, Other),
        (973_000_000, Other),
        (975_000_000, Other),
        (900_000_000, Other),
        (980_000_000 - 1, Other),
        (999_999_999, AidToNavigation),
        (1_000_000_000, Other),
        (u32::MAX, Other),
    ] {
        assert_eq!(mmsi(value).class(), class, "{value}");
    }
}

// --- criteria 12 and 13: types 1, 2, 3 ----------------------------------------------------------

/// The values of a class A position report; the defaults are the sentinels.
struct A {
    repeat: u64,
    mmsi: u64,
    status: u64,
    turn: i64,
    speed: u64,
    accuracy: bool,
    lon: i64,
    lat: i64,
    course: u64,
    heading: u64,
    second: u64,
    maneuver: u64,
    low_power: bool,
    raim: bool,
}

impl Default for A {
    fn default() -> Self {
        Self {
            repeat: 0,
            mmsi: 1,
            status: 15,
            turn: -128,
            speed: 1023,
            accuracy: false,
            lon: 181 * 600_000,
            lat: 91 * 600_000,
            course: 3600,
            heading: 511,
            second: 60,
            maneuver: 0,
            low_power: false,
            raim: false,
        }
    }
}

impl A {
    fn bits(&self, message_type: u64) -> Bits {
        let mut w = W::default();
        header(&mut w, message_type, self.repeat, self.mmsi);
        w.u(self.status, 4)
            .i(self.turn, 8)
            .u(self.speed, 10)
            .u(self.accuracy as u64, 1)
            .i(self.lon, 28)
            .i(self.lat, 27)
            .u(self.course, 12)
            .u(self.heading, 9)
            .u(self.second, 6)
            .u(self.maneuver, 2)
            .u(0, 2)
            .u(self.low_power as u64, 1)
            .u(self.raim as u64, 1)
            .u(0x5_5555, 19);
        assert_eq!(w.len(), 168);
        w.bits()
    }
}

fn position_report(bits: &Bits) -> PositionReport {
    match decoded(bits) {
        AisMessage::PositionReport(r) => r,
        other => panic!("expected a position report, got {other:?}"),
    }
}

#[test]
fn class_a_every_field() {
    let report = A {
        repeat: 2,
        mmsi: 123_456_789,
        status: 7,
        turn: 20,
        speed: 123,
        accuracy: true,
        lon: raw(-122.5, PER_DEGREE),
        lat: raw(47.25, PER_DEGREE),
        course: 1234,
        heading: 321,
        second: 33,
        maneuver: 2,
        low_power: false,
        raim: true,
    };
    for message_type in [1, 2, 3] {
        let r = position_report(&report.bits(message_type));
        assert_eq!(r.header.message_type, message_type as u8);
        assert_eq!(r.header.repeat, 2);
        assert_eq!(r.header.mmsi, mmsi(123_456_789));
        assert_eq!(r.status, NavStatus::Fishing);
        match r.rate_of_turn {
            Some(RateOfTurn::Rate(rate)) => {
                let expected = (20.0f64 / 4.733).powi(2).to_radians() / 60.0;
                assert!(near(rate, expected, 1e-12), "{rate} vs {expected}");
            }
            other => panic!("expected a rate, got {other:?}"),
        }
        assert!(near(r.speed.expect("speed"), 12.3 * KN, 1e-9));
        assert!(r.high_accuracy);
        let (lon, lat) = lon_lat(r.position).expect("position");
        assert!(
            near(lon, -122.5, 1e-9) && near(lat, 47.25, 1e-9),
            "{lon} {lat}"
        );
        assert!(near(degrees(r.course).expect("course"), 123.4, 1e-9));
        assert!(near(degrees(r.heading).expect("heading"), 321.0, 1e-9));
        assert_eq!(r.time_stamp, TimeStamp::Second(33));
        assert_eq!(r.maneuver, Maneuver::Special);
        assert!(r.raim && !r.low_power);
    }
    // The same values with the flags the other way round.
    let r = position_report(
        &A {
            accuracy: false,
            raim: false,
            low_power: true,
            maneuver: 1,
            ..report
        }
        .bits(1),
    );
    assert!(!r.high_accuracy && !r.raim && r.low_power);
    assert_eq!(r.maneuver, Maneuver::NoSpecial);
}

#[test]
fn class_a_sentinels() {
    let r = position_report(&A::default().bits(1));
    assert_eq!(r.status, NavStatus::Undefined);
    assert_eq!(r.rate_of_turn, None);
    assert_eq!(r.speed, None);
    assert_eq!(r.position, None);
    assert_eq!(r.course, None);
    assert_eq!(r.heading, None);
    assert_eq!(r.time_stamp, TimeStamp::NotAvailable);
    assert_eq!(r.maneuver, Maneuver::NotAvailable);
    // One coordinate not available makes the position not available.
    let lat_only = A {
        lon: 181 * 600_000,
        lat: raw(10.0, PER_DEGREE),
        ..A::default()
    };
    assert_eq!(position_report(&lat_only.bits(1)).position, None);
    let lon_only = A {
        lon: raw(10.0, PER_DEGREE),
        lat: 91 * 600_000,
        ..A::default()
    };
    assert_eq!(position_report(&lon_only.bits(1)).position, None);
    // Extremes that are valid.
    let corner = A {
        lon: -180 * 600_000,
        lat: -90 * 600_000,
        ..A::default()
    };
    assert_eq!(
        lon_lat(position_report(&corner.bits(1)).position),
        // -180 is the same meridian as 180, and the position type writes it as 180.
        Some((180.0, -90.0))
    );
    let corner = A {
        lon: 180 * 600_000,
        lat: 90 * 600_000,
        ..A::default()
    };
    assert_eq!(
        lon_lat(position_report(&corner.bits(1)).position),
        Some((180.0, 90.0))
    );
}

#[test]
fn class_a_numbers_at_their_limits() {
    let with = |a: A| position_report(&a.bits(1));
    // Speed: 0, 1022 (102.2 knots, "or higher") and 1023 (not available).
    assert_eq!(
        with(A {
            speed: 0,
            ..A::default()
        })
        .speed,
        Some(0.0)
    );
    assert!(near(
        with(A {
            speed: 1022,
            ..A::default()
        })
        .speed
        .expect("speed"),
        102.2 * KN,
        1e-9
    ));
    assert_eq!(
        with(A {
            speed: 1023,
            ..A::default()
        })
        .speed,
        None
    );
    // Course: 0, 3599, 3600 (not available).
    assert_eq!(
        degrees(
            with(A {
                course: 0,
                ..A::default()
            })
            .course
        ),
        Some(0.0)
    );
    assert!(near(
        degrees(
            with(A {
                course: 3599,
                ..A::default()
            })
            .course
        )
        .expect("course"),
        359.9,
        1e-9
    ));
    assert_eq!(
        with(A {
            course: 3600,
            ..A::default()
        })
        .course,
        None
    );
    // Heading: 0, 359, 511 (not available).
    assert_eq!(
        degrees(
            with(A {
                heading: 0,
                ..A::default()
            })
            .heading
        ),
        Some(0.0)
    );
    assert_eq!(
        degrees(
            with(A {
                heading: 359,
                ..A::default()
            })
            .heading
        ),
        Some(359.0)
    );
    assert_eq!(
        with(A {
            heading: 511,
            ..A::default()
        })
        .heading,
        None
    );
    // Time stamps.
    for (raw, expected) in [
        (0, TimeStamp::Second(0)),
        (59, TimeStamp::Second(59)),
        (60, TimeStamp::NotAvailable),
        (61, TimeStamp::Manual),
        (62, TimeStamp::DeadReckoning),
        (63, TimeStamp::Inoperative),
    ] {
        assert_eq!(
            with(A {
                second: raw,
                ..A::default()
            })
            .time_stamp,
            expected
        );
    }
    // Maneuver.
    for (raw, expected) in [
        (0, Maneuver::NotAvailable),
        (1, Maneuver::NoSpecial),
        (2, Maneuver::Special),
        (3, Maneuver::Reserved),
    ] {
        assert_eq!(
            with(A {
                maneuver: raw,
                ..A::default()
            })
            .maneuver,
            expected
        );
    }
}

#[test]
fn navigation_statuses() {
    use NavStatus::*;
    for (raw, expected) in [
        (0, UnderWayEngine),
        (1, AtAnchor),
        (2, NotUnderCommand),
        (3, RestrictedManoeuvrability),
        (4, ConstrainedByDraught),
        (5, Moored),
        (6, Aground),
        (7, Fishing),
        (8, UnderWaySailing),
        (9, ReservedHsc),
        (10, ReservedWig),
        (11, TowingAstern),
        (12, PushingAhead),
        (13, Reserved),
        (14, AisSartActive),
        (15, Undefined),
    ] {
        assert_eq!(
            position_report(
                &A {
                    status: raw,
                    ..A::default()
                }
                .bits(1)
            )
            .status,
            expected
        );
    }
}

#[test]
fn rate_of_turn() {
    let turn = |raw: i64| {
        position_report(
            &A {
                turn: raw,
                ..A::default()
            }
            .bits(1),
        )
        .rate_of_turn
    };
    assert_eq!(turn(-128), None);
    assert_eq!(turn(127), Some(RateOfTurn::RightBeyondRange));
    assert_eq!(turn(-127), Some(RateOfTurn::LeftBeyondRange));
    assert_eq!(turn(0), Some(RateOfTurn::Rate(0.0)));
    let per_minute = |raw: i64| match turn(raw) {
        Some(RateOfTurn::Rate(rate)) => rate * 60.0 * 180.0 / std::f64::consts::PI,
        other => panic!("expected a rate for {raw}, got {other:?}"),
    };
    // (raw / 4.733)^2 degrees per minute, negative to port.
    assert!(near(per_minute(10), (10.0f64 / 4.733).powi(2), 1e-9));
    assert!(near(per_minute(-10), -(10.0f64 / 4.733).powi(2), 1e-9));
    assert!(near(per_minute(126), (126.0f64 / 4.733).powi(2), 1e-9));
    assert!(near(per_minute(-126), -(126.0f64 / 4.733).powi(2), 1e-9));
    assert!(near(per_minute(1), (1.0f64 / 4.733).powi(2), 1e-9));
}

#[test]
fn class_a_out_of_range_is_an_error_not_a_clamp() {
    let bits = |a: A| decode(&a.bits(1));
    assert_eq!(
        bits(A {
            lat: raw(90.5, PER_DEGREE),
            lon: 0,
            ..A::default()
        }),
        Err(AisError::OutOfRange(AisField::Latitude))
    );
    assert_eq!(
        bits(A {
            lat: raw(-90.5, PER_DEGREE),
            lon: 0,
            ..A::default()
        }),
        Err(AisError::OutOfRange(AisField::Latitude))
    );
    assert_eq!(
        bits(A {
            lon: raw(180.5, PER_DEGREE),
            lat: 0,
            ..A::default()
        }),
        Err(AisError::OutOfRange(AisField::Longitude))
    );
    assert_eq!(
        bits(A {
            lon: raw(-180.5, PER_DEGREE),
            lat: 0,
            ..A::default()
        }),
        Err(AisError::OutOfRange(AisField::Longitude))
    );
    // A bad latitude is an error even when the longitude is "not available".
    assert_eq!(
        bits(A {
            lat: raw(95.0, PER_DEGREE),
            ..A::default()
        }),
        Err(AisError::OutOfRange(AisField::Latitude))
    );
    for course in [3601, 4000, 4095] {
        assert_eq!(
            bits(A {
                course,
                ..A::default()
            }),
            Err(AisError::OutOfRange(AisField::Course)),
            "{course}"
        );
    }
    // A heading above 359 is no heading; the rest of the report stands.
    for heading in [360, 400, 510] {
        let report = position_report(
            &A {
                heading,
                ..A::default()
            }
            .bits(1),
        );
        assert_eq!(report.heading, None, "{heading}");
    }
}

#[test]
fn class_a_length() {
    let full = A::default().bits(1);
    // 149 bits hold every field the decoder reads (the radio status is not read).
    let cut = |len: usize| Bits::from_bits((0..len).map(|i| full.unsigned(i, 1) == Some(1)));
    assert!(decode(&cut(168)).is_ok());
    assert!(decode(&cut(149)).is_ok());
    assert_eq!(
        decode(&cut(148)),
        Err(AisError::TooShort {
            message_type: 1,
            bits: 148
        })
    );
    // Bits beyond the layout are ignored.
    let mut longer = W::default();
    longer
        .0
        .extend((0..168).map(|i| full.unsigned(i, 1) == Some(1)));
    longer.u(0xFFFF, 16);
    assert!(decode(&longer.bits()).is_ok());
    // Types 2 and 3 have the same minimum.
    let mut t2 = W::default();
    t2.0.extend((0..149).map(|i| A::default().bits(2).unsigned(i, 1) == Some(1)));
    assert!(decode(&t2.bits()).is_ok());
}

// gpsd's sample, the example of SPEC-0002: a type 1 for a moored ship.
#[test]
fn class_a_public_fixture() {
    let bits = unarmor("177KQJ5000G?tO`K>RA1wUbN0TKH", 0).expect("valid");
    assert_eq!(bits.len(), 168);
    let r = position_report(&bits);
    assert_eq!(r.header.message_type, 1);
    assert_eq!(r.header.mmsi, mmsi(477_553_000));
    assert_eq!(r.status, NavStatus::Moored);
    assert_eq!(r.rate_of_turn, Some(RateOfTurn::Rate(0.0)));
    assert_eq!(r.speed, Some(0.0));
    assert!(!r.high_accuracy);
    let (lon, lat) = lon_lat(r.position).expect("position");
    assert!(
        near(lon, -122.345_833, 1e-5) && near(lat, 47.582_833, 1e-5),
        "{lon} {lat}"
    );
    assert!(near(degrees(r.course).expect("course"), 51.0, 1e-9));
    assert!(near(degrees(r.heading).expect("heading"), 181.0, 1e-9));
    assert_eq!(r.time_stamp, TimeStamp::Second(15));
    assert!(!r.raim);
}

// --- criterion 14: type 4 -----------------------------------------------------------------------

fn base_station_bits(
    utc: [u64; 6],
    accuracy: bool,
    lon: i64,
    lat: i64,
    epfd: u64,
    raim: bool,
) -> Bits {
    let mut w = W::default();
    header(&mut w, 4, 1, 3_669_702);
    w.u(utc[0], 14)
        .u(utc[1], 4)
        .u(utc[2], 5)
        .u(utc[3], 5)
        .u(utc[4], 6)
        .u(utc[5], 6)
        .u(accuracy as u64, 1)
        .i(lon, 28)
        .i(lat, 27)
        .u(epfd, 4)
        .u(0, 10)
        .u(raim as u64, 1)
        .u(0, 19);
    assert_eq!(w.len(), 168);
    w.bits()
}

fn base_station(bits: &Bits) -> BaseStation {
    match decoded(bits) {
        AisMessage::BaseStation(b) => b,
        other => panic!("expected a base station report, got {other:?}"),
    }
}

#[test]
fn base_station_every_field() {
    let b = base_station(&base_station_bits(
        [2026, 12, 21, 20, 21, 22],
        true,
        raw(5.5, PER_DEGREE),
        raw(-33.75, PER_DEGREE),
        3,
        true,
    ));
    assert_eq!(
        b.header,
        Header {
            message_type: 4,
            repeat: 1,
            mmsi: mmsi(3_669_702)
        }
    );
    assert_eq!(
        b.utc,
        UtcDateTime {
            year: Some(2026),
            month: Some(12),
            day: Some(21),
            hour: Some(20),
            minute: Some(21),
            second: Some(22)
        }
    );
    assert!(b.high_accuracy);
    let (lon, lat) = lon_lat(b.position).expect("position");
    assert!(near(lon, 5.5, 1e-9) && near(lat, -33.75, 1e-9));
    assert_eq!(b.epfd, Epfd::CombinedGpsGlonass);
    assert!(b.raim);
    let off = base_station(&base_station_bits(
        [1, 1, 1, 0, 0, 0],
        false,
        181 * 600_000,
        91 * 600_000,
        0,
        false,
    ));
    assert!(!off.high_accuracy && !off.raim);
    assert_eq!(off.position, None);
    assert_eq!(off.epfd, Epfd::Undefined);
    assert_eq!(off.utc.hour, Some(0));
}

#[test]
fn base_station_sentinels_and_ranges() {
    let utc = |parts: [u64; 6]| {
        decode(&base_station_bits(parts, false, 0, 0, 1, false)).map(|m| match m {
            AisMessage::BaseStation(b) => b.utc,
            other => panic!("{other:?}"),
        })
    };
    assert_eq!(
        utc([0, 0, 0, 24, 60, 60]),
        Ok(UtcDateTime {
            year: None,
            month: None,
            day: None,
            hour: None,
            minute: None,
            second: None
        })
    );
    assert_eq!(
        utc([9999, 12, 31, 23, 59, 59]).map(|u| u.year),
        Ok(Some(9999))
    );
    assert_eq!(
        utc([10_000, 1, 1, 0, 0, 0]),
        Err(AisError::OutOfRange(AisField::Year))
    );
    assert_eq!(
        utc([2026, 13, 1, 0, 0, 0]),
        Err(AisError::OutOfRange(AisField::Month))
    );
    assert_eq!(
        utc([2026, 1, 1, 25, 0, 0]),
        Err(AisError::OutOfRange(AisField::Hour))
    );
    assert_eq!(
        utc([2026, 1, 1, 0, 61, 0]),
        Err(AisError::OutOfRange(AisField::Minute))
    );
    assert_eq!(
        utc([2026, 1, 1, 0, 0, 61]),
        Err(AisError::OutOfRange(AisField::Second))
    );
    assert_eq!(
        utc([2026, 1, 1, 0, 0, 63]),
        Err(AisError::OutOfRange(AisField::Second))
    );
    // Day 0 and month 0 are "not available"; 31 days in any month is accepted (the sender's choice).
    assert_eq!(utc([2026, 2, 31, 0, 0, 0]).map(|u| u.day), Ok(Some(31)));
}

#[test]
fn epfd_values() {
    use Epfd::*;
    for (raw, expected) in [
        (0, Undefined),
        (1, Gps),
        (2, Glonass),
        (3, CombinedGpsGlonass),
        (4, LoranC),
        (5, Chayka),
        (6, IntegratedNavigation),
        (7, Surveyed),
        (8, Galileo),
        (9, BeiDou),
        (10, Reserved(10)),
        (11, Reserved(11)),
        (12, IntegratedPnt),
        (13, Inertial),
        (14, TerrestrialRadio),
        (15, InternalGnss),
    ] {
        let b = base_station(&base_station_bits(
            [0, 0, 0, 24, 60, 60],
            false,
            0,
            0,
            raw,
            false,
        ));
        assert_eq!(b.epfd, expected, "{raw}");
    }
}

#[test]
fn base_station_length() {
    let full = base_station_bits([0, 0, 0, 24, 60, 60], false, 0, 0, 1, true);
    let cut = |len: usize| Bits::from_bits((0..len).map(|i| full.unsigned(i, 1) == Some(1)));
    assert!(base_station(&cut(149)).raim);
    assert_eq!(
        decode(&cut(148)),
        Err(AisError::TooShort {
            message_type: 4,
            bits: 148
        })
    );
}

// --- criterion 15: type 5 -----------------------------------------------------------------------

struct Five {
    eta: [u64; 4],
    draught: u64,
    destination: &'static str,
    dte: u64,
}

fn static_bits(f: &Five, total_len: usize) -> Bits {
    let mut w = W::default();
    header(&mut w, 5, 3, 987_654_321);
    w.u(2, 2)
        .u(9_134_270, 30)
        .t("ABCDEFG", 7)
        .t("SEA BREEZE", 20)
        .u(37, 8)
        .u(201, 9)
        .u(102, 9)
        .u(13, 6)
        .u(14, 6)
        .u(7, 4)
        .u(f.eta[0], 4)
        .u(f.eta[1], 5)
        .u(f.eta[2], 5)
        .u(f.eta[3], 6)
        .u(f.draught, 8)
        .t(f.destination, 20)
        .u(f.dte, 1)
        .u(0, 1);
    assert_eq!(w.len(), 424);
    w.0.truncate(total_len);
    w.bits()
}

fn static_voyage(bits: &Bits) -> StaticAndVoyage {
    match decoded(bits) {
        AisMessage::StaticAndVoyage(s) => s,
        other => panic!("expected static and voyage data, got {other:?}"),
    }
}

fn five() -> Five {
    Five {
        eta: [12, 31, 23, 59],
        draught: 25,
        destination: "SAN FRANCISCO",
        dte: 1,
    }
}

#[test]
fn static_and_voyage_every_field() {
    let s = static_voyage(&static_bits(&five(), 424));
    assert_eq!(
        s.header,
        Header {
            message_type: 5,
            repeat: 3,
            mmsi: mmsi(987_654_321)
        }
    );
    assert_eq!(s.ais_version, 2);
    assert_eq!(s.imo, 9_134_270);
    assert_eq!(s.call_sign.as_deref(), Some("ABCDEFG"));
    assert_eq!(s.name.as_deref(), Some("SEA BREEZE"));
    assert_eq!(s.ship_type, 37);
    assert_eq!(
        s.dimensions,
        Dimensions {
            to_bow: 201,
            to_stern: 102,
            to_port: 13,
            to_starboard: 14
        }
    );
    assert_eq!(s.epfd, Epfd::Surveyed);
    assert_eq!(
        s.eta,
        Eta {
            month: Some(12),
            day: Some(31),
            hour: Some(23),
            minute: Some(59)
        }
    );
    assert!(near(s.draught, 2.5, 1e-12));
    assert_eq!(s.destination.as_deref(), Some("SAN FRANCISCO"));
    assert_eq!(s.dte_available, Some(false));
    let ready = static_voyage(&static_bits(&Five { dte: 0, ..five() }, 424));
    assert_eq!(ready.dte_available, Some(true));
}

#[test]
fn static_and_voyage_sentinels_and_ship_types() {
    let s = static_voyage(&static_bits(
        &Five {
            eta: [0, 0, 24, 60],
            draught: 0,
            destination: "",
            dte: 0,
        },
        424,
    ));
    assert_eq!(
        s.eta,
        Eta {
            month: None,
            day: None,
            hour: None,
            minute: None
        }
    );
    assert_eq!(s.destination, None);
    assert_eq!(s.draught, 0.0);
    assert_eq!(
        decode(&static_bits(
            &Five {
                eta: [13, 1, 1, 1],
                ..five()
            },
            424
        )),
        Err(AisError::OutOfRange(AisField::Month))
    );
    assert_eq!(
        decode(&static_bits(
            &Five {
                eta: [1, 1, 25, 1],
                ..five()
            },
            424
        )),
        Err(AisError::OutOfRange(AisField::Hour))
    );
    assert_eq!(
        decode(&static_bits(
            &Five {
                eta: [1, 1, 1, 61],
                ..five()
            },
            424
        )),
        Err(AisError::OutOfRange(AisField::Minute))
    );
    // A ship type above 99 reads as 0, as the standard says.
    let mut w = W::default();
    header(&mut w, 5, 0, 1);
    w.u(0, 2)
        .u(0, 30)
        .t("", 7)
        .t("", 20)
        .u(150, 8)
        .u(0, 9 + 9 + 6 + 6 + 4 + 4 + 5 + 5 + 6 + 8);
    w.t("", 20).u(0, 2);
    assert_eq!(static_voyage(&w.bits()).ship_type, 0);
    let mut w = W::default();
    header(&mut w, 5, 0, 1);
    w.u(0, 2)
        .u(0, 30)
        .t("", 7)
        .t("", 20)
        .u(99, 8)
        .u(0, 9 + 9 + 6 + 6 + 4 + 4 + 5 + 5 + 6 + 8);
    w.t("", 20).u(0, 2);
    assert_eq!(static_voyage(&w.bits()).ship_type, 99);
}

#[test]
fn static_and_voyage_lengths() {
    // 424 with the DTE bit and the spare; 423 has the DTE bit; 422 and 420 are common and have none.
    assert_eq!(
        static_voyage(&static_bits(&five(), 423)).dte_available,
        Some(false)
    );
    assert_eq!(
        static_voyage(&static_bits(&five(), 422)).dte_available,
        None
    );
    let s = static_voyage(&static_bits(&five(), 420));
    assert_eq!(s.dte_available, None);
    assert_eq!(s.destination.as_deref(), Some("SAN FRANCISCO"));
    assert_eq!(s.eta.month, Some(12));
    assert!(near(s.draught, 2.5, 1e-12));
    // A text cut short is read as far as it goes: 420 bits leave 118 bits, 19 whole characters.
    let long = Five {
        destination: "ABCDEFGHIJKLMNOPQRST",
        ..five()
    };
    assert_eq!(
        static_voyage(&static_bits(&long, 420))
            .destination
            .as_deref(),
        Some("ABCDEFGHIJKLMNOPQRS")
    );
    assert_eq!(
        decode(&static_bits(&five(), 419)),
        Err(AisError::TooShort {
            message_type: 5,
            bits: 419
        })
    );
}

// The public fixture: the gpsd sample for EVER DIADEM, two sentences, 2 padding bits.
#[test]
fn static_and_voyage_public_fixture() {
    let payload = "55?MbV02;H;s<HtKR20EHE:0@T4@Dn2222222216L961O5Gf0NSQEp6ClRp888888888880";
    let bits = unarmor(payload, 2).expect("valid");
    assert_eq!(bits.len(), 424);
    let s = static_voyage(&bits);
    assert_eq!(s.header.mmsi, mmsi(351_759_000));
    assert_eq!(s.imo, 9_134_270);
    assert_eq!(s.call_sign.as_deref(), Some("3FOF8"));
    assert_eq!(s.name.as_deref(), Some("EVER DIADEM"));
    assert_eq!(s.ship_type, 70);
    assert_eq!(
        s.dimensions,
        Dimensions {
            to_bow: 225,
            to_stern: 70,
            to_port: 1,
            to_starboard: 31
        }
    );
    assert_eq!(s.epfd, Epfd::Gps);
    assert_eq!(
        s.eta,
        Eta {
            month: Some(5),
            day: Some(15),
            hour: Some(14),
            minute: Some(0)
        }
    );
    assert!(near(s.draught, 12.2, 1e-9));
    assert_eq!(s.destination.as_deref(), Some("NEW YORK"));
    assert_eq!(s.dte_available, Some(true));
}

// --- criterion 16: types 18 and 19 --------------------------------------------------------------

struct B {
    speed: u64,
    lon: i64,
    lat: i64,
    course: u64,
    heading: u64,
    second: u64,
    low_power: bool,
    flags: [bool; 7],
}

impl Default for B {
    fn default() -> Self {
        Self {
            speed: 1023,
            lon: 181 * 600_000,
            lat: 91 * 600_000,
            course: 3600,
            heading: 511,
            second: 60,
            low_power: false,
            flags: [false; 7],
        }
    }
}

impl B {
    fn common(&self, w: &mut W, message_type: u64) {
        header(w, message_type, 1, 338_123_456);
        w.u(0xA5, 8)
            .u(self.speed, 10)
            .u(1, 1)
            .i(self.lon, 28)
            .i(self.lat, 27)
            .u(self.course, 12)
            .u(self.heading, 9)
            .u(self.second, 6);
    }

    fn bits_18(&self) -> Bits {
        let mut w = W::default();
        self.common(&mut w, 18);
        w.u(self.low_power as u64, 1).u(0, 1);
        for flag in self.flags {
            w.u(flag as u64, 1);
        }
        w.u(0x9_9999, 20);
        assert_eq!(w.len(), 168);
        w.bits()
    }
}

fn class_b(bits: &Bits) -> ClassBPosition {
    match decoded(bits) {
        AisMessage::ClassBPosition(b) => b,
        other => panic!("expected a class B position report, got {other:?}"),
    }
}

#[test]
fn class_b_every_field() {
    let b = B {
        speed: 61,
        lon: raw(-70.25, PER_DEGREE),
        lat: raw(41.5, PER_DEGREE),
        course: 2701,
        heading: 270,
        second: 12,
        low_power: false,
        // cs, display, dsc, band, message 22, assigned, raim
        flags: [true, false, true, false, true, false, true],
    };
    let r = class_b(&b.bits_18());
    assert_eq!(
        r.header,
        Header {
            message_type: 18,
            repeat: 1,
            mmsi: mmsi(338_123_456)
        }
    );
    assert!(near(r.speed.expect("speed"), 6.1 * KN, 1e-9));
    assert!(r.high_accuracy);
    let (lon, lat) = lon_lat(r.position).expect("position");
    assert!(near(lon, -70.25, 1e-9) && near(lat, 41.5, 1e-9));
    assert!(near(degrees(r.course).expect("course"), 270.1, 1e-9));
    assert!(near(degrees(r.heading).expect("heading"), 270.0, 1e-9));
    assert_eq!(r.time_stamp, TimeStamp::Second(12));
    assert!(r.carrier_sense && !r.has_display && r.has_dsc && !r.whole_band);
    assert!(r.accepts_message_22 && !r.assigned && r.raim && !r.low_power);
    let flipped = class_b(
        &B {
            low_power: true,
            flags: [false, true, false, true, false, true, false],
            ..b
        }
        .bits_18(),
    );
    assert!(
        !flipped.carrier_sense && flipped.has_display && !flipped.has_dsc && flipped.whole_band
    );
    assert!(!flipped.accepts_message_22 && flipped.assigned && !flipped.raim && flipped.low_power);
}

#[test]
fn class_b_sentinels_ranges_and_length() {
    let r = class_b(&B::default().bits_18());
    assert_eq!(
        (r.speed, r.position, r.course, r.heading),
        (None, None, None, None)
    );
    assert_eq!(r.time_stamp, TimeStamp::NotAvailable);
    let decoded = decode(
        &B {
            heading: 400,
            ..B::default()
        }
        .bits_18(),
    );
    assert!(
        matches!(&decoded, Ok(AisMessage::ClassBPosition(p)) if p.heading.is_none()),
        "{decoded:?}"
    );
    assert_eq!(
        decode(
            &B {
                course: 3700,
                ..B::default()
            }
            .bits_18()
        ),
        Err(AisError::OutOfRange(AisField::Course))
    );
    assert_eq!(
        decode(
            &B {
                lat: raw(91.5, PER_DEGREE),
                lon: 0,
                ..B::default()
            }
            .bits_18()
        ),
        Err(AisError::OutOfRange(AisField::Latitude))
    );
    let full = B::default().bits_18();
    let cut = |len: usize| Bits::from_bits((0..len).map(|i| full.unsigned(i, 1) == Some(1)));
    assert!(decode(&cut(148)).is_ok());
    assert_eq!(
        decode(&cut(147)),
        Err(AisError::TooShort {
            message_type: 18,
            bits: 147
        })
    );
}

fn extended_bits(b: &B, name: &str, flags: [bool; 3]) -> Bits {
    let mut w = W::default();
    b.common(&mut w, 19);
    w.u(0, 4)
        .t(name, 20)
        .u(52, 8)
        .u(11, 9)
        .u(22, 9)
        .u(3, 6)
        .u(4, 6)
        .u(6, 4)
        .u(flags[0] as u64, 1)
        .u(flags[1] as u64, 1)
        .u(flags[2] as u64, 1)
        .u(0, 4);
    assert_eq!(w.len(), 312);
    w.bits()
}

#[test]
fn class_b_extended_every_field() {
    let b = B {
        speed: 87,
        lon: raw(-88.5, PER_DEGREE),
        lat: raw(29.5, PER_DEGREE),
        course: 3359,
        heading: 511,
        second: 46,
        ..B::default()
    };
    let r = match decoded(&extended_bits(&b, "SKIPPER 1", [true, false, true])) {
        AisMessage::ClassBExtended(r) => r,
        other => panic!("expected an extended class B report, got {other:?}"),
    };
    assert_eq!(
        r.header,
        Header {
            message_type: 19,
            repeat: 1,
            mmsi: mmsi(338_123_456)
        }
    );
    assert!(near(r.speed.expect("speed"), 8.7 * KN, 1e-9));
    assert!(r.high_accuracy);
    let (lon, lat) = lon_lat(r.position).expect("position");
    assert!(near(lon, -88.5, 1e-9) && near(lat, 29.5, 1e-9));
    assert!(near(degrees(r.course).expect("course"), 335.9, 1e-9));
    assert_eq!(r.heading, None);
    assert_eq!(r.time_stamp, TimeStamp::Second(46));
    assert_eq!(r.name.as_deref(), Some("SKIPPER 1"));
    assert_eq!(r.ship_type, 52);
    assert_eq!(
        r.dimensions,
        Dimensions {
            to_bow: 11,
            to_stern: 22,
            to_port: 3,
            to_starboard: 4
        }
    );
    assert_eq!(r.epfd, Epfd::IntegratedNavigation);
    assert!(r.raim && r.dte_available && r.assigned);
    let other = match decoded(&extended_bits(&b, "", [false, true, false])) {
        AisMessage::ClassBExtended(r) => r,
        other => panic!("{other:?}"),
    };
    assert!(!other.raim && !other.dte_available && !other.assigned);
    assert_eq!(other.name, None);
}

#[test]
fn class_b_extended_length_and_fixture() {
    let full = extended_bits(&B::default(), "A", [false; 3]);
    let cut = |len: usize| Bits::from_bits((0..len).map(|i| full.unsigned(i, 1) == Some(1)));
    assert!(decode(&cut(308)).is_ok());
    assert_eq!(
        decode(&cut(307)),
        Err(AisError::TooShort {
            message_type: 19,
            bits: 307
        })
    );
    // gpsd's type 19 fixture.
    let bits = unarmor("C5N3SRgPEnJGEBT>NhWAwwo862PaLELTBJ:V00000000S0D:R220", 0).expect("valid");
    let r = match decoded(&bits) {
        AisMessage::ClassBExtended(r) => r,
        other => panic!("expected an extended class B report, got {other:?}"),
    };
    assert_eq!(r.header.mmsi, mmsi(367_059_850));
    assert_eq!(r.name.as_deref(), Some("CAPT.J.RIMES"));
    assert_eq!(r.ship_type, 70);
    assert!(near(r.speed.expect("speed"), 8.7 * KN, 1e-9));
    let (lon, lat) = lon_lat(r.position).expect("position");
    assert!(
        near(lon, -88.810_39, 1e-4) && near(lat, 29.543_695, 1e-4),
        "{lon} {lat}"
    );
    assert!(near(degrees(r.course).expect("course"), 335.9, 1e-9));
    assert_eq!(r.heading, None);
}

// --- criterion 17: type 21 ----------------------------------------------------------------------

fn aid_bits(name: &str, extension: Option<&str>, second: u64, off: bool, flags: [bool; 3]) -> Bits {
    let mut w = W::default();
    header(&mut w, 21, 2, 993_672_077);
    w.u(6, 5)
        .t(name, 20)
        .u(1, 1)
        .i(raw(-122.375, PER_DEGREE), 28)
        .i(raw(37.75, PER_DEGREE), 27)
        .u(1, 9)
        .u(2, 9)
        .u(3, 6)
        .u(4, 6)
        .u(1, 4)
        .u(second, 6)
        .u(off as u64, 1)
        .u(0x5A, 8)
        .u(flags[0] as u64, 1)
        .u(flags[1] as u64, 1)
        .u(flags[2] as u64, 1)
        .u(0, 1);
    assert_eq!(w.len(), 272);
    if let Some(extension) = extension {
        w.t(extension, extension.len());
    }
    w.bits()
}

fn aid(bits: &Bits) -> AidToNavigation {
    match decoded(bits) {
        AisMessage::AidToNavigation(a) => a,
        other => panic!("expected an aid to navigation, got {other:?}"),
    }
}

#[test]
fn aid_to_navigation_every_field() {
    let a = aid(&aid_bits(
        "GOLDEN GATE LIGHT",
        None,
        20,
        true,
        [true, false, true],
    ));
    assert_eq!(
        a.header,
        Header {
            message_type: 21,
            repeat: 2,
            mmsi: mmsi(993_672_077)
        }
    );
    assert_eq!(a.aid_type, 6);
    assert_eq!(a.name.as_deref(), Some("GOLDEN GATE LIGHT"));
    assert!(a.high_accuracy);
    let (lon, lat) = lon_lat(a.position).expect("position");
    assert!(near(lon, -122.375, 1e-9) && near(lat, 37.75, 1e-9));
    assert_eq!(
        a.dimensions,
        Dimensions {
            to_bow: 1,
            to_stern: 2,
            to_port: 3,
            to_starboard: 4
        }
    );
    assert_eq!(a.epfd, Epfd::Gps);
    assert_eq!(a.time_stamp, TimeStamp::Second(20));
    assert_eq!(a.off_position, Some(true));
    assert!(a.raim && !a.virtual_aid && a.assigned);
    assert_eq!((a.status_bits, a.label), (0x5A, None));
    let b = aid(&aid_bits("X", None, 59, false, [false, true, false]));
    assert_eq!(b.off_position, Some(false));
    assert!(!b.raim && b.virtual_aid && !b.assigned);
}

#[test]
fn aid_to_navigation_off_position_only_when_the_time_stamp_is_valid() {
    assert_eq!(
        aid(&aid_bits("X", None, 59, true, [false; 3])).off_position,
        Some(true)
    );
    for second in [60, 61, 62, 63] {
        assert_eq!(
            aid(&aid_bits("X", None, second, true, [false; 3])).off_position,
            None,
            "{second}"
        );
    }
    assert_eq!(
        aid(&aid_bits("X", None, 0, false, [false; 3])).off_position,
        Some(false)
    );
}

#[test]
fn aid_to_navigation_name_extension() {
    // A name of 20 characters, then 14 more in the extension, with padding bits that are not text.
    let a = aid(&aid_bits(
        "ABCDEFGHIJKLMNOPQRST",
        Some("UVWXYZ"),
        60,
        false,
        [false; 3],
    ));
    assert_eq!(a.name.as_deref(), Some("ABCDEFGHIJKLMNOPQRSTUVWXYZ"));
    // A name shorter than 20 characters ends at the `@`, and the extension is its designator.
    let short = aid(&aid_bits("SHORT", Some("MORE"), 60, false, [false; 3]));
    assert_eq!(short.name.as_deref(), Some("SHORT MORE"));
    // Trailing spaces of the whole name go; spaces inside stay.
    let spaced = aid(&aid_bits("A B", Some("  "), 60, false, [false; 3]));
    assert_eq!(spaced.name.as_deref(), Some("A B"));
    // A name of exactly 20 characters and an extension of padding bits only.
    let mut w = aid_bits("ABCDEFGHIJKLMNOPQRST", None, 60, false, [false; 3]);
    let pad: Vec<bool> = (0..4).map(|_| false).collect();
    w = Bits::from_bits((0..w.len()).map(|i| w.unsigned(i, 1) == Some(1)).chain(pad));
    assert_eq!(aid(&w).name.as_deref(), Some("ABCDEFGHIJKLMNOPQRST"));
    // No name at all.
    assert_eq!(aid(&aid_bits("", None, 60, false, [false; 3])).name, None);
}

// SPEC-0071: an extension that starts with `@@@` is a label of its own.
#[test]
fn aid_to_navigation_label() {
    let read = |name, extension| {
        let a = aid(&aid_bits(name, Some(extension), 60, false, [false; 3]));
        (a.name, a.label)
    };
    let text = |t: &str| Some(t.to_owned());
    assert_eq!(read("BUOY", "@@@LB1"), (text("BUOY"), text("LB1")));
    assert_eq!(
        read("ABCDEFGHIJKLMNOPQRST", "@@@LB 1 "),
        (text("ABCDEFGHIJKLMNOPQRST"), text("LB 1"))
    );
    assert_eq!(read("", "@@@A"), (None, text("A")));
    // No text after the mark, and fewer marks than three.
    assert_eq!(read("BUOY", "@@@"), (text("BUOY"), None));
    assert_eq!(read("BUOY", "@@LB1"), (text("BUOY"), None));
    assert_eq!(read("BUOY", "LB1"), (text("BUOY LB1"), None));
    assert_eq!(read("BUOY", " LB1"), (text("BUOY LB1"), None));
    assert_eq!(read("", "LB1"), (text("LB1"), None));
}

#[test]
fn aid_to_navigation_length_and_types() {
    let full = aid_bits("N", None, 60, false, [true, true, true]);
    let cut = |len: usize| Bits::from_bits((0..len).map(|i| full.unsigned(i, 1) == Some(1)));
    assert!(aid(&cut(271)).assigned);
    assert_eq!(
        decode(&cut(270)),
        Err(AisError::TooShort {
            message_type: 21,
            bits: 270
        })
    );
    assert_eq!(aid_type_name(0), Some("Unspecified"));
    assert_eq!(aid_type_name(1), Some("Reference point"));
    assert_eq!(aid_type_name(2), Some("RACON or mobile aid"));
    assert_eq!(aid_type_name(6), Some("Light with sectors"));
    assert_eq!(aid_type_name(13), Some("Beacon, port hand"));
    assert_eq!(aid_type_name(20), Some("Cardinal mark N"));
    assert_eq!(aid_type_name(24), Some("Port hand mark"));
    assert_eq!(aid_type_name(30), Some("Special mark"));
    assert_eq!(aid_type_name(31), Some("Light vessel / LANBY / rigs"));
    assert_eq!(aid_type_name(255), None);
    for value in 0..32 {
        assert!(aid_type_name(value).is_some(), "{value}");
    }
}

// --- criterion 18: type 24 ----------------------------------------------------------------------

fn part_a_bits(mmsi: u64, name: &str, len: usize) -> Bits {
    let mut w = W::default();
    header(&mut w, 24, 0, mmsi);
    w.u(0, 2).t(name, 20).u(0, 8);
    w.0.truncate(len);
    w.bits()
}

fn part_b_bits(mmsi: u64, mother: Option<u64>, len: usize) -> Bits {
    part_b_with("CALL123", 0, mmsi, mother, len)
}

/// Part B with a call sign and the last six bits.
fn part_b_with(call: &str, end: u64, mmsi: u64, mother: Option<u64>, len: usize) -> Bits {
    let mut w = W::default();
    header(&mut w, 24, 0, mmsi);
    w.u(1, 2)
        .u(36, 8)
        .t("VND", 3)
        .u(9, 4)
        .u(123_456, 20)
        .t(call, 7);
    match mother {
        Some(mother) => w.u(mother, 30),
        None => w.u(21, 9).u(22, 9).u(5, 6).u(6, 6),
    };
    w.u(end, 6);
    w.0.truncate(len);
    w.bits()
}

fn class_b_static(bits: &Bits) -> ClassBStatic {
    match decoded(bits) {
        AisMessage::ClassBStatic(s) => s,
        other => panic!("expected class B static data, got {other:?}"),
    }
}

#[test]
fn class_b_static_part_a() {
    let s = class_b_static(&part_a_bits(338_000_001, "MY BOAT", 168));
    assert_eq!(
        s.header,
        Header {
            message_type: 24,
            repeat: 0,
            mmsi: mmsi(338_000_001)
        }
    );
    assert_eq!(
        s.part,
        ClassBStaticPart::A {
            name: Some("MY BOAT".to_string())
        }
    );
    // 160 bits is the minimum; the spare byte is often missing.
    assert_eq!(
        class_b_static(&part_a_bits(338_000_001, "MY BOAT", 160)).part,
        ClassBStaticPart::A {
            name: Some("MY BOAT".to_string())
        }
    );
    assert_eq!(
        decode(&part_a_bits(338_000_001, "MY BOAT", 159)),
        Err(AisError::TooShort {
            message_type: 24,
            bits: 159
        })
    );
    assert_eq!(
        class_b_static(&part_a_bits(338_000_001, "", 168)).part,
        ClassBStaticPart::A { name: None }
    );
}

#[test]
fn class_b_static_part_b() {
    let s = class_b_static(&part_b_bits(338_000_001, None, 168));
    assert_eq!(
        s.part,
        ClassBStaticPart::B {
            ship_type: 36,
            vendor_id: Some("VND".to_string()),
            model: 9,
            serial: 123_456,
            call_sign: Some("CALL123".to_string()),
            size: VesselSize::Dimensions(Dimensions {
                to_bow: 21,
                to_stern: 22,
                to_port: 5,
                to_starboard: 6
            }),
            epfd: Some(Epfd::Undefined),
            vdes: Some(VdesCapability::AisOnly),
        }
    );
    // The minimum is 162 bits.
    assert!(decode(&part_b_bits(338_000_001, None, 162)).is_ok());
    assert_eq!(
        decode(&part_b_bits(338_000_001, None, 161)),
        Err(AisError::TooShort {
            message_type: 24,
            bits: 161
        })
    );
}

#[test]
fn class_b_static_auxiliary_craft_names_its_mother_ship() {
    // 98xxxxxxx: the bits that hold the dimensions hold the mother ship's MMSI.
    let s = class_b_static(&part_b_bits(982_000_001, Some(366_999_999), 168));
    match s.part {
        ClassBStaticPart::B { size, .. } => {
            assert_eq!(size, VesselSize::MotherShip(mmsi(366_999_999)))
        }
        other => panic!("expected part B, got {other:?}"),
    }
    // An ordinary ship's MMSI keeps the dimensions reading, whatever the bits say.
    let s = class_b_static(&part_b_bits(366_000_001, Some(366_999_999), 168));
    assert!(matches!(
        s.part,
        ClassBStaticPart::B {
            size: VesselSize::Dimensions(_),
            ..
        }
    ));
}

// SPEC-0071: the call sign says which reading of the bits an auxiliary craft uses.
#[test]
fn class_b_static_auxiliary_craft_with_its_own_dimensions() {
    let size = |call, mother| {
        let bits = part_b_with(call, 0, 982_000_001, mother, 168);
        match class_b_static(&bits).part {
            ClassBStaticPart::B { size, .. } => size,
            other => panic!("expected part B, got {other:?}"),
        }
    };
    let own = VesselSize::Dimensions(Dimensions {
        to_bow: 21,
        to_stern: 22,
        to_port: 5,
        to_starboard: 6,
    });
    // `A` and six digits name the parent, and the bits are not that parent's MMSI.
    assert_eq!(size("A123456", None), own);
    // They are: the older reading.
    let parent = VesselSize::MotherShip(mmsi(366_123_456));
    assert_eq!(size("A123456", Some(366_123_456)), parent);
    // Any other call sign does not say, so the older reading stays.
    for call in ["", "A12345", "A12345X", "A+12345", "B123456"] {
        assert_eq!(size(call, Some(366_123_456)), parent, "{call}");
        // Bits that are not the MMSI of a ship are dimensions whatever the call sign is.
        assert_eq!(size(call, None), own, "{call}");
        assert_eq!(
            size(call, Some(0)),
            VesselSize::Dimensions(Dimensions {
                to_bow: 0,
                to_stern: 0,
                to_port: 0,
                to_starboard: 0
            })
        );
    }
}

// SPEC-0071: the last six bits of part B.
#[test]
fn class_b_static_fixing_device_and_vdes() {
    let end = |end: u64, len: usize| {
        let bits = part_b_with("CALL123", end, 338_000_001, None, len);
        match class_b_static(&bits).part {
            ClassBStaticPart::B { epfd, vdes, .. } => (epfd, vdes),
            other => panic!("expected part B, got {other:?}"),
        }
    };
    use VdesCapability::*;
    assert_eq!(end(1 << 2, 168), (Some(Epfd::Gps), Some(AisOnly)));
    assert_eq!(end(9 << 2 | 1, 168), (Some(Epfd::BeiDou), Some(Asm)));
    assert_eq!(end(15 << 2 | 2, 168).1, Some(AsmTerrestrial));
    assert_eq!(end(3, 168).1, Some(AsmTerrestrialSatellite));
    // Some senders leave the bits out.
    assert_eq!(end(1 << 2, 167), (Some(Epfd::Gps), None));
    assert_eq!(end(1 << 2, 166), (Some(Epfd::Gps), None));
    assert_eq!(end(1 << 2, 165), (None, None));
}

#[test]
fn class_b_static_part_numbers() {
    for part in [2u64, 3] {
        let mut w = W::default();
        header(&mut w, 24, 0, 1);
        w.u(part, 2).u(0, 64).u(0, 64);
        assert_eq!(
            decode(&w.bits()),
            Err(AisError::OutOfRange(AisField::PartNumber))
        );
    }
    // A message that ends before the part number.
    let mut w = W::default();
    header(&mut w, 24, 0, 1);
    w.u(0, 1);
    assert_eq!(
        decode(&w.bits()),
        Err(AisError::TooShort {
            message_type: 24,
            bits: 39
        })
    );
}

// --- criterion 19: type 27 ----------------------------------------------------------------------

fn long_range_bits(lon: i64, lat: i64, speed: u64, course: u64, gnss: u64) -> Bits {
    let mut w = W::default();
    header(&mut w, 27, 2, 235_000_001);
    w.u(1, 1)
        .u(0, 1)
        .u(3, 4)
        .i(lon, 18)
        .i(lat, 17)
        .u(speed, 6)
        .u(course, 9)
        .u(gnss, 1)
        .u(0, 1);
    assert_eq!(w.len(), 96);
    w.bits()
}

fn long_range(bits: &Bits) -> LongRange {
    match decoded(bits) {
        AisMessage::LongRange(l) => l,
        other => panic!("expected a long-range broadcast, got {other:?}"),
    }
}

#[test]
fn long_range_every_field() {
    let l = long_range(&long_range_bits(
        raw(-122.5, 600.0),
        raw(47.25, 600.0),
        12,
        321,
        0,
    ));
    assert_eq!(
        l.header,
        Header {
            message_type: 27,
            repeat: 2,
            mmsi: mmsi(235_000_001)
        }
    );
    assert!(l.high_accuracy && !l.raim);
    assert_eq!(l.status, NavStatus::RestrictedManoeuvrability);
    let (lon, lat) = lon_lat(l.position).expect("position");
    assert!(
        near(lon, -122.5, 1e-9) && near(lat, 47.25, 1e-9),
        "{lon} {lat}"
    );
    assert!(near(l.speed.expect("speed"), 12.0 * KN, 1e-9));
    assert!(near(degrees(l.course).expect("course"), 321.0, 1e-9));
    assert!(l.current_position);
    let other = long_range(&long_range_bits(0, 0, 0, 0, 1));
    assert!(!other.current_position);
    assert_eq!(other.speed, Some(0.0));
    assert_eq!(degrees(other.course), Some(0.0));
}

#[test]
fn long_range_sentinels_ranges_and_length() {
    let l = long_range(&long_range_bits(181 * 600, 91 * 600, 63, 511, 1));
    assert_eq!((l.position, l.speed, l.course), (None, None, None));
    assert_eq!(
        decode(&long_range_bits(raw(-181.0, 600.0), 0, 0, 0, 0)),
        Err(AisError::OutOfRange(AisField::Longitude))
    );
    assert_eq!(
        decode(&long_range_bits(0, raw(91.5, 600.0), 0, 0, 0)),
        Err(AisError::OutOfRange(AisField::Latitude))
    );
    assert_eq!(
        decode(&long_range_bits(0, 0, 0, 360, 0)),
        Err(AisError::OutOfRange(AisField::Course))
    );
    assert!(
        long_range(&long_range_bits(0, 0, 62, 359, 0))
            .speed
            .is_some()
    );
    let full = long_range_bits(0, 0, 0, 0, 0);
    let cut = |len: usize| Bits::from_bits((0..len).map(|i| full.unsigned(i, 1) == Some(1)));
    assert!(decode(&cut(95)).is_ok());
    assert_eq!(
        decode(&cut(94)),
        Err(AisError::TooShort {
            message_type: 27,
            bits: 94
        })
    );
}

// --- criterion 20 (SPEC-0019) and 12 (SPEC-0023): other types ------------------------------------------------------------------

#[test]
fn other_types_are_only_headers() {
    for message_type in [0u64, 29, 63] {
        let mut w = W::default();
        header(&mut w, message_type, 3, 123_456_789);
        let expected = AisMessage::Other(Other {
            header: Header {
                message_type: message_type as u8,
                repeat: 3,
                mmsi: mmsi(123_456_789),
            },
        });
        assert_eq!(decode(&w.bits()), Ok(expected.clone()), "{message_type}");
        w.u(0xDEAD_BEEF, 32);
        assert_eq!(decode(&w.bits()), Ok(expected), "{message_type} longer");
    }
}

#[test]
fn headers_that_are_cut() {
    for len in [0usize, 1, 6, 37] {
        let bits = Bits::from_bits((0..len).map(|_| true));
        assert_eq!(
            decode(&bits),
            Err(AisError::TooShort {
                message_type: 0,
                bits: len
            }),
            "{len}"
        );
    }
    let mut w = W::default();
    header(&mut w, 29, 0, 1);
    assert_eq!(w.len(), 38);
    assert!(decode(&w.bits()).is_ok());
}

// --- criterion 22: no panics, bounded -----------------------------------------------------------

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn decode_never_panics(
        message_type in 0u64..64,
        body in prop::collection::vec(any::<bool>(), 0..1500),
    ) {
        let mut w = W::default();
        w.u(message_type, 6);
        w.0.extend(body);
        let bits = w.bits();
        let _ = decode(&bits);
        for start in [0usize, 5, 37, 100, 1000] {
            for len in [0usize, 1, 6, 30, 64, 65, 120] {
                let _ = bits.unsigned(start, len);
                let _ = bits.signed(start, len);
                let _ = bits.text(start, len);
            }
        }
    }

    #[test]
    fn unarmor_never_panics(
        payload in "[ -~]{0,100}",
        fill in 0u8..10,
    ) {
        let _ = unarmor(&payload, fill);
    }

    #[test]
    fn armor_round_trips(body in prop::collection::vec(any::<bool>(), 0..600)) {
        let bits = Bits::from_bits(body);
        let (text, fill) = armor(&bits);
        prop_assert_eq!(unarmor(&text, fill), Ok(bits));
    }
}

#[test]
fn truncate_clears_the_bits_after_the_length() {
    for len in 0..=16 {
        let mut bits = Bits::from_bits([true; 16]);
        bits.truncate(len);
        assert_eq!(bits, Bits::from_bits(vec![true; len]), "{len}");
    }
    // A length at or past the end changes nothing.
    let mut bits = Bits::from_bits([true; 5]);
    bits.truncate(5);
    assert_eq!(bits, Bits::from_bits([true; 5]));
    bits.truncate(9);
    assert_eq!(bits, Bits::from_bits([true; 5]));
}

#[test]
fn signed_at_the_widest_lengths() {
    let ones = Bits::from_bits([true; 64]);
    assert_eq!(ones.signed(0, 63), Some(-1));
    let mut top = vec![true];
    top.extend([false; 62]);
    assert_eq!(Bits::from_bits(top).signed(0, 63), Some(-(1i64 << 62)));
    let mut positive = vec![false];
    positive.extend([true; 62]);
    assert_eq!(
        Bits::from_bits(positive).signed(0, 63),
        Some((1i64 << 62) - 1)
    );
}

// --- SPEC-0023 ----------------------------------------------------------------------------------
//
// Every message is built by `W` from the layouts of the spec's Sources section.

fn bits_of(pattern: &[bool]) -> Bits {
    Bits::from_bits(pattern.iter().copied())
}

#[test]
fn slice_gives_a_part_of_the_message() {
    let bits = bits_of(&[
        true, false, true, true, false, false, true, false, true, true,
    ]);
    assert_eq!(
        bits.slice(2, 5),
        Some(bits_of(&[true, true, false, false, true]))
    );
    assert_eq!(bits.slice(0, 10), Some(bits.clone()));
    assert_eq!(bits.slice(9, 1), Some(bits_of(&[true])));
    assert_eq!(bits.slice(10, 0), Some(Bits::default()));
    assert_eq!(bits.slice(3, 0), Some(Bits::default()));
}

#[test]
fn slice_outside_the_message_is_none() {
    let bits = bits_of(&[true; 10]);
    assert_eq!(bits.slice(0, 11), None);
    assert_eq!(bits.slice(5, 6), None);
    assert_eq!(bits.slice(11, 0), None);
    assert_eq!(bits.slice(usize::MAX, 2), None);
    assert_eq!(bits.slice(2, usize::MAX), None);
}

#[test]
fn slice_is_equal_to_the_same_bits_built_alone() {
    // Bits that are not at a byte boundary, so that the padding of the last byte matters.
    let long: Vec<bool> = (0..40).map(|i| i % 3 == 0).collect();
    let bits = Bits::from_bits(long.iter().copied());
    for start in 0..=40 {
        for len in 0..=(40 - start) {
            assert_eq!(
                bits.slice(start, len),
                Some(Bits::from_bits(long[start..start + len].iter().copied())),
                "{start} {len}"
            );
        }
    }
}

// --- criteria 1 to 3: binary messages -----------------------------------------------------------

fn binary_bits(message_type: u64, data: &[bool]) -> Bits {
    let mut w = W::default();
    header(&mut w, message_type, 2, 366_123_456);
    if message_type == 6 {
        w.u(3, 2).u(235_000_001, 30).u(1, 1).u(0, 1);
    } else {
        w.u(0, 2);
    }
    w.u(200, 10).u(21, 6);
    w.0.extend_from_slice(data);
    w.bits()
}

fn binary(bits: &Bits) -> Binary {
    match decoded(bits) {
        AisMessage::Binary(b) => b,
        other => panic!("expected a binary message, got {other:?}"),
    }
}

#[test]
fn addressed_binary_message_every_field() {
    let data = [true, false, true, true, false, true, false];
    let b = binary(&binary_bits(6, &data));
    assert_eq!(
        b.header,
        Header {
            message_type: 6,
            repeat: 2,
            mmsi: mmsi(366_123_456)
        }
    );
    assert_eq!(
        b.addressed,
        Some(Addressed {
            sequence: 3,
            destination: mmsi(235_000_001),
            retransmit: true
        })
    );
    assert_eq!(b.area_code, 200);
    assert_eq!(b.function, 21);
    assert_eq!(b.data, bits_of(&data));
}

#[test]
fn broadcast_binary_message_every_field() {
    let data = [false, true, true, false, true, true, true, false, true];
    let b = binary(&binary_bits(8, &data));
    assert_eq!(
        b.header,
        Header {
            message_type: 8,
            repeat: 2,
            mmsi: mmsi(366_123_456)
        }
    );
    assert_eq!(b.addressed, None);
    assert_eq!(b.area_code, 200);
    assert_eq!(b.function, 21);
    assert_eq!(b.data, bits_of(&data));
}

#[test]
fn binary_message_fields_at_their_limits() {
    let mut w = W::default();
    header(&mut w, 6, 0, 1);
    w.u(0, 2).u(0, 30).u(0, 1).u(0, 1).u(0x3FF, 10).u(0x3F, 6);
    let b = binary(&w.bits());
    assert_eq!((b.area_code, b.function), (1023, 63));
    assert_eq!(b.addressed.map(|a| a.sequence), Some(0));
    assert_eq!(b.addressed.map(|a| a.retransmit), Some(false));
    assert_eq!(b.data, Bits::default());
}

#[test]
fn binary_message_data_is_kept_whole() {
    // 920 bits is the most the layout has; what is sent beyond is the sender's, and is kept.
    for extra in [0usize, 1, 7, 8, 920, 1000] {
        let data: Vec<bool> = (0..extra).map(|i| i % 5 == 0).collect();
        assert_eq!(
            binary(&binary_bits(6, &data)).data,
            bits_of(&data),
            "{extra}"
        );
        assert_eq!(
            binary(&binary_bits(8, &data)).data,
            bits_of(&data),
            "{extra}"
        );
    }
}

#[test]
fn binary_message_lengths() {
    // Type 6 needs 88 bits, type 8 needs 56.
    for (message_type, minimum) in [(6u64, 88usize), (8, 56)] {
        let full = binary_bits(message_type, &[]);
        assert_eq!(full.len(), minimum);
        for len in 38..minimum {
            let cut = full.slice(0, len).expect("a cut of the message");
            assert_eq!(
                decode(&cut),
                Err(AisError::TooShort {
                    message_type: message_type as u8,
                    bits: len
                }),
                "{message_type} {len}"
            );
        }
        assert!(decode(&full).is_ok());
    }
}

// --- criteria 4 and 5: SAR aircraft -------------------------------------------------------------

struct Nine {
    altitude: u64,
    speed: u64,
    accuracy: bool,
    lon: i64,
    lat: i64,
    course: u64,
    second: u64,
    barometric: bool,
    dte: bool,
    assigned: bool,
    raim: bool,
}

fn nine() -> Nine {
    Nine {
        altitude: 1500,
        speed: 120,
        accuracy: true,
        lon: raw(-122.5, PER_DEGREE),
        lat: raw(47.25, PER_DEGREE),
        course: 2701,
        second: 33,
        barometric: true,
        dte: false,
        assigned: true,
        raim: true,
    }
}

fn nine_bits(n: &Nine) -> Bits {
    let mut w = W::default();
    header(&mut w, 9, 1, 111_232_511);
    w.u(n.altitude, 12)
        .u(n.speed, 10)
        .u(n.accuracy as u64, 1)
        .i(n.lon, 28)
        .i(n.lat, 27)
        .u(n.course, 12)
        .u(n.second, 6)
        .u(n.barometric as u64, 1)
        .u(0, 7)
        .u(n.dte as u64, 1)
        .u(0, 3)
        .u(n.assigned as u64, 1)
        .u(n.raim as u64, 1)
        .u(0, 20);
    assert_eq!(w.len(), 168);
    w.bits()
}

fn sar(bits: &Bits) -> SarAircraft {
    match decoded(bits) {
        AisMessage::SarAircraft(s) => s,
        other => panic!("expected a SAR aircraft report, got {other:?}"),
    }
}

#[test]
fn sar_aircraft_every_field() {
    let s = sar(&nine_bits(&nine()));
    assert_eq!(
        s.header,
        Header {
            message_type: 9,
            repeat: 1,
            mmsi: mmsi(111_232_511)
        }
    );
    assert_eq!(s.header.mmsi.class(), MmsiClass::SarAircraft);
    assert_eq!(s.altitude, Some(1500.0));
    // Whole knots, not tenths.
    assert!(near(s.speed.expect("speed"), 120.0 * KN, 1e-9));
    assert!(s.high_accuracy);
    let (lon, lat) = lon_lat(s.position).expect("position");
    assert!(near(lon, -122.5, 1e-6) && near(lat, 47.25, 1e-6));
    assert!(near(degrees(s.course).expect("course"), 270.1, 1e-9));
    assert_eq!(s.time_stamp, TimeStamp::Second(33));
    assert!(s.barometric_altitude);
    assert!(s.dte_available);
    assert!(s.assigned);
    assert!(s.raim);
}

#[test]
fn sar_aircraft_flags_are_each_their_own_bit() {
    let base = nine();
    let off = sar(&nine_bits(&Nine {
        accuracy: false,
        barometric: false,
        dte: true,
        assigned: false,
        raim: false,
        ..base
    }));
    assert!(!off.high_accuracy);
    assert!(!off.barometric_altitude);
    assert!(!off.dte_available);
    assert!(!off.assigned);
    assert!(!off.raim);
    // One flag at a time, so that no two are swapped.
    let only = |f: fn(&mut Nine)| {
        let mut n = Nine {
            accuracy: false,
            barometric: false,
            dte: true,
            assigned: false,
            raim: false,
            ..nine()
        };
        f(&mut n);
        sar(&nine_bits(&n))
    };
    let s = only(|n| n.accuracy = true);
    assert!(
        s.high_accuracy && !s.barometric_altitude && !s.dte_available && !s.assigned && !s.raim
    );
    let s = only(|n| n.barometric = true);
    assert!(
        !s.high_accuracy && s.barometric_altitude && !s.dte_available && !s.assigned && !s.raim
    );
    let s = only(|n| n.dte = false);
    assert!(
        !s.high_accuracy && !s.barometric_altitude && s.dte_available && !s.assigned && !s.raim
    );
    let s = only(|n| n.assigned = true);
    assert!(
        !s.high_accuracy && !s.barometric_altitude && !s.dte_available && s.assigned && !s.raim
    );
    let s = only(|n| n.raim = true);
    assert!(
        !s.high_accuracy && !s.barometric_altitude && !s.dte_available && !s.assigned && s.raim
    );
}

#[test]
fn sar_aircraft_sentinels_and_limits() {
    let s = sar(&nine_bits(&Nine {
        altitude: 4095,
        speed: 1023,
        lon: 181 * 600_000,
        lat: 91 * 600_000,
        course: 3600,
        second: 60,
        ..nine()
    }));
    assert_eq!(s.altitude, None);
    assert_eq!(s.speed, None);
    assert_eq!(s.position, None);
    assert_eq!(s.course, None);
    assert_eq!(s.time_stamp, TimeStamp::NotAvailable);
    // "or higher" values are kept as sent.
    let s = sar(&nine_bits(&Nine {
        altitude: 4094,
        speed: 1022,
        ..nine()
    }));
    assert_eq!(s.altitude, Some(4094.0));
    assert!(near(s.speed.expect("speed"), 1022.0 * KN, 1e-6));
    let s = sar(&nine_bits(&Nine {
        altitude: 0,
        speed: 0,
        ..nine()
    }));
    assert_eq!(s.altitude, Some(0.0));
    assert_eq!(s.speed, Some(0.0));
    for (second, expected) in [
        (59, TimeStamp::Second(59)),
        (61, TimeStamp::Manual),
        (62, TimeStamp::DeadReckoning),
        (63, TimeStamp::Inoperative),
    ] {
        let s = sar(&nine_bits(&Nine { second, ..nine() }));
        assert_eq!(s.time_stamp, expected, "{second}");
    }
}

#[test]
fn sar_aircraft_one_missing_coordinate_is_no_position() {
    let s = sar(&nine_bits(&Nine {
        lon: 181 * 600_000,
        ..nine()
    }));
    assert_eq!(s.position, None);
    let s = sar(&nine_bits(&Nine {
        lat: 91 * 600_000,
        ..nine()
    }));
    assert_eq!(s.position, None);
}

#[test]
fn sar_aircraft_out_of_range_is_an_error() {
    assert_eq!(
        decode(&nine_bits(&Nine {
            lat: 91 * 600_000 + 1,
            ..nine()
        })),
        Err(AisError::OutOfRange(AisField::Latitude))
    );
    assert_eq!(
        decode(&nine_bits(&Nine {
            lon: 181 * 600_000 + 1,
            ..nine()
        })),
        Err(AisError::OutOfRange(AisField::Longitude))
    );
    assert_eq!(
        decode(&nine_bits(&Nine {
            course: 3601,
            ..nine()
        })),
        Err(AisError::OutOfRange(AisField::Course))
    );
}

#[test]
fn sar_aircraft_length() {
    let full = nine_bits(&nine());
    for len in 38..168 {
        let cut = full.slice(0, len).expect("a cut of the message");
        assert_eq!(
            decode(&cut),
            Err(AisError::TooShort {
                message_type: 9,
                bits: len
            }),
            "{len}"
        );
    }
    let mut longer = W::default();
    longer
        .0
        .extend((0..168).map(|i| full.unsigned(i, 1) == Some(1)));
    longer.u(0xFFFF, 16);
    assert_eq!(decoded(&longer.bits()), decoded(&full));
}

// --- criteria 6 and 7: UTC and date -------------------------------------------------------------

#[test]
fn utc_inquiry_every_field() {
    let mut w = W::default();
    header(&mut w, 10, 3, 366_123_456);
    w.u(0, 2).u(235_000_001, 30).u(0, 2);
    assert_eq!(w.len(), 72);
    match decoded(&w.bits()) {
        AisMessage::UtcInquiry(u) => {
            assert_eq!(
                u.header,
                Header {
                    message_type: 10,
                    repeat: 3,
                    mmsi: mmsi(366_123_456)
                }
            );
            assert_eq!(u.destination, mmsi(235_000_001));
        }
        other => panic!("expected a UTC inquiry, got {other:?}"),
    }
}

#[test]
fn utc_inquiry_length() {
    let mut w = W::default();
    header(&mut w, 10, 0, 1);
    w.u(0, 2).u(5, 30).u(0, 2);
    let full = w.bits();
    for len in 38..72 {
        let cut = full.slice(0, len).expect("a cut of the message");
        assert_eq!(
            decode(&cut),
            Err(AisError::TooShort {
                message_type: 10,
                bits: len
            }),
            "{len}"
        );
    }
}

#[test]
fn utc_response_is_read_as_a_base_station_report() {
    let mut w = W::default();
    header(&mut w, 11, 1, 3_669_702);
    w.u(2026, 14)
        .u(12, 4)
        .u(21, 5)
        .u(20, 5)
        .u(21, 6)
        .u(22, 6)
        .u(1, 1)
        .i(raw(5.5, PER_DEGREE), 28)
        .i(raw(-33.75, PER_DEGREE), 27)
        .u(3, 4)
        .u(0, 10)
        .u(1, 1)
        .u(0, 19);
    assert_eq!(w.len(), 168);
    let b = base_station(&w.bits());
    assert_eq!(b.header.message_type, 11);
    assert_eq!(b.utc.year, Some(2026));
    assert_eq!(b.utc.second, Some(22));
    assert_eq!(b.epfd, Epfd::CombinedGpsGlonass);
    assert!(b.raim);
    // Cut short, it is the same error as for type 4 with its own type number.
    assert_eq!(
        decode(&w.bits().slice(0, 148).expect("148 bits")),
        Err(AisError::TooShort {
            message_type: 11,
            bits: 148
        })
    );
}

// --- criteria 8 to 10: safety text --------------------------------------------------------------

fn addressed_safety_bits(text: &str, chars: usize) -> Bits {
    let mut w = W::default();
    header(&mut w, 12, 1, 366_123_456);
    w.u(2, 2).u(235_000_001, 30).u(1, 1).u(0, 1).t(text, chars);
    w.bits()
}

fn safety_bits(mmsi: u64, text: &str, chars: usize) -> Bits {
    let mut w = W::default();
    header(&mut w, 14, 0, mmsi);
    w.u(0, 2).t(text, chars);
    w.bits()
}

fn addressed_safety(bits: &Bits) -> AddressedSafety {
    match decoded(bits) {
        AisMessage::AddressedSafety(a) => a,
        other => panic!("expected an addressed safety message, got {other:?}"),
    }
}

fn safety(bits: &Bits) -> SafetyBroadcast {
    match decoded(bits) {
        AisMessage::SafetyBroadcast(s) => s,
        other => panic!("expected a safety broadcast, got {other:?}"),
    }
}

#[test]
fn addressed_safety_message_every_field() {
    let a = addressed_safety(&addressed_safety_bits("RCVD YR TEST MSG", 16));
    assert_eq!(
        a.header,
        Header {
            message_type: 12,
            repeat: 1,
            mmsi: mmsi(366_123_456)
        }
    );
    assert_eq!(
        a.addressed,
        Addressed {
            sequence: 2,
            destination: mmsi(235_000_001),
            retransmit: true
        }
    );
    assert_eq!(a.text.as_deref(), Some("RCVD YR TEST MSG"));
}

#[test]
fn addressed_safety_text_limits() {
    // No text at all, and text of only padding or spaces, is `None`.
    assert_eq!(addressed_safety(&addressed_safety_bits("", 0)).text, None);
    assert_eq!(addressed_safety(&addressed_safety_bits("", 5)).text, None);
    assert_eq!(
        addressed_safety(&addressed_safety_bits("   ", 3)).text,
        None
    );
    // Trailing spaces go, spaces inside stay, `@` ends the text.
    assert_eq!(
        addressed_safety(&addressed_safety_bits("A  B  ", 6))
            .text
            .as_deref(),
        Some("A  B")
    );
    assert_eq!(
        addressed_safety(&addressed_safety_bits("AB@CD", 5))
            .text
            .as_deref(),
        Some("AB")
    );
    // 156 characters is the most the layout has; what is sent beyond is not read.
    let full: String = "ABCDEFGH".repeat(20)[..156].to_string();
    assert_eq!(
        addressed_safety(&addressed_safety_bits(&full, 156))
            .text
            .as_deref(),
        Some(full.as_str())
    );
    let longer = format!("{full}XYZ");
    assert_eq!(
        addressed_safety(&addressed_safety_bits(&longer, 159))
            .text
            .as_deref(),
        Some(full.as_str())
    );
}

#[test]
fn addressed_safety_length() {
    let full = addressed_safety_bits("", 0);
    assert_eq!(full.len(), 72);
    for len in 38..72 {
        let cut = full.slice(0, len).expect("a cut of the message");
        assert_eq!(
            decode(&cut),
            Err(AisError::TooShort {
                message_type: 12,
                bits: len
            }),
            "{len}"
        );
    }
}

#[test]
fn safety_broadcast_text() {
    let s = safety(&safety_bits(366_123_456, "GALE WARNING", 12));
    assert_eq!(
        s.header,
        Header {
            message_type: 14,
            repeat: 0,
            mmsi: mmsi(366_123_456)
        }
    );
    assert_eq!(s.text.as_deref(), Some("GALE WARNING"));
    assert_eq!(safety(&safety_bits(1, "", 0)).text, None);
    assert_eq!(safety(&safety_bits(1, "   ", 3)).text, None);
    assert_eq!(
        safety(&safety_bits(1, "A B   ", 6)).text.as_deref(),
        Some("A B")
    );
    assert_eq!(
        safety(&safety_bits(1, "AB@CD", 5)).text.as_deref(),
        Some("AB")
    );
    // 161 characters is the most the layout has.
    let full: String = "ABCDEFGH".repeat(21)[..161].to_string();
    assert_eq!(
        safety(&safety_bits(1, &full, 161)).text.as_deref(),
        Some(full.as_str())
    );
    let longer = format!("{full}XYZ");
    assert_eq!(
        safety(&safety_bits(1, &longer, 164)).text.as_deref(),
        Some(full.as_str())
    );
}

#[test]
fn safety_broadcast_length() {
    let full = safety_bits(1, "", 0);
    assert_eq!(full.len(), 40);
    for len in 38..40 {
        let cut = full.slice(0, len).expect("a cut of the message");
        assert_eq!(
            decode(&cut),
            Err(AisError::TooShort {
                message_type: 14,
                bits: len
            }),
            "{len}"
        );
    }
}

#[test]
fn beacon_state_needs_the_text_of_the_mmsi_s_kind_of_device() {
    let state = |mmsi: u64, text: &str| safety(&safety_bits(mmsi, text, text.len())).beacon_state();
    assert_eq!(state(970_010_001, "SART ACTIVE"), Some(BeaconState::Active));
    assert_eq!(state(970_999_999, "SART TEST"), Some(BeaconState::Test));
    // The text of a ship that is not an AIS-SART is not an AIS-SART.
    assert_eq!(state(366_123_456, "SART ACTIVE"), None);
    assert_eq!(state(972_123_456, "SART ACTIVE"), None);
    assert_eq!(state(974_123_456, "SART TEST"), None);
    assert_eq!(state(0, "SART ACTIVE"), None);
    // Any other text, however close.
    assert_eq!(state(970_010_001, "SART ACTIV"), None);
    assert_eq!(state(970_010_001, "SART ACTIVE NOW PLEASE"), None);
    assert_eq!(state(970_010_001, "ACTIVE"), None);
    assert_eq!(state(970_010_001, "SART  TEST"), None);
    assert_eq!(state(970_010_001, ""), None);
    // Man-overboard devices and EPIRBs have texts of their own (SPEC-0058).
    assert_eq!(state(972_123_456, "MOB ACTIVE"), Some(BeaconState::Active));
    assert_eq!(state(972_123_456, "MOB TEST"), Some(BeaconState::Test));
    assert_eq!(
        state(974_123_456, "EPIRB ACTIVE"),
        Some(BeaconState::Active)
    );
    assert_eq!(state(974_123_456, "EPIRB TEST"), Some(BeaconState::Test));
    assert_eq!(state(970_010_001, "MOB ACTIVE"), None);
    assert_eq!(state(974_123_456, "MOB ACTIVE"), None);
    assert_eq!(state(366_123_456, "EPIRB ACTIVE"), None);
    // Trailing spaces and padding are not part of the text.
    assert_eq!(state(970_010_001, "SART TEST  "), Some(BeaconState::Test));
}

// SPEC-0071: the texts of the latest revision.
#[test]
fn beacon_texts_of_the_latest_revision() {
    use BeaconState::*;
    let state = |mmsi: u64, text: &str| safety(&safety_bits(mmsi, text, text.len())).beacon_state();
    for (mmsi, device) in [
        (970_010_001, "SART"),
        (972_123_456, "MOB"),
        (974_123_456, "EPIRB"),
    ] {
        let words = [
            ("ACTIVE", Active),
            ("TEST", Test),
            ("OFF", Off),
            ("CANCEL", Cancelled),
        ];
        for (word, expected) in words {
            // With and without the start of the serial number.
            for suffix in ["", " A12", " 7 B"] {
                let text = format!("{device} {word}{suffix}");
                let known = suffix != " 7 B" && (device, word) != ("SART", "CANCEL");
                let want = known.then_some(expected);
                assert_eq!(state(mmsi, &text), want, "{text}");
            }
        }
    }
    assert_eq!(state(970_010_001, "SART ACTIVE NOW"), Some(Active));
    for text in ["MOB ACTIVE A1", "MOB ACTIVE A123", "MOB ACTIVEA12", "MOB"] {
        assert_eq!(state(972_123_456, text), None, "{text}");
    }
}

// SPEC-0071: an EPIRB sends its identity in turn with its state.
#[test]
fn epirb_identity() {
    let id = |mmsi: u64, text: &str| {
        let message = safety(&safety_bits(mmsi, text, text.len()));
        assert_eq!(message.beacon_state(), None, "{text}");
        message.epirb_hex_id().map(str::to_owned)
    };
    let short = "9D0A5E3F1C2B4A7";
    let long = "9D0A5E3F1C2B4A79D0A5E3F";
    assert_eq!((short.len(), long.len()), (15, 23));
    for text in [short, long] {
        assert_eq!(id(974_123_456, text).as_deref(), Some(text));
        assert_eq!(id(970_010_001, text), None, "not an EPIRB");
        assert_eq!(id(974_123_456, &text[1..]), None, "a digit is missing");
    }
    assert_eq!(id(974_123_456, "9D0A5E3F1C2B4AG"), None, "not a digit");
    assert_eq!(id(974_123_456, ""), None);
}

// --- criterion 11: DGNSS ------------------------------------------------------------------------

fn dgnss_bits(lon: i64, lat: i64, data: &[bool]) -> Bits {
    let mut w = W::default();
    header(&mut w, 17, 0, 3_669_702);
    w.u(0, 2).i(lon, 18).i(lat, 17).u(0, 5);
    assert_eq!(w.len(), 80);
    w.0.extend_from_slice(data);
    w.bits()
}

fn dgnss(bits: &Bits) -> DgnssBroadcast {
    match decoded(bits) {
        AisMessage::DgnssBroadcast(d) => d,
        other => panic!("expected a DGNSS broadcast, got {other:?}"),
    }
}

#[test]
fn dgnss_broadcast_every_field() {
    let data: Vec<bool> = (0..136).map(|i| i % 7 < 3).collect();
    let d = dgnss(&dgnss_bits(raw(-122.5, 600.0), raw(47.25, 600.0), &data));
    assert_eq!(
        d.header,
        Header {
            message_type: 17,
            repeat: 0,
            mmsi: mmsi(3_669_702)
        }
    );
    let (lon, lat) = lon_lat(d.position).expect("position");
    assert!(near(lon, -122.5, 1e-3) && near(lat, 47.25, 1e-3));
    assert_eq!(d.data, Bits::from_bits(data));
}

#[test]
fn dgnss_service_unavailable_has_no_position_and_no_data() {
    let d = dgnss(&dgnss_bits(181 * 600, 91 * 600, &[]));
    assert_eq!(d.position, None);
    assert_eq!(d.data, Bits::default());
    // The sentinels are 108 600 and 54 600 in the field's unit.
    assert_eq!(181 * 600, 108_600);
    assert_eq!(91 * 600, 54_600);
    // One missing coordinate is no position.
    assert_eq!(dgnss(&dgnss_bits(181 * 600, 0, &[])).position, None);
    assert_eq!(dgnss(&dgnss_bits(0, 91 * 600, &[])).position, None);
}

#[test]
fn dgnss_limits() {
    // 736 bits of data is the most; beyond it is ignored.
    let data: Vec<bool> = (0..736).map(|i| i % 3 == 0).collect();
    assert_eq!(
        dgnss(&dgnss_bits(0, 0, &data)).data,
        Bits::from_bits(data.iter().copied())
    );
    let mut longer = data.clone();
    longer.extend([true; 24]);
    assert_eq!(
        dgnss(&dgnss_bits(0, 0, &longer)).data,
        Bits::from_bits(data)
    );
    // Position at its limits.
    let d = dgnss(&dgnss_bits(180 * 600, -90 * 600, &[]));
    assert_eq!(lon_lat(d.position), Some((180.0, -90.0)));
    let d = dgnss(&dgnss_bits(-179 * 600, 90 * 600, &[]));
    assert_eq!(lon_lat(d.position), Some((-179.0, 90.0)));
    assert_eq!(
        decode(&dgnss_bits(180 * 600 + 1, 0, &[])),
        Err(AisError::OutOfRange(AisField::Longitude))
    );
    assert_eq!(
        decode(&dgnss_bits(0, 90 * 600 + 1, &[])),
        Err(AisError::OutOfRange(AisField::Latitude))
    );
}

#[test]
fn dgnss_length() {
    let full = dgnss_bits(0, 0, &[]);
    for len in 38..80 {
        let cut = full.slice(0, len).expect("a cut of the message");
        assert_eq!(
            decode(&cut),
            Err(AisError::TooShort {
                message_type: 17,
                bits: len
            }),
            "{len}"
        );
    }
}

// --- criterion 13: no panics --------------------------------------------------------------------

#[test]
fn every_new_type_at_every_length_decodes_or_errs() {
    for message_type in [6u64, 8, 9, 10, 11, 12, 14, 17] {
        for len in 0..=1100usize {
            let mut w = W::default();
            w.u(message_type, 6);
            while w.len() < len {
                let at = w.len() as u64;
                w.u(at.wrapping_mul(2_654_435_761) >> 7 & 1, 1);
            }
            let bits = w.bits().slice(0, len).expect("a prefix");
            let _ = decode(&bits);
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn slice_never_panics(
        body in prop::collection::vec(any::<bool>(), 0..300),
        start in 0usize..400,
        len in 0usize..400,
    ) {
        let bits = Bits::from_bits(body.clone());
        let slice = bits.slice(start, len);
        prop_assert_eq!(slice.is_some(), start + len <= body.len());
        if let Some(slice) = slice {
            prop_assert_eq!(slice, Bits::from_bits(body[start..start + len].iter().copied()));
        }
    }
}

// --- SPEC-0058: the remaining types, on real sentences -------------------------------------------
//
// The sentences are from gpsd's `test/sample.aivdm` and the expected values are what gpsd decodes
// from them (BSD-2-Clause, see `third-party-data/gpsd/`).

/// Decodes a payload given with its fill bits.
fn real(payload: &str, fill: u8) -> AisMessage {
    let bits = unarmor(payload, fill).expect("a payload");
    decode(&bits).expect("a message")
}

fn station(mmsi: u32) -> Mmsi {
    Mmsi(mmsi)
}

#[test]
fn acknowledgements_types_7_and_13() {
    let AisMessage::Acknowledge(a) = real("702R5`hwCjq8", 0) else {
        panic!("type 7");
    };
    assert_eq!(a.header.message_type, 7);
    assert_eq!(a.acknowledged.len(), 1);
    assert_eq!(a.acknowledged[0].station, station(265_538_450));
    let AisMessage::Acknowledge(a) = real("7IiQ4T`UjA9lC;b:M<MWE@", 4) else {
        panic!("type 7");
    };
    let stations: Vec<u32> = a.acknowledged.iter().map(|x| x.station.0).collect();
    // 128 bits: the third station is cut short. It is not reported (gpsd pads it with zeros).
    assert_eq!(stations, [158_483_613, 321_823_389]);
    let AisMessage::Acknowledge(a) = real("=39UOj0jFs9R", 0) else {
        panic!("type 13");
    };
    assert_eq!(a.header.message_type, 13);
    assert_eq!(a.acknowledged[0].station, station(211_217_560));
}

#[test]
fn interrogation_type_15() {
    let requests = |payload: &str, fill: u8| match real(payload, fill) {
        AisMessage::Interrogation(i) => i
            .requests
            .iter()
            .map(|r| (r.station.0, r.message_type, r.slot_offset))
            .collect::<Vec<_>>(),
        other => panic!("type 15: {other:?}"),
    };
    assert_eq!(requests("?5OP=l00052HD00", 2), [(5158, 5, 0)]);
    assert_eq!(
        requests("?h3Ovn1GP<K0<P@59a0", 2),
        [(367_014_320, 3, 516), (367_014_320, 5, 617)]
    );
    assert_eq!(
        requests("?39a?2PjKFFPD01o:Gq1igvp2<3w", 0),
        [
            (211_507_560, 5, 0),
            (211_507_560, 55, 663),
            (605_843_451, 32, 560)
        ]
    );
}

#[test]
fn assignment_type_16() {
    let assignments = |payload: &str| match real(payload, 0) {
        AisMessage::AssignmentCommand(a) => a
            .assignments
            .iter()
            .map(|x| (x.station.0, x.offset, x.increment))
            .collect::<Vec<_>>(),
        other => panic!("type 16: {other:?}"),
    };
    assert_eq!(assignments("@01uEO@mMk7P<P00"), [(224_251_000, 200, 0)]);
    assert_eq!(
        assignments("@6STUk004lQ206bCKNOBAb6SJ@5s"),
        [(315_920, 2049, 681), (230_137_673, 424, 419)]
    );
}

#[test]
fn link_management_type_20() {
    let reservations = |payload: &str, fill: u8| match real(payload, fill) {
        AisMessage::LinkManagement(m) => m
            .reservations
            .iter()
            .map(|r| (r.offset, r.slots, r.timeout_minutes, r.increment))
            .collect::<Vec<_>>(),
        other => panic!("type 20: {other:?}"),
    };
    assert_eq!(reservations("Dh3OvjB8IN>4", 0), [(2182, 5, 7, 225)]);
    assert_eq!(
        reservations("D030p8@2tN?b<`O6DmQO6D0", 2),
        [(47, 1, 7, 250), (2250, 1, 7, 1125), (856, 5, 7, 1125)]
    );
}

fn lat_lon(position: Position) -> (f64, f64) {
    (position.latitude_degrees(), position.longitude_degrees())
}

fn close((lat, lon): (f64, f64), (want_lat, want_lon): (f64, f64)) {
    assert!(
        (lat - want_lat).abs() < 1e-5 && (lon - want_lon).abs() < 1e-5,
        "{lat} {lon}, wanted {want_lat} {want_lon}"
    );
}

#[test]
fn channel_management_type_22() {
    let AisMessage::ChannelManagement(c) = real("F030ot22N2P6aoQbhe4736L20000", 0) else {
        panic!("type 22");
    };
    assert_eq!((c.channel_a, c.channel_b, c.tx_rx), (2087, 2088, 0));
    assert!(c.high_power && !c.narrow_band_a && !c.narrow_band_b);
    assert_eq!(c.transition_zone, 4);
    let ChannelTarget::Area(Some(area)) = c.target else {
        panic!("an area: {:?}", c.target);
    };
    close(lat_lon(area.north_east), (45.55, -73.5));
    close(lat_lon(area.south_west), (42.333_333, -80.166_667));
    let AisMessage::ChannelManagement(c) = real("F@@W>gOP00PH=JrN9l000?wB2HH;", 0) else {
        panic!("type 22");
    };
    assert_eq!(
        c.target,
        ChannelTarget::Stations([station(28_144_881), station(268_435_519)])
    );
    assert!(!c.high_power);
}

#[test]
fn group_assignment_type_23() {
    let AisMessage::GroupAssignment(g) = real("G02:Kn01R`sn@291nj600000900", 2) else {
        panic!("type 23");
    };
    let area = g.area.expect("area");
    close(lat_lon(area.north_east), (51.07, 2.63));
    close(lat_lon(area.south_west), (50.68, 1.826_667));
    assert_eq!(
        (
            g.station_type,
            g.ship_type,
            g.tx_rx,
            g.interval,
            g.quiet_minutes
        ),
        (6, 0, 0, 9, 0)
    );
}

#[test]
fn slot_binary_types_25_and_26() {
    let slot = |payload: &str, fill: u8| match real(payload, fill) {
        AisMessage::SlotBinary(m) => m,
        other => panic!("type 25 or 26: {other:?}"),
    };
    // Addressed, with two spare bits after the destination.
    let m = slot("I6SWo?8P00a3PKpEKEVj0?vNP<65", 0);
    assert_eq!(m.destination, Some(station(134_218_384)));
    assert_eq!((m.application, m.radio_status), (None, None));
    assert_eq!(m.data.len(), 96);
    // Broadcast with an application id: area code 2, function 6.
    let m = slot("I8IRGB40QPPa0:<HP::V=gwv0l48", 0);
    assert_eq!((m.destination, m.application), (None, Some((2, 6))));
    assert_eq!(m.data.len(), 112);
    let m = slot("I6SWVNP001a3P8FEKNf=Qb0@00S8", 0);
    assert_eq!((m.destination, m.application), (None, None));
    assert_eq!(m.data.len(), 128);
    // Type 26 ends with the radio status.
    let m = slot("JB3R0GO7p>vQL8tjw0b5hqpd0706kh9d3lR2vbl0400", 2);
    assert_eq!(m.header.message_type, 26);
    assert_eq!(m.destination, Some(station(838_351_848)));
    assert_eq!(m.application, Some((450, 15)));
    assert_eq!(m.radio_status, Some(4096));
    // Four spare bits come before it, and are not data.
    assert_eq!(m.data.len(), 256 - 72 - 16 - 4 - 20);
    let m = slot("J4qrtbSov`t", 2);
    assert_eq!((m.radio_status, m.data.len()), (Some(522_895), 0));
}

#[test]
fn remaining_types_too_short() {
    for (first, bits) in [
        (7u64, 69),
        (15, 87),
        (16, 95),
        (20, 69),
        (22, 144),
        (23, 153),
        (25, 39),
        (26, 59),
        (28, 167),
    ] {
        let mut w = W::default();
        w.u(first, 6);
        for _ in 6..bits {
            w.u(0, 1);
        }
        let got = decode(&Bits::from_bits(w.0.clone()));
        assert!(
            matches!(got, Err(AisError::TooShort { .. })),
            "type {first} with {bits} bits: {got:?}"
        );
    }
}

// --- SPEC-0061: type 28 --------------------------------------------------------------------------

/// A type 28 with the given extent type, dimensions, station and status.
fn slot_aid_bits(kind: u64, a: u64, b: u64, station: u64, status: u64) -> Bits {
    let mut w = W::default();
    header(&mut w, 28, 1, 993_672_077);
    w.u(20, 6)
        .i(raw(-122.375, PER_DEGREE), 28)
        .i(raw(37.75, PER_DEGREE), 27)
        .u(2, 2)
        .u(station, 3)
        .u(39, 7)
        .u(131_071, 17)
        .u(kind, 4)
        .u(a, 9)
        .u(b, 11)
        .u(0, 1)
        .u(1, 1)
        .u(status, 4)
        .u(0xA5, 8)
        .u(1, 1)
        .u(0, 1);
    assert_eq!(w.len(), 168);
    w.bits()
}

fn slot_aid(bits: &Bits) -> SlotAidToNavigation {
    match decoded(bits) {
        AisMessage::SlotAidToNavigation(a) => a,
        other => panic!("expected a type 28, got {other:?}"),
    }
}

fn extent(kind: u64, a: u64, b: u64) -> AidExtent {
    slot_aid(&slot_aid_bits(kind, a, b, 0, 0)).extent
}

#[test]
fn slot_aid_every_field() {
    let a = slot_aid(&slot_aid_bits(1, 42, 1337, 5, 6));
    assert_eq!((a.header.message_type, a.header.repeat), (28, 1));
    assert_eq!(a.header.mmsi, mmsi(993_672_077));
    assert_eq!(a.time_stamp, TimeStamp::Second(20));
    let position = a.position.unwrap();
    assert!((position.latitude_degrees() - 37.75).abs() < 1e-6);
    assert!((position.longitude_degrees() + 122.375).abs() < 1e-6);
    assert_eq!(a.restricted_use, 2);
    assert_eq!(
        (a.station, a.status),
        (AidStation::Mobile, AidStatus::Adrift)
    );
    assert_eq!(aid_type_name(a.aid_type), Some("Navigation hazard"));
    assert_eq!(a.resource_number, Some(131_071));
    assert_eq!((a.more_extents, a.charted), (false, true));
    // The spare bit before it is set; the flag is not.
    assert_eq!((a.status_bits, a.authenticated), (0xA5, false));
}

/// pyais's own example (MIT licence): an encoder that is not ours.
#[test]
fn slot_aid_written_by_another_program() {
    let AisMessage::SlotAidToNavigation(a) = real("L1mg=5@@G:uk?S:I0@ph>A5E>L@1", 0) else {
        panic!("a type 28");
    };
    assert_eq!(a.header.mmsi, mmsi(123_456_789));
    assert_eq!(a.time_stamp, TimeStamp::Second(1));
    let position = a.position.unwrap();
    assert!((position.longitude_degrees() - 10.123_712).abs() < 2e-6);
    assert!((position.latitude_degrees() - 54.349_133).abs() < 2e-6);
    assert_eq!((a.restricted_use, a.station), (0, AidStation::Fixed));
    assert_eq!((a.aid_type, a.resource_number), (7, Some(12_345)));
    assert_eq!(
        a.extent,
        AidExtent::Structure {
            radius: Some(42.0),
            height: Some(133.7)
        }
    );
    assert!(a.more_extents && a.charted && a.authenticated);
    assert_eq!((a.status, a.status_bits), (AidStatus::OnStation, 0));
}

#[test]
fn slot_aid_defaults_are_absent() {
    let mut w = W::default();
    header(&mut w, 28, 0, 1);
    w.u(60, 6).i(181 * 600_000, 28).i(91 * 600_000, 27);
    while w.len() < 168 {
        w.u(0, 1);
    }
    let a = slot_aid(&w.bits());
    assert_eq!(a.time_stamp, TimeStamp::NotAvailable);
    assert_eq!((a.position, a.resource_number), (None, None));
    assert_eq!(
        (a.station, a.status),
        (AidStation::Floating, AidStatus::OnStation)
    );
    assert_eq!(
        a.extent,
        AidExtent::Raw {
            kind: 0,
            a: 0,
            b: 0
        }
    );
}

#[test]
fn slot_aid_stations_and_statuses() {
    let stations = [
        AidStation::Floating,
        AidStation::Fixed,
        AidStation::SyntheticPredicted,
        AidStation::SyntheticMonitored,
        AidStation::Virtual,
        AidStation::Mobile,
        AidStation::Reserved(6),
        AidStation::Reserved(7),
    ];
    for (code, expected) in (0u64..).zip(stations) {
        assert_eq!(slot_aid(&slot_aid_bits(0, 0, 0, code, 0)).station, expected);
    }
    let statuses = [
        AidStatus::OnStation,
        AidStatus::OnStation,
        AidStatus::NotProperlyVisible,
        AidStatus::IntendedPosition,
        AidStatus::OffStationUnknown,
        AidStatus::OffStation,
        AidStatus::Adrift,
        AidStatus::Removed,
        AidStatus::Temporary,
        AidStatus::UnmarkedHazard,
        AidStatus::UnmarkedObstruction,
        AidStatus::Reserved(11),
        AidStatus::Reserved(12),
        AidStatus::Reserved(13),
        AidStatus::Reserved(14),
        AidStatus::Reserved(15),
    ];
    for (code, expected) in (0u64..).zip(statuses) {
        assert_eq!(slot_aid(&slot_aid_bits(0, 0, 0, 0, code)).status, expected);
    }
}

#[test]
fn slot_aid_sizes_and_areas() {
    let structure = |radius, height| AidExtent::Structure { radius, height };
    assert_eq!(extent(1, 0, 0), structure(None, None));
    assert_eq!(extent(1, 511, 2047), structure(Some(511.0), Some(204.7)));
    let swing = |radius| AidExtent::SwingCircle { radius };
    assert_eq!(extent(2, 0, 0), swing(None));
    assert_eq!(extent(2, 5, 42), swing(Some(542.0)));
    assert_eq!(extent(2, 511, 100), swing(Some(51_200.0)));
    let corner = |number, lines| AidExtent::PolygonCorner { number, lines };
    assert_eq!(extent(4, 0, 5), corner(0, 5));
    assert_eq!(extent(4, 8, 8), corner(8, 8));
    let circle = |radius| AidExtent::Circle { radius };
    assert_eq!(extent(5, 0, 0), circle(None));
    assert_eq!(extent(5, 99, 2047), circle(Some(204_799.0)));
}

#[test]
fn slot_aid_movement() {
    let moving = |a, b| match extent(3, a, b) {
        AidExtent::Movement { course, speed } => (course, speed),
        other => panic!("a movement: {other:?}"),
    };
    let (course, speed) = moving(359, 59);
    let AidCourse::Course(angle) = course else {
        panic!("a course: {course:?}");
    };
    assert!((angle.degrees() - 359.0).abs() < 1e-9);
    assert!((speed.unwrap() - 59.0 * 1852.0 / 3600.0).abs() < 1e-9);
    assert_eq!(moving(0, 0).1, Some(0.0));
    for (code, expected) in [
        (360, AidCourse::Unreported),
        (361, AidCourse::HeldOnStation),
        (362, AidCourse::Adrift),
        (363, AidCourse::Tethered),
        (364, AidCourse::Unknown),
    ] {
        assert_eq!(moving(code, 60), (expected, None));
    }
}

#[test]
fn slot_aid_lines() {
    for (kind, expected, step) in [
        (6, AidLineKind::FromPosition, 10.0),
        (7, AidLineKind::SectorSide, 10.0),
        (8, AidLineKind::ThroughPosition, 10.0),
        (9, AidLineKind::QuadrilateralSide, 10.0),
        (10, AidLineKind::FromPosition, 200.0),
        (11, AidLineKind::SectorSide, 200.0),
        (12, AidLineKind::ThroughPosition, 200.0),
        (13, AidLineKind::QuadrilateralSide, 200.0),
    ] {
        for (b, length) in [(0, None), (2047, Some(2047.0 * step))] {
            assert_eq!(
                extent(kind, 359, b),
                AidExtent::Line {
                    kind: expected,
                    bearing: Angle::from_degrees(359.0),
                    length
                },
                "type {kind}"
            );
        }
    }
}

/// A reserved value is never read as a size, a course or a direction.
#[test]
fn slot_aid_reserved_extents_are_kept_as_sent() {
    let mut cases = vec![
        (0, 3, 4),
        (2, 5, 101),
        (3, 365, 0),
        (3, 0, 61),
        (4, 9, 1),
        (4, 1, 9),
        (5, 100, 1),
        (14, 1, 1),
        (15, 1, 1),
    ];
    cases.extend((6..=13).map(|kind| (kind, 360, 1)));
    for (kind, a, b) in cases {
        assert_eq!(
            extent(kind, a, b),
            AidExtent::Raw {
                kind: kind as u8,
                a: a as u16,
                b: b as u16
            }
        );
    }
}

#[test]
fn aid_type_names_of_the_latest_revision() {
    assert_eq!(aid_type_name(4), Some("Emergency wreck marking buoy"));
    assert_eq!(aid_type_name(3), Some("Fixed structure"));
    let mobile = [
        "Ocean data acquisition system",
        "Water sampling or monitoring equipment",
        "Research equipment",
        "Towed cable, pipe or semi-submerged object marker",
        "Towed vessel or object",
        "Flotsam marker, large",
        "Flotsam marker, small",
        "Navigation hazard",
        "Synthetic target marker",
        "Protected species marker",
        "Military operation target marker",
        "Dangerous object",
        "Pollution spill marker",
        "Search and rescue datum mark",
        "Datum mark",
        "Operating underwater (at times)",
        "Underwater operations marker",
        "Military operation or restricted area",
        "Dynamic area",
    ];
    for (code, name) in (32u8..=50).zip(mobile) {
        assert_eq!(aid_type_name(code), Some(name), "{code}");
    }
    assert_eq!(aid_type_name(51), None);
    assert_eq!(aid_type_name(127), None);
}

// SPEC-0071: only four bits after the last whole byte are spare.
#[test]
fn slot_binary_type_26_without_spare_bits_keeps_its_data() {
    for (data, kept) in [(8, 8), (12, 8), (13, 13), (16, 16), (20, 16)] {
        let mut w = W::default();
        header(&mut w, 26, 0, 1);
        w.u(0, 2).u((1 << data) - 1, data).u(0x1_2345, 20);
        let AisMessage::SlotBinary(m) = decoded(&w.bits()) else {
            panic!("type 26");
        };
        assert_eq!(m.data.len(), kept, "{data}");
        assert_eq!(m.radio_status, Some(0x1_2345), "{data}");
    }
}

// SPEC-0071: every name of Table 51, and nothing for the other codes.
#[test]
fn ship_type_names() {
    let names = [
        (1, "Research vessel"),
        (2, "Training vessel"),
        (3, "Government ship"),
        (4, "Icebreaker"),
        (5, "Buoy tender"),
        (6, "Cable layer"),
        (7, "Pipe layer"),
        (9, "Special purpose ship"),
        (11, "Floating production and storage vessel"),
        (12, "Fish factory ship"),
        (13, "Fish farm support vessel"),
        (14, "Offshore support vessel"),
        (17, "Construction vessel"),
        (18, "Crew boat"),
        (19, "Support vessel"),
        (20, "Wing-in-ground craft"),
        (21, "Wing-in-ground craft, dangerous cargo X"),
        (22, "Wing-in-ground craft, dangerous cargo Y"),
        (23, "Wing-in-ground craft, dangerous cargo Z"),
        (24, "Wing-in-ground craft, dangerous cargo OS"),
        (29, "Wing-in-ground craft"),
        (30, "Fishing vessel"),
        (31, "Towing"),
        (32, "Towing, long or wide tow"),
        (33, "Dredger"),
        (34, "Diving vessel"),
        (35, "Warship or naval auxiliary"),
        (36, "Sailing vessel"),
        (37, "Pleasure motor craft"),
        (38, "Trawler"),
        (39, "Patrol vessel"),
        (40, "High-speed craft"),
        (41, "High-speed craft, dangerous cargo X"),
        (42, "High-speed craft, dangerous cargo Y"),
        (43, "High-speed craft, dangerous cargo Z"),
        (44, "High-speed craft, dangerous cargo OS"),
        (45, "High-speed craft, passengers"),
        (46, "High-speed craft, ro-ro"),
        (49, "High-speed craft"),
        (50, "Pilot vessel"),
        (51, "Search and rescue vessel"),
        (52, "Tug"),
        (53, "Port or fish tender"),
        (54, "Anti-pollution or firefighting vessel"),
        (55, "Law enforcement vessel"),
        (56, "Local vessel"),
        (57, "Local vessel"),
        (58, "Medical transport"),
        (59, "Ship of a State not party to an armed conflict"),
        (60, "Passenger ship"),
        (61, "Passenger ship, dangerous cargo X"),
        (62, "Passenger ship, dangerous cargo Y"),
        (63, "Passenger ship, dangerous cargo Z"),
        (64, "Passenger ship, dangerous cargo OS"),
        (65, "Passenger ship, cruise"),
        (66, "Passenger ship, ferry"),
        (67, "Passenger ship, excursion"),
        (69, "Passenger ship"),
        (70, "Cargo ship"),
        (71, "Cargo ship, dangerous cargo X"),
        (72, "Cargo ship, dangerous cargo Y"),
        (73, "Cargo ship, dangerous cargo Z"),
        (74, "Cargo ship, dangerous cargo OS"),
        (75, "Cargo ship, bulk carrier"),
        (76, "Cargo ship, container ship"),
        (77, "Cargo ship, ro-ro"),
        (78, "Cargo ship, landing craft"),
        (79, "Cargo ship"),
        (80, "Tanker"),
        (81, "Tanker, dangerous cargo X"),
        (82, "Tanker, dangerous cargo Y"),
        (83, "Tanker, dangerous cargo Z"),
        (84, "Tanker, dangerous cargo OS"),
        (85, "Tanker, no dangerous cargo"),
        (86, "Integrated tug and tank barge"),
        (89, "Tanker"),
        (90, "Other ship"),
        (91, "Other ship, dangerous cargo X"),
        (92, "Other ship, dangerous cargo Y"),
        (93, "Other ship, dangerous cargo Z"),
        (94, "Other ship, dangerous cargo OS"),
        (99, "Other ship"),
    ];
    for code in 0..=u8::MAX {
        let name = names
            .iter()
            .find(|(c, _)| *c == code)
            .map(|(_, name)| *name);
        assert_eq!(ship_type_name(code), name, "{code}");
    }
}
