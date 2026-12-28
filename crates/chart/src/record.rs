//! What the chart store keeps of a feature besides its class and pieces (SPEC-0187).

#[cfg(test)]
mod tests;

use crate::model::{Attribute, Code, FeatureId, Link, Quality, Values};

/// A feature without its geometry.
#[derive(Debug, Clone, PartialEq)]
pub struct Record {
    /// The producer's identifier.
    pub id: FeatureId,
    /// Its class as the source wrote it.
    pub source: Code,
    /// Its typed values.
    pub values: Values,
    /// Every other attribute, as written.
    pub attributes: Vec<Attribute>,
    /// Its links to other features.
    pub links: Vec<Link>,
    /// Each distinct quality of the positions that make it.
    pub qualities: Vec<Quality>,
}

/// The record as bytes.
#[must_use]
pub fn encode(_record: &Record) -> Vec<u8> {
    Vec::new()
}

/// The record of the bytes, if they are one.
#[must_use]
pub fn decode(_bytes: &[u8]) -> Option<Record> {
    None
}

/// The quality as bytes.
#[must_use]
pub fn encode_quality(_quality: &Quality) -> Vec<u8> {
    Vec::new()
}

/// The quality of the bytes, if they are one.
#[must_use]
pub fn decode_quality(_bytes: &[u8]) -> Option<Quality> {
    None
}
