//! The ZIP archives of S-100 Part 15: one file each (SPEC-0208).

#[cfg(test)]
pub(crate) mod tests;

/// The file of the archive.
#[must_use]
pub fn unpack(_bytes: &[u8], _most: usize) -> Option<Vec<u8>> {
    None
}
