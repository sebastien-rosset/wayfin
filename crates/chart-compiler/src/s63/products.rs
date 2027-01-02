//! The product listing of a data server, `PRODUCTS.TXT` (S-63 6.2): which edition and update of
//! each cell is the latest (SPEC-0218).

/// The longest listing that is read, which holds every cell of a large service many times over.
pub(crate) const LONGEST_LISTING: usize = 16 * 1024 * 1024;

/// What the listing says of one cell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Listed {
    /// The cell's name, without its ending.
    pub(crate) cell: String,
    /// The latest edition; 0 for a cancelled cell.
    pub(crate) edition: u32,
    /// The latest update of that edition; 0 with none.
    pub(crate) update: u32,
}

/// One record of the `:ENC` section: the product, the base's issue date, its edition, the date of
/// the latest update and its number, then fields that are not read here.
fn record(line: &str) -> Option<Listed> {
    let mut fields = line.split(',').map(str::trim);
    let (cell, ending) = fields.next()?.rsplit_once('.')?;
    let _issued = fields.next()?;
    let edition = fields.next()?.parse().ok()?;
    let _updated = fields.next()?;
    let update = match fields.next()? {
        "" => 0,
        number => number.parse().ok()?,
    };
    let named = cell.len() == 8 && cell.bytes().all(|b| b.is_ascii_alphanumeric());
    (named && ending == "000").then(|| Listed {
        cell: cell.to_ascii_uppercase(),
        edition,
        update,
    })
}

/// The cells of a listing. A record that is not of the standard's form says nothing.
pub(crate) fn read(bytes: &[u8]) -> Vec<Listed> {
    let text = String::from_utf8_lossy(bytes.get(..LONGEST_LISTING).unwrap_or(bytes));
    text.lines()
        .map(str::trim)
        .skip_while(|&line| line != ":ENC")
        .skip(1)
        .take_while(|line| !line.starts_with(':'))
        .filter_map(record)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    // SPEC-0218, criteria 9 and 11: the standard's own record, and what is no record.
    #[test]
    fn records_of_the_enc_section_are_read() {
        let text = ":DATE 20061213 09:22\r\n:VERSION 1\r\n:CONTENT FULL\r\n:ENC\r\n\
            FR301130.000,20020316,2,20061124,2,21,50.0,-3.0,51.0,-2.0,,,1,1,0,2,B4,\r\n\
            FR301140.000,20061025,3,20061102,,725,49.0,-3.0\r\n\
            FR30.000,20061025,3,20061102,1\r\nnot a record\r\n:ECS\r\n\
            FR301150.000,20030412,3,20061124,26\r\n";
        let cell = |cell: &str, edition, update| Listed {
            cell: cell.to_owned(),
            edition,
            update,
        };
        assert_eq!(
            read(text.as_bytes()),
            [cell("FR301130", 2, 2), cell("FR301140", 3, 0)]
        );
        for bytes in [&b""[..], b":ENC", &[0xFF, 0x00, b',', b'.']] {
            assert_eq!(read(bytes), []);
        }
    }
}
