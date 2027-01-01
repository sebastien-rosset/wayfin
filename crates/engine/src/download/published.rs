//! The SHA-256 published beside a release asset (SPEC-0292).

#[cfg(test)]
mod tests;

use std::io::ErrorKind;
use std::path::Path;

use aws_lc_rs::digest::{SHA256, digest};

use super::{Failed, agent, get, pause, tried};

/// The most the published line may be.
const MOST: u64 = 1024;

/// A SHA-256.
pub(crate) type Hash = [u8; 32];

pub(crate) fn hash(bytes: &[u8]) -> Hash {
    let mut hash = Hash::default();
    hash.copy_from_slice(digest(&SHA256, bytes).as_ref());
    hash
}

/// The hash that a line of `sha256sum` begins with.
pub(crate) fn hash_in(line: &[u8]) -> Option<Hash> {
    if line.len() as u64 > MOST {
        return None;
    }
    let digits = line.split(u8::is_ascii_whitespace).next()?;
    if digits.len() != 2 * size_of::<Hash>() {
        return None;
    }
    let digit = |byte: u8| char::from(byte).to_digit(16);
    let mut hash = Hash::default();
    for (to, &[high, low]) in hash.iter_mut().zip(digits.as_chunks::<2>().0) {
        *to = u8::try_from(digit(high)? * 16 + digit(low)?).ok()?;
    }
    Some(hash)
}

/// The SHA-256 published for the file at an address; none where the server publishes none.
pub(crate) fn of(address: &str, https_only: bool) -> Result<Option<Hash>, String> {
    let agent = agent(https_only);
    let address = format!("{address}.sha256");
    match tried(|| get(&agent, &address, MOST), pause) {
        Ok(line) => hash_in(&line)
            .map(Some)
            .ok_or_else(|| "what is published as its SHA-256 is not one".to_owned()),
        Err(Failed::Status(404)) => Ok(None),
        Err(why) => Err(why.to_string()),
    }
}

/// Whether nothing has to be fetched: the downloaded file at `path`, if there is one, is sound,
/// and it or one of the copies that came with the program has this SHA-256.
pub(crate) fn held(
    wanted: &Hash,
    path: &Path,
    most: u64,
    sound: impl FnOnce(&[u8]) -> bool,
    with_program: &[&[u8]],
) -> bool {
    let with_program = || with_program.iter().any(|bytes| hash(bytes) == *wanted);
    // Only a file of a size that can be one is read.
    match std::fs::metadata(path) {
        Err(error) if error.kind() == ErrorKind::NotFound => with_program(),
        Ok(file) if file.is_file() && file.len() <= most => {
            std::fs::read(path).is_ok_and(|bytes| {
                let same = hash(&bytes) == *wanted;
                sound(&bytes) && (same || with_program())
            })
        }
        _ => false,
    }
}

/// The line that is published for a file of these bytes.
#[cfg(test)]
pub(crate) fn line(bytes: &[u8], name: &str) -> Vec<u8> {
    use std::fmt::Write as _;
    let hash = aws_lc_rs::digest::digest(&aws_lc_rs::digest::SHA256, bytes);
    let mut line = String::new();
    for byte in hash.as_ref() {
        let _ = write!(line, "{byte:02x}");
    }
    format!("{line}  {name}\n").into_bytes()
}

/// A server of one file and of `said` as its published line.
#[cfg(test)]
pub(crate) fn serve_published(
    name: &str,
    body: Vec<u8>,
    said: Vec<u8>,
) -> (String, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
    super::serve_files(vec![
        (name.to_owned(), body),
        (format!("{name}.sha256"), said),
    ])
}
