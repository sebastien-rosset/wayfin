//! Tests for SPEC-0024 criteria 1 to 4 (identifier and frame).
//!
//! Written before the implementation: they fail against the stubs by design.

use proptest::prelude::*;

use super::*;

fn id(raw: u32) -> CanId {
    CanId::new(raw).expect("a 29-bit identifier")
}

// --- criterion 1 --------------------------------------------------------------------------------

#[test]
fn identifiers_are_29_bits() {
    assert_eq!(CanId::new(0).map(CanId::raw), Some(0));
    assert_eq!(CanId::new(1).map(CanId::raw), Some(1));
    assert_eq!(CanId::new(0x1FFF_FFFF).map(CanId::raw), Some(0x1FFF_FFFF));
    assert_eq!(CanId::new(0x2000_0000), None);
    assert_eq!(CanId::new(0x8000_0000), None);
    assert_eq!(CanId::new(u32::MAX), None);
    assert_eq!(CanId::MAX, 0x1FFF_FFFF);
}

// --- criterion 2 --------------------------------------------------------------------------------

#[test]
fn a_broadcast_identifier_is_read_into_its_fields() {
    let c = id(0x15F8_0103);
    assert_eq!(c.priority(), 5);
    assert_eq!(c.pgn(), 129_025);
    assert_eq!(c.source(), 3);
    assert_eq!(c.destination(), None);

    let c = id(0x19F5_1323);
    assert_eq!(c.priority(), 6);
    assert_eq!(c.pgn(), 128_275);
    assert_eq!(c.source(), 0x23);
    assert_eq!(c.destination(), None);
}

#[test]
fn an_addressed_identifier_has_its_destination_out_of_the_pgn() {
    let c = id(0x18EE_FF23);
    assert_eq!(c.priority(), 6);
    assert_eq!(c.pgn(), 60_928);
    assert_eq!(c.source(), 0x23);
    assert_eq!(c.destination(), Some(255));

    let c = id(0x18EA_0523);
    assert_eq!(c.priority(), 6);
    assert_eq!(c.pgn(), 59_904);
    assert_eq!(c.source(), 0x23);
    assert_eq!(c.destination(), Some(5));
}

#[test]
fn the_pdu_format_240_is_the_first_broadcast_one() {
    // PF 239 is addressed, PF 240 is broadcast.
    let addressed = id(0x00EF_3402);
    assert_eq!(addressed.pgn(), 0xEF00);
    assert_eq!(addressed.destination(), Some(0x34));
    let broadcast = id(0x00F0_3402);
    assert_eq!(broadcast.pgn(), 0xF034);
    assert_eq!(broadcast.destination(), None);
}

#[test]
fn every_field_comes_from_its_own_bits() {
    // Priority alone.
    for p in 0..8u32 {
        let c = id(p << 26);
        assert_eq!(c.priority(), p as u8);
        assert_eq!((c.pgn(), c.source()), (0, 0));
    }
    // The reserved bit and the data page are in the PGN.
    assert_eq!(id(1 << 25).pgn(), 0x20000);
    assert_eq!(id(1 << 24).pgn(), 0x10000);
    // Source alone.
    assert_eq!(id(0xAB).source(), 0xAB);
    assert_eq!(id(0xAB).pgn(), 0);
    // The most of each.
    let c = id(0x1FFF_FFFF);
    assert_eq!(c.priority(), 7);
    assert_eq!(c.pgn(), 0x3FFFF);
    assert_eq!(c.source(), 255);
    assert_eq!(c.destination(), None);
}

// --- criterion 3 --------------------------------------------------------------------------------

#[test]
fn from_parts_builds_the_identifiers_above() {
    assert_eq!(
        CanId::from_parts(5, 129_025, 3, None),
        Some(id(0x15F8_0103))
    );
    assert_eq!(
        CanId::from_parts(6, 128_275, 0x23, None),
        Some(id(0x19F5_1323))
    );
    assert_eq!(
        CanId::from_parts(6, 60_928, 0x23, Some(255)),
        Some(id(0x18EE_FF23))
    );
    assert_eq!(
        CanId::from_parts(6, 59_904, 0x23, Some(5)),
        Some(id(0x18EA_0523))
    );
}

#[test]
fn from_parts_refuses_what_has_no_identifier() {
    // Priority and PGN out of range.
    assert_eq!(CanId::from_parts(8, 129_025, 0, None), None);
    assert_eq!(CanId::from_parts(7, 0x40000, 0, None), None);
    assert!(CanId::from_parts(7, 0x3FFFF, 0, None).is_some());
    // An addressed PGN with its low byte set.
    assert_eq!(CanId::from_parts(6, 60_929, 0, Some(1)), None);
    // A broadcast PGN with a destination.
    assert_eq!(CanId::from_parts(6, 129_025, 0, Some(1)), None);
}

#[test]
fn from_parts_defaults_an_addressed_destination_to_every_device() {
    assert_eq!(
        CanId::from_parts(6, 60_928, 1, None),
        CanId::from_parts(6, 60_928, 1, Some(255))
    );
    assert_eq!(
        CanId::from_parts(6, 60_928, 1, None).map(CanId::destination),
        Some(Some(255))
    );
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2048))]

    #[test]
    fn the_parts_of_an_identifier_build_it_again(raw in 0u32..=CanId::MAX) {
        let c = id(raw);
        prop_assert_eq!(
            CanId::from_parts(c.priority(), c.pgn(), c.source(), c.destination()),
            Some(c)
        );
    }

    #[test]
    fn identifiers_never_panic(raw in any::<u32>()) {
        if let Some(c) = CanId::new(raw) {
            let _ = (c.priority(), c.pgn(), c.source(), c.destination());
        }
    }
}

// --- criterion 4 --------------------------------------------------------------------------------

#[test]
fn a_frame_keeps_up_to_eight_bytes() {
    let c = id(0x19F5_1323);
    for len in 0..=8usize {
        let data: Vec<u8> = (0..len as u8).map(|b| b + 1).collect();
        let f = Frame::new(c, &data).expect("a frame");
        assert_eq!(f.id(), c);
        assert_eq!(f.data(), data.as_slice());
    }
    assert_eq!(Frame::new(c, &[0; 9]), None);
    assert_eq!(Frame::new(c, &[0; 64]), None);
}

#[test]
fn frames_of_different_lengths_are_different() {
    let c = id(1);
    // The unused bytes of the array do not count.
    assert_ne!(Frame::new(c, &[1, 0]), Frame::new(c, &[1]));
    assert_eq!(Frame::new(c, &[1, 2]), Frame::new(c, &[1, 2]));
}
