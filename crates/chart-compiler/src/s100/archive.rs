//! The ZIP archives of S-100 Part 15: one file each, deflated or stored (SPEC-0208).

use std::io::Read;

use flate2::Crc;
use flate2::read::DeflateDecoder;

#[cfg(test)]
pub(crate) mod tests;

/// The record that ends an archive, without the comment that may follow it.
const END: usize = 22;
const STORED: u16 = 0;
const DEFLATED: u16 = 8;

/// The bytes at `at`, if they are there.
fn part(bytes: &[u8], at: usize, length: usize) -> Option<&[u8]> {
    bytes.get(at..at.checked_add(length)?)
}

fn short(bytes: &[u8], at: usize) -> Option<u16> {
    part(bytes, at, 2)?.try_into().ok().map(u16::from_le_bytes)
}

fn long(bytes: &[u8], at: usize) -> Option<usize> {
    let read = part(bytes, at, 4)?
        .try_into()
        .ok()
        .map(u32::from_le_bytes)?;
    usize::try_from(read).ok()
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
    if short(bytes, end + 10)? != 1 {
        return None;
    }
    let entry = bytes.get(long(bytes, end + 16)?..)?;
    let encrypted = short(entry, 8)? & 1 != 0;
    if part(entry, 0, 4)? != b"PK\x01\x02" || encrypted {
        return None;
    }
    let method = short(entry, 10)?;
    let checksum = long(entry, 16)?;
    let (packed, size) = (long(entry, 20)?, long(entry, 24)?);
    if size > most {
        return None;
    }
    let own = bytes.get(long(entry, 42)?..)?;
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
    (file.len() == size && usize::try_from(crc.sum()).ok()? == checksum).then_some(file)
}
