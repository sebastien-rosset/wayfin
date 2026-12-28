//! ISO 8211 files made in tests.

pub const UT: u8 = 0x1f;
pub const FT: u8 = 0x1e;

/// A record of the fields, each with its terminator already on it.
pub fn record(identifier: u8, fields: &[(&str, &[u8])]) -> Vec<u8> {
    let mut directory = Vec::new();
    let mut area = Vec::new();
    for (tag, data) in fields {
        directory.extend(format!("{tag}{:05}{:06}", data.len(), area.len()).bytes());
        area.extend_from_slice(data);
    }
    directory.push(FT);
    let base = 24 + directory.len();
    let length = base + area.len();
    // The leader: length, level, identifier, three more characters and the control length, the base
    // address, three spaces, then the sizes of length (5), position (6), a reserved 0 and tag (4).
    let identifier = char::from(identifier);
    let mut record = format!("{length:05}3{identifier}E1 09{base:05} ! 5604").into_bytes();
    assert_eq!(record.len(), 24);
    record.extend(directory);
    record.extend(area);
    record
}

/// A file: a data descriptive record and the records.
pub fn file(records: &[Vec<u8>]) -> Vec<u8> {
    let mut file = record(b'L', &[("0000", &[b'0', FT])]);
    for record in records {
        file.extend_from_slice(record);
    }
    file
}

/// The length of the first record of a file.
pub fn length_of_first(file: &[u8]) -> usize {
    std::str::from_utf8(&file[..5]).unwrap().parse().unwrap()
}

/// A catalogue record.
pub fn catd(index: usize, name: &str, crc: &str) -> Vec<u8> {
    let mut field = format!("CD{:010}{name}", index + 1).into_bytes();
    for part in ["", "V01X01"] {
        field.push(UT);
        field.extend(part.bytes());
    }
    field.push(UT);
    field.extend(b"BIN");
    for part in ["", "", "", "", crc, ""] {
        field.extend(part.bytes());
        field.push(UT);
    }
    field.push(FT);
    let number = format!("{index:05}\x1e");
    record(b'D', &[("0001", number.as_bytes()), ("CATD", &field)])
}
