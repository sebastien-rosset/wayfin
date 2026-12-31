//! The attributes of a group, whatever type the file gave them.

use hdf5_pure::{AttrValue, Group};

use crate::Refusal;

fn attribute(group: &Group, name: &str) -> Result<AttrValue, Refusal> {
    group
        .attr(name)
        .ok()
        .flatten()
        .and_then(|attribute| attribute.value().ok())
        .ok_or(Refusal::Malformed)
}

/// A string.
pub(crate) fn text(group: &Group, name: &str) -> Result<String, Refusal> {
    attribute(group, name)?
        .as_str()
        .map(str::to_owned)
        .ok_or(Refusal::Malformed)
}

/// A whole number; an enumeration counts as the number it stands for.
pub(crate) fn integer(group: &Group, name: &str) -> Result<i64, Refusal> {
    attribute(group, name)?.as_i64().ok_or(Refusal::Malformed)
}

/// A floating point number.
pub(crate) fn number(group: &Group, name: &str) -> Result<f64, Refusal> {
    attribute(group, name)?
        .as_f64()
        .filter(|n| n.is_finite())
        .ok_or(Refusal::Malformed)
}
