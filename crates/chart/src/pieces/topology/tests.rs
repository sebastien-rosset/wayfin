//! SPEC-0272, criteria 1 and 6.

#![allow(clippy::unwrap_used)]

use proptest::prelude::*;

use super::{EdgeRef, decode_runs, encode_runs};

fn used(edge: u32, flags: u8) -> EdgeRef {
    EdgeRef {
        edge,
        reversed: flags & 1 != 0,
        data_limit: flags & 2 != 0,
        masked: flags & 4 != 0,
    }
}

/// SPEC-0272, criterion 1: each use keeps its edge, direction and flags.
#[test]
fn runs_are_read_as_they_were_written() {
    let runs = vec![
        (0..8)
            .map(|flags| used(u32::from(flags) * 1000, flags))
            .collect(),
        Vec::new(),
        vec![used(u32::MAX, 5)],
    ];
    assert_eq!(decode_runs(&encode_runs(&runs)), Some(runs));
}

/// SPEC-0272, criterion 6.
#[test]
fn damaged_runs_are_refused() {
    let good = encode_runs(&[vec![used(3, 1)]]);
    for end in 0..good.len() {
        assert_eq!(decode_runs(&good[..end]), None, "{end}");
    }
    let mut long = good.clone();
    long.push(0);
    assert_eq!(decode_runs(&long), None);
    let mut flags = good;
    *flags.last_mut().unwrap() = 8;
    assert_eq!(decode_runs(&flags), None);
}

proptest! {
    /// SPEC-0272, criterion 6.
    #[test]
    fn any_bytes_are_read_without_a_panic(bytes in prop::collection::vec(any::<u8>(), 0..64)) {
        let _ = decode_runs(&bytes);
    }
}
