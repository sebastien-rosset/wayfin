//! The ZIP archives of S-100 Part 15: one file each, deflated or stored, in the plain or the ZIP64
//! form (SPEC-0208).

use std::io::Read;

use flate2::Crc;
use flate2::read::DeflateDecoder;

#[cfg(test)]
pub(crate) mod tests;

/// The record that ends an archive, without the comment that may follow it.
const END: usize = 22;
const STORED: u16 = 0;
const DEFLATED: u16 = 8;
/// The extra field that holds what a ZIP64 archive leaves out of an entry.
const ZIP64: u16 = 1;
/// What a field of two or four bytes holds when the value is in the ZIP64 form.
const LEFT_SHORT: u64 = 0xffff;
const LEFT: u64 = 0xffff_ffff;

/// The bytes at `at`, if they are there.
fn part(bytes: &[u8], at: usize, length: usize) -> Option<&[u8]> {
    bytes.get(at..at.checked_add(length)?)
}

fn short(bytes: &[u8], at: usize) -> Option<u16> {
    part(bytes, at, 2)?.try_into().ok().map(u16::from_le_bytes)
}

fn long(bytes: &[u8], at: usize) -> Option<u64> {
    let read = part(bytes, at, 4)?.try_into().ok()?;
    Some(u64::from(u32::from_le_bytes(read)))
}

fn wide(bytes: &[u8], at: usize) -> Option<u64> {
    part(bytes, at, 8)?.try_into().ok().map(u64::from_le_bytes)
}

/// A length or an offset as a place in the bytes.
fn place(value: u64) -> Option<usize> {
    usize::try_from(value).ok()
}

/// How many entries the archive says it has, and where its directory is, from the end record at
/// `end` or the ZIP64 record that it leaves them to.
fn directory(bytes: &[u8], end: usize) -> Option<(u64, usize)> {
    let entries = u64::from(short(bytes, end + 10)?);
    let offset = long(bytes, end + 16)?;
    if entries != LEFT_SHORT && offset != LEFT {
        return Some((entries, place(offset)?));
    }
    // The locator stands before the end and says where the record is.
    let locator = end.checked_sub(20)?;
    if part(bytes, locator, 4)? != b"PK\x06\x07" {
        return None;
    }
    let record = bytes.get(place(wide(bytes, locator + 8)?)?..)?;
    if part(record, 0, 4)? != b"PK\x06\x06" {
        return None;
    }
    let entries = if entries == LEFT_SHORT {
        wide(record, 32)?
    } else {
        entries
    };
    let offset = if offset == LEFT {
        wide(record, 48)?
    } else {
        offset
    };
    Some((entries, place(offset)?))
}

/// The unpacked size, the packed size and the place of the file of the directory entry, each from
/// the entry or, if it is left out there, from its ZIP64 extra field, which holds them in this order.
fn measures(entry: &[u8]) -> Option<[u64; 3]> {
    let mut found = [long(entry, 24)?, long(entry, 20)?, long(entry, 42)?];
    if !found.contains(&LEFT) {
        return Some(found);
    }
    let name = usize::from(short(entry, 28)?);
    let mut extra = part(entry, 46 + name, usize::from(short(entry, 30)?))?;
    loop {
        let length = usize::from(short(extra, 2)?);
        let data = part(extra, 4, length)?;
        if short(extra, 0)? == ZIP64 {
            let mut at = 0;
            for value in found.iter_mut().filter(|value| **value == LEFT) {
                *value = wide(data, at)?;
                at += 8;
            }
            return Some(found);
        }
        extra = extra.get(4 + length..)?;
    }
}

/// The file of the archive, if the archive holds one file, sound and of no more than `most` bytes.
#[must_use]
pub fn unpack(bytes: &[u8], most: usize) -> Option<Vec<u8>> {
    // The end is followed by a comment of the length that it says.
    let last = bytes.len().checked_sub(END)?;
    let end = (last.saturating_sub(usize::from(u16::MAX))..=last)
        .rev()
        .find(|&at| {
            part(bytes, at, 4) == Some(b"PK\x05\x06")
                && short(bytes, at + 20).is_some_and(|comment| usize::from(comment) == last - at)
        })?;
    let (entries, offset) = directory(bytes, end)?;
    if entries != 1 {
        return None;
    }
    let entry = bytes.get(offset..)?;
    let encrypted = short(entry, 8)? & 1 != 0;
    if part(entry, 0, 4)? != b"PK\x01\x02" || encrypted {
        return None;
    }
    let method = short(entry, 10)?;
    let checksum = long(entry, 16)?;
    let [size, packed, own] = measures(entry)?;
    let size = place(size).filter(|&size| size <= most)?;
    let packed = place(packed)?;
    let own = bytes.get(place(own)?..)?;
    if part(own, 0, 4)? != b"PK\x03\x04" {
        return None;
    }
    let start = 30 + usize::from(short(own, 26)?) + usize::from(short(own, 28)?);
    let data = part(own, start, packed)?;
    let file = match method {
        STORED => data.to_vec(),
        DEFLATED => {
            // One byte more than it says, so that one that says too little is found out.
            let limit = u64::try_from(size).ok()?.checked_add(1)?;
            let mut file = Vec::new();
            DeflateDecoder::new(data)
                .take(limit)
                .read_to_end(&mut file)
                .ok()?;
            file
        }
        _ => return None,
    };
    let mut crc = Crc::new();
    crc.update(&file);
    (file.len() == size && u64::from(crc.sum()) == checksum).then_some(file)
}
