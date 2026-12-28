//! The records and fields of an ISO/IEC 8211 file.

use super::Refusal;

/// One field of a record: its tag and its bytes, without the field terminator.
pub(super) struct Field<'a> {
    pub tag: &'a [u8],
    pub data: &'a [u8],
}

/// The records of a file, the data descriptive record first, each as its fields.
pub(super) fn records(_bytes: &[u8]) -> Result<Vec<Vec<Field<'_>>>, Refusal> {
    Ok(Vec::new())
}
