//! The ZIP archives of S-100 Part 15: one file each, deflated or stored, in the plain or the ZIP64
//! form (SPEC-0208).

use std::io::{Read, Seek, SeekFrom};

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

/// The most an archive of many files may be (SPEC-0269).
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// Its files.
    pub files: usize,
    /// The bytes of one of them, unpacked.
    pub file: usize,
    /// The bytes of all of them, unpacked.
    pub all: u64,
}

/// What an exchange set is held to.
pub const LIMITS: Limits = Limits {
    files: 100_000,
    file: 64 << 20,
    all: 4 << 30,
};

/// Why an archive of many files is not read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// It is not an archive, or not a sound one.
    Damaged,
    /// A form that is not read: encrypted, ZIP64 or another way of packing.
    Unsupported,
    /// A name in it would leave the folder it is unpacked into.
    Name,
    /// It is over the limits.
    TooLarge,
    /// A file of it could not be taken.
    NotKept,
}

/// Gives each file of the archive, with its name from the root and `/` between folders, to `keep`.
/// One file is held at a time.
///
/// # Errors
///
/// See [`Refused`]. What was given before stays given.
pub fn each_file<R: Read + Seek>(
    archive: &mut R,
    most: Limits,
    keep: &mut dyn FnMut(&str, Vec<u8>) -> std::io::Result<()>,
) -> Result<(), Refused> {
    let damaged = |_| Refused::Damaged;
    let length = archive.seek(SeekFrom::End(0)).map_err(damaged)?;
    // The end record, and the longest comment after it.
    let tail = length.min(END as u64 + LEFT_SHORT);
    let tail = read_at(archive, length - tail, tail)?;
    let end = (0..=tail.len().checked_sub(END).ok_or(Refused::Damaged)?)
        .rev()
        .find(|&at| {
            part(&tail, at, 4) == Some(b"PK\x05\x06")
                && short(&tail, at + 20).map(usize::from) == Some(tail.len() - END - at)
        })
        .ok_or(Refused::Damaged)?;
    let fields = (
        short(&tail, end + 10),
        long(&tail, end + 12),
        long(&tail, end + 16),
    );
    let (Some(entries), Some(size), Some(offset)) = fields else {
        return Err(Refused::Damaged);
    };
    if u64::from(entries) == LEFT_SHORT || size == LEFT || offset == LEFT {
        return Err(Refused::Unsupported);
    }
    if usize::from(entries) > most.files {
        return Err(Refused::TooLarge);
    }
    // A directory lies within its archive: what says otherwise is not read into memory.
    if size > length {
        return Err(Refused::Damaged);
    }
    let directory = read_at(archive, offset, size)?;
    let mut at = 0;
    let mut all = 0_u64;
    for _ in 0..entries {
        let entry = directory.get(at..).ok_or(Refused::Damaged)?;
        if part(entry, 0, 4) != Some(b"PK\x01\x02") {
            return Err(Refused::Damaged);
        }
        let held = |at| short(entry, at).ok_or(Refused::Damaged);
        let wide = |at| long(entry, at).ok_or(Refused::Damaged);
        let (flags, method, checksum) = (held(8)?, held(10)?, wide(16)?);
        let (packed, size, own) = (wide(20)?, wide(24)?, wide(42)?);
        let name_length = usize::from(held(28)?);
        let name = part(entry, 46, name_length).ok_or(Refused::Damaged)?;
        at += 46 + name_length + usize::from(held(30)?) + usize::from(held(32)?);
        if flags & 1 != 0 || packed == LEFT || size == LEFT || own == LEFT {
            return Err(Refused::Unsupported);
        }
        let name = std::str::from_utf8(name).map_err(|_| Refused::Name)?;
        // A folder's own entry.
        if name.ends_with('/') && size == 0 {
            continue;
        }
        if !inside(name) {
            return Err(Refused::Name);
        }
        all = all.saturating_add(size);
        let unpacked = place(size).filter(|&size| size <= most.file);
        let Some(unpacked) = unpacked.filter(|_| all <= most.all) else {
            return Err(Refused::TooLarge);
        };
        let header = read_at(archive, own, 30)?;
        if part(&header, 0, 4) != Some(b"PK\x03\x04") {
            return Err(Refused::Damaged);
        }
        let skip = |at| short(&header, at).map(u64::from).ok_or(Refused::Damaged);
        let start = own + 30 + skip(26)? + skip(28)?;
        if packed > length {
            return Err(Refused::Damaged);
        }
        let data = read_at(archive, start, packed)?;
        let file = unpacked_file(data, method, unpacked, checksum)?;
        keep(name, file).map_err(|_| Refused::NotKept)?;
    }
    Ok(())
}

fn read_at<R: Read + Seek>(from: &mut R, offset: u64, length: u64) -> Result<Vec<u8>, Refused> {
    from.seek(SeekFrom::Start(offset))
        .map_err(|_| Refused::Damaged)?;
    let mut bytes = Vec::new();
    from.take(length)
        .read_to_end(&mut bytes)
        .map_err(|_| Refused::Damaged)?;
    if bytes.len() as u64 == length {
        Ok(bytes)
    } else {
        Err(Refused::Damaged)
    }
}

/// Whether a name stays in the folder it is unpacked into, on any system.
fn inside(name: &str) -> bool {
    !name.contains(['\\', ':', '\0'])
        && name.split('/').all(|part| !matches!(part, "" | "." | ".."))
}

/// The file that was packed, if it is of the size and checksum said.
fn unpacked_file(
    data: Vec<u8>,
    method: u16,
    size: usize,
    checksum: u64,
) -> Result<Vec<u8>, Refused> {
    let file = match method {
        STORED => data,
        DEFLATED => {
            // One byte more than it says, so that one that says too little is found out.
            let limit = u64::try_from(size)
                .map_err(|_| Refused::TooLarge)?
                .saturating_add(1);
            let mut file = Vec::new();
            DeflateDecoder::new(data.as_slice())
                .take(limit)
                .read_to_end(&mut file)
                .map_err(|_| Refused::Damaged)?;
            file
        }
        _ => return Err(Refused::Unsupported),
    };
    let mut crc = Crc::new();
    crc.update(&file);
    if file.len() == size && u64::from(crc.sum()) == checksum {
        Ok(file)
    } else {
        Err(Refused::Damaged)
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
    unpacked_file(data.to_vec(), method, size, checksum).ok()
}
