//! The exchange set catalogue, `CATALOG.031`.

use super::Refusal;

/// A file that an exchange set lists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogueEntry {
    /// Its path within the exchange set, as written.
    pub file: String,
    /// Its checksum, if the catalogue has one.
    pub checksum: Option<u32>,
}

/// The files the catalogue lists.
pub fn read_catalogue(_bytes: &[u8]) -> Result<Vec<CatalogueEntry>, Refusal> {
    Ok(Vec::new())
}
