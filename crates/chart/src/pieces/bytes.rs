//! A shape as bytes.

use super::Shape;

/// The shape as bytes.
#[must_use]
pub fn encode(_shape: &Shape) -> Vec<u8> {
    Vec::new()
}

/// The shape of the bytes, if they are one.
#[must_use]
pub fn decode(_bytes: &[u8]) -> Option<Shape> {
    None
}
