//! The attributes of a group, whatever type the file gave them.

use hdf5_reader::group::Group;
use hdf5_reader::{Attribute, ByteOrder, Datatype};

use crate::Refusal;

fn attribute(group: &Group, name: &str) -> Result<Attribute, Refusal> {
    group.attribute(name).map_err(|_| Refusal::Malformed)
}

/// A string.
pub(crate) fn text(group: &Group, name: &str) -> Result<String, Refusal> {
    attribute(group, name)?
        .read_string()
        .map_err(|_| Refusal::Malformed)
}

/// A whole number; an enumeration counts as the number it stands for.
pub(crate) fn integer(group: &Group, name: &str) -> Result<i64, Refusal> {
    let attribute = attribute(group, name)?;
    let datatype = match &attribute.datatype {
        Datatype::Enum { base, .. } => base,
        other => other,
    };
    let Datatype::FixedPoint {
        size,
        signed,
        byte_order,
    } = datatype
    else {
        return Err(Refusal::Malformed);
    };
    let size = usize::from(*size);
    let bytes = attribute.raw_data.get(..size).ok_or(Refusal::Malformed)?;
    if !(1..=8).contains(&size) {
        return Err(Refusal::Malformed);
    }
    let mut wide = [0_u8; 8];
    wide[..size].copy_from_slice(bytes);
    if matches!(byte_order, ByteOrder::BigEndian) {
        wide[..size].reverse();
    }
    if *signed && wide[size - 1] & 0x80 != 0 {
        wide[size..].fill(0xff);
    } else if !*signed && size == 8 && wide[7] & 0x80 != 0 {
        return Err(Refusal::Malformed);
    }
    Ok(i64::from_le_bytes(wide))
}

/// A floating point number.
pub(crate) fn number(group: &Group, name: &str) -> Result<f64, Refusal> {
    let attribute = attribute(group, name)?;
    if !matches!(attribute.datatype, Datatype::FloatingPoint { .. }) {
        return Err(Refusal::Malformed);
    }
    attribute
        .read_as_f64()
        .ok()
        .filter(|n| n.is_finite())
        .ok_or(Refusal::Malformed)
}
