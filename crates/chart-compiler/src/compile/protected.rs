//! The protected cells of an S-63 exchange set (SPEC-0218): their files are checked and opened
//! before the set is compiled, and what is read from then on is the plain file.

use super::*;
use crate::s63::{LONGEST_SIGNATURE, Refused};
use database::chart::day_after;

/// A file of a protected cell.
pub(super) struct Held {
    /// The plain file, if it could be opened.
    pub(super) plain: Option<Vec<u8>>,
    /// The file as received, which the store keeps.
    received: Vec<u8>,
    /// The permit that opened it.
    pub(super) permit: Option<Protection>,
}

/// What the store is to keep of a file that reads as `plain`.
pub(super) fn kept_as(held: Option<&Held>, plain: Option<Vec<u8>>) -> Option<Vec<u8>> {
    match held {
        Some(held) => plain.map(|_| held.received.clone()),
        None => plain,
    }
}

/// The permit of the two that lasts longer.
pub(super) fn later_of(one: Option<Protection>, other: Option<Protection>) -> Option<Protection> {
    match (one, other) {
        (Some(one), Some(other)) if other.expires > one.expires => Some(other),
        (one, other) => one.or(other),
    }
}

/// The signature file beside a cell file (S-63 5.3.2): its third character, the navigational
/// purpose `1` to `6`, is `I` to `N`.
fn signature_file(file: &str) -> Option<String> {
    let at = file.rfind('/').map_or(0, |slash| slash + 1) + 2;
    let purpose = *file.as_bytes().get(at)?;
    if !(b'1'..=b'6').contains(&purpose) {
        return None;
    }
    let letter = char::from(b'I' + (purpose - b'1'));
    Some(format!(
        "{}{letter}{}",
        file.get(..at)?,
        file.get(at + 1..)?
    ))
}

/// A catalogue may list the signature files, whose names look like those of cells.
pub(super) fn without_signature_files(cells: &mut BTreeMap<String, Files>) {
    let names: Vec<String> = cells.keys().cloned().collect();
    let signatures: Vec<String> = names.iter().filter_map(|n| signature_file(n)).collect();
    cells.retain(|name, _| !signatures.contains(name));
}

fn signature_of(root: &Path, file: &str) -> Option<Vec<u8>> {
    read_most(root, &signature_file(file)?, LONGEST_SIGNATURE)
}

/// A cell is protected if a file of it has a signature file, or if only updates of a stored
/// protected cell are given, which then have to be protected too.
pub(super) fn is_protected(
    charts: &Charts,
    root: &Path,
    name: &str,
    files: &Files,
) -> Result<bool, ChartError> {
    let mut listed = files.base.iter().chain(files.updates.values());
    let signed = listed
        .any(|listed| signature_file(&listed.file).is_some_and(|file| root.join(file).is_file()));
    Ok(signed || (files.base.is_none() && charts.protection(name)?.is_some()))
}

/// Checks and opens one file, and takes it only if it was issued while the permit lasted.
fn take(
    root: &Path,
    name: &str,
    listed: &Listed,
    keys: &Keys,
) -> Result<(Vec<u8>, Protection, Vec<u8>), Why> {
    let received = read_most(root, &listed.file, MAX_BYTES + ARCHIVE).ok_or(Why::NoFile)?;
    let signature = signature_of(root, &listed.file).ok_or(Why::Signature)?;
    let opened = keys
        .take(name, &received, &signature)
        .map_err(|why| match why {
            Refused::NoCredentials => Why::NoCredentials,
            Refused::NoPermit => Why::NoPermit,
            Refused::Signature => Why::Signature,
            Refused::Decrypt => Why::Decrypt,
        })?;
    let issued = s57::issued(&opened.plain);
    // Once the permit has ended, what does not say when it was issued is not taken. Before that,
    // it is left to the reader to refuse.
    let ended = opened.permit.expires < day_after(0);
    if issued.map_or(ended, |issued| issued > opened.permit.expires) {
        return Err(Why::Expired);
    }
    Ok((opened.plain, opened.permit, received))
}

/// Opens the cell's files. Why the cell is refused, if its base cannot be taken; an update that
/// cannot be is as one that is not there.
pub(super) fn open(root: &Path, name: &str, files: &mut Files, keys: &Keys) -> Option<Why> {
    let mut refusal = None;
    // The updates are all held at once, plain and as received, so together they have the size
    // of what one cell's may be.
    let (mut plain_left, mut received_left) = (MAX_BYTES, MAX_BYTES + ARCHIVE);
    let base = files.base.iter_mut().map(|listed| (true, listed));
    let updates = files.updates.values_mut().map(|listed| (false, listed));
    for (is_base, listed) in base.chain(updates) {
        let mut taken = take(root, name, listed, keys);
        if let (false, Ok((plain, _, received))) = (is_base, &taken) {
            if plain.len() > plain_left || received.len() > received_left {
                // As one that is not there.
                taken = Err(Why::NoFile);
            } else {
                plain_left -= plain.len();
                received_left -= received.len();
            }
        }
        let held = match taken {
            Ok((plain, permit, received)) => Held {
                plain: Some(plain),
                received,
                permit: Some(permit),
            },
            Err(why) => {
                if is_base {
                    refusal = Some(why);
                }
                Held {
                    plain: None,
                    received: Vec::new(),
                    permit: None,
                }
            }
        };
        listed.judged.unverified = keys.unverified();
        listed.judged.expired = keys.expired_certificate();
        listed.opened = Some(held);
    }
    refusal
}
