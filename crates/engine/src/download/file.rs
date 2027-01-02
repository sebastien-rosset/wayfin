//! A large file fetched to disk, and continued from where it stopped (SPEC-0269).

use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::TryLockError;
use std::time::Duration;

use super::{Failed, GATE, asked_for, gap_of, server_of, unanswered, wait};

/// The longest the body of a file may take; what came is kept and continued.
const BODY_FOR: Duration = Duration::from_hours(1);
const ANSWER_FOR: Duration = Duration::from_secs(30);

/// What a file request came to.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Got {
    /// The server's file is the one known already.
    Unchanged,
    /// The file is at its place, with the server's entity tag if it gave one.
    File(Option<String>),
}

/// The file beside `path` that ends in `ending`.
pub(crate) fn beside(path: &Path, ending: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(ending);
    name.into()
}

/// How often a caller waiting for a busy server is asked whether to go on.
const BUSY_FOR: Duration = Duration::from_millis(500);

/// Fetches the file at an address to `into`, of at most `most` bytes. What an earlier call left is
/// continued if the server's file is still the same. A file of the tag `known` is not fetched.
/// `progress` is told the bytes there and in all, and says whether to go on.
pub(crate) fn get_file(
    agent: &ureq::Agent,
    address: &str,
    into: &Path,
    known: Option<&str>,
    most: u64,
    progress: &mut dyn FnMut(u64, u64) -> bool,
) -> Result<Got, Failed> {
    let server = server_of(address);
    let turn = GATE.turn_of(&server);
    // A file may take an hour: who waits for the server meanwhile is still heard.
    let mut turn = loop {
        match turn.try_lock() {
            Ok(turn) => break turn,
            Err(TryLockError::Poisoned(poisoned)) => break poisoned.into_inner(),
            Err(TryLockError::WouldBlock) => {}
        }
        if !progress(0, 0) {
            return Err(Failed::Stopped);
        }
        wait(BUSY_FOR);
    };
    turn.begin(gap_of(&server));
    turn.heed()?;
    let mut asked = None;
    let got = fetched(agent, address, into, known, most, progress, &mut asked);
    turn.asked(asked);
    got
}

fn fetched(
    agent: &ureq::Agent,
    address: &str,
    into: &Path,
    known: Option<&str>,
    most: u64,
    progress: &mut dyn FnMut(u64, u64) -> bool,
    asked: &mut Option<Duration>,
) -> Result<Got, Failed> {
    let (part, tag) = (beside(into, ".part"), beside(into, ".tag"));
    let kept = std::fs::read_to_string(&tag).ok();
    let have = std::fs::metadata(&part).map_or(0, |file| file.len());
    let request = agent.get(address);
    let request = match (&kept, known) {
        (Some(kept), _) if have > 0 => request
            .header("Range", format!("bytes={have}-"))
            .header("If-Range", kept),
        (_, Some(known)) => request.header("If-None-Match", known),
        _ => request,
    };
    let mut response = request
        .config()
        .timeout_global(None)
        .timeout_recv_response(Some(ANSWER_FOR))
        .timeout_recv_body(Some(BODY_FOR))
        .build()
        .call()
        .map_err(unanswered)?;
    let header = |name: &str| {
        let value = response.headers().get(name)?;
        value.to_str().ok().map(str::to_owned)
    };
    let (status, etag, range) = (
        response.status().as_u16(),
        header("etag"),
        header("content-range"),
    );
    let length = header("content-length").and_then(|value| value.parse::<u64>().ok());
    let from = match status {
        304 => return Ok(Got::Unchanged),
        200 => 0,
        206 if range
            .as_ref()
            .is_some_and(|range| range.starts_with(&format!("bytes {have}-"))) =>
        {
            have
        }
        // All of it was here already, and was not renamed.
        416 if range.as_deref() == Some(&format!("bytes */{have}")) => {
            std::fs::rename(&part, into)
                .map_err(|error| Failed::Unusable(format!("{}: {error}", into.display())))?;
            return Ok(Got::File(kept));
        }
        416 => {
            let _ = std::fs::remove_file(&part);
            return Err(Failed::CutOff("the part kept does not fit".to_owned()));
        }
        status => {
            *asked = asked_for(&response);
            return Err(Failed::Status(status));
        }
    };
    let total = length.map(|length| from.saturating_add(length));
    if total.is_some_and(|total| total > most) {
        return Err(Failed::TooLarge);
    }
    let unwritten =
        |error: std::io::Error| Failed::Unusable(format!("{}: {error}", part.display()));
    let mut out = if from == 0 {
        // The tag is written first: a part is never continued under another file's tag.
        match &etag {
            Some(etag) => std::fs::write(&tag, etag),
            None => std::fs::remove_file(&tag).or(Ok(())),
        }
        .and_then(|()| File::create(&part))
    } else {
        OpenOptions::new().append(true).open(&part)
    }
    .map_err(unwritten)?;
    let mut body = response.body_mut().as_reader();
    let mut bytes = vec![0; 64 * 1024];
    let mut there = from;
    loop {
        if !progress(there, total.unwrap_or(0)) {
            return Err(Failed::Stopped);
        }
        let read = body
            .read(&mut bytes)
            .map_err(|error| Failed::CutOff(error.to_string()))?;
        if read == 0 {
            break;
        }
        super::note(read);
        there += read as u64;
        if there > most {
            return Err(Failed::TooLarge);
        }
        out.write_all(bytes.get(..read).unwrap_or_default())
            .map_err(unwritten)?;
    }
    if total.is_some_and(|total| total != there) {
        return Err(Failed::CutOff("fewer bytes than the file has".to_owned()));
    }
    out.sync_all().map_err(unwritten)?;
    std::fs::rename(&part, into).map_err(unwritten)?;
    Ok(Got::File(etag.or(if from > 0 { kept } else { None })))
}

#[cfg(test)]
mod tests;
