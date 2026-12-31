use proptest::prelude::*;

use super::{Chunk, TILE};

/// SPEC-0220, criterion 2: a value comes back within one part in 65,534 of the range, and a point
/// without one stays without.
fn check(values: &[Option<f32>]) {
    let chunk = Chunk::pack(values);
    let finite: Vec<f64> = values
        .iter()
        .flatten()
        .filter(|v| v.is_finite())
        .map(|&v| f64::from(v))
        .collect();
    let low = finite.iter().copied().fold(f64::INFINITY, f64::min);
    let high = finite.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let allowed = (high - low) / 65_534.0;
    for (index, value) in values.iter().enumerate() {
        let got = chunk.value(index);
        match value.filter(|v| v.is_finite()) {
            None => assert_eq!(got, None, "point {index}"),
            Some(v) => {
                let v = f64::from(v);
                let got = got.unwrap_or(f64::NAN);
                assert!((got - v).abs() <= allowed, "point {index}: {got} {v}");
            }
        }
    }
}

/// SPEC-0220, criterion 2: a whole tile, with its largest and smallest values kept.
#[test]
fn a_full_tile_comes_back_within_its_precision() {
    let values: Vec<Option<f32>> = (0..TILE * TILE)
        .map(|i| (i % 7 != 0).then_some(99_000.0 + i as f32 * 0.5))
        .collect();
    check(&values);
}

/// SPEC-0220, criterion 2: values that are all the same come back exactly.
#[test]
fn a_constant_chunk_is_exact() {
    check(&[Some(12.5), None, Some(12.5)]);
}

/// SPEC-0220, criterion 2: no value, and values that are not finite, are missing.
#[test]
fn what_is_not_a_number_is_missing() {
    check(&[None, None]);
    check(&[Some(f32::NAN), Some(f32::INFINITY), Some(f32::NEG_INFINITY)]);
    check(&[Some(f32::NAN), Some(1.0), None, Some(3.0)]);
}

/// SPEC-0220, criterion 2: the widest range a 32-bit float has.
#[test]
fn the_widest_range_does_not_overflow() {
    check(&[Some(f32::MIN), Some(0.0), Some(f32::MAX)]);
}

/// SPEC-0220, criterion 2: an empty chunk, a point beyond it and damaged codes give nothing.
#[test]
fn there_is_nothing_outside_a_chunk() {
    assert_eq!(Chunk::pack(&[]).value(0), None);
    let mut chunk = Chunk::pack(&[Some(1.0), Some(2.0)]);
    assert!(chunk.value(1).is_some());
    for index in [2, usize::MAX / 2, usize::MAX] {
        assert_eq!(chunk.value(index), None);
    }
    chunk.codes.pop();
    assert_eq!(chunk.value(1), None);
}

proptest! {
    /// SPEC-0220, criterion 2.
    #[test]
    fn any_values_come_back_within_the_precision(
        values in prop::collection::vec(
            prop::option::of(prop_oneof![
                -1000.0..1000.0_f32,
                90_000.0..110_000.0_f32,
                prop::num::f32::ANY,
            ]),
            0..300,
        ),
    ) {
        check(&values);
    }
}
