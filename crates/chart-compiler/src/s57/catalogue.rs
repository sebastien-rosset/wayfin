//! The exchange set catalogue, `CATALOG.031`. Its records are text (the ASCII implementation).

use super::{Damage, Refusal, iso8211};

const UNIT_END: u8 = 0x1f;

/// A file that an exchange set lists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogueEntry {
    /// Its path within the exchange set, as written.
    pub file: String,
    /// Its checksum, if the catalogue has one.
    pub checksum: Option<u32>,
}

/// The files the catalogue lists.
pub fn read_catalogue(bytes: &[u8]) -> Result<Vec<CatalogueEntry>, Refusal> {
    let records = iso8211::records(bytes)?;
    let mut entries = Vec::new();
    for (index, fields) in records.iter().enumerate().skip(1) {
        let damaged = |damage| Refusal::Damaged {
            record: Some(index),
            damage,
        };
        let mut listed = fields.iter().filter(|field| field.tag == b"CATD");
        let field = listed
            .next()
            .ok_or_else(|| damaged(Damage::MissingRecord))?;
        if listed.next().is_some() {
            return Err(damaged(Damage::Field));
        }
        entries.push(entry(field.data).ok_or_else(|| damaged(Damage::Field))?);
    }
    if entries.is_empty() {
        return Err(Refusal::Damaged {
            record: None,
            damage: Damage::MissingRecord,
        });
    }
    Ok(entries)
}

/// One `CATD` field: record name (2) and number (10), then `FILE`, `LFIL`, `VOLM`, `IMPL` with
/// `SLAT`, `WLON`, `NLAT`, `ELON`, `CRCS` and `COMT`, each ended by a unit terminator.
fn entry(data: &[u8]) -> Option<CatalogueEntry> {
    let parts: Vec<&[u8]> = data.get(12..)?.split(|&byte| byte == UNIT_END).collect();
    let file = std::str::from_utf8(parts.first()?).ok()?;
    let checksum = match *parts.get(7)? {
        [] => None,
        // Hexadecimal, sometimes without its leading zeros.
        digits if digits.len() <= 8 && digits.iter().all(u8::is_ascii_hexdigit) => {
            Some(u32::from_str_radix(std::str::from_utf8(digits).ok()?, 16).ok()?)
        }
        _ => return None,
    };
    if file.is_empty() {
        return None;
    }
    Some(CatalogueEntry {
        file: file.to_owned(),
        checksum,
    })
}
