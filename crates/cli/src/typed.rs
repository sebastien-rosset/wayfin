//! What is typed while the engine runs: taking an alert (SPEC-0104).

use std::io::{self, BufRead, Read};
use std::sync::mpsc::{self, Receiver};

use engine_api::{AlertId, NotAcknowledged, NotSilenced, Safety};

/// The longest line that is looked at; a command is a word and a number.
const MAX_LINE: u64 = 80;

/// The most lines that wait to be done, and that are done at one look, so that input that never
/// stops holds up neither the printing nor the memory.
pub const AT_ONCE: usize = 16;

/// The lines typed on the input, until it ends; then there are no more, and nothing else changes.
pub fn lines() -> Receiver<String> {
    let (sender, lines) = mpsc::sync_channel(AT_ONCE);
    std::thread::spawn(move || {
        let mut input = io::stdin().lock();
        while let Ok(Some(line)) = next_line(&mut input) {
            if sender.send(line).is_err() {
                break;
            }
        }
    });
    lines
}

/// The next line, whatever its bytes; `None` at the end. A line that is too long is cut, and marked
/// so that it is no command.
fn next_line(input: &mut impl BufRead) -> io::Result<Option<String>> {
    let mut line = Vec::new();
    if input.take(MAX_LINE + 1).read_until(b'\n', &mut line)? == 0 {
        return Ok(None);
    }
    let cut = line.len() as u64 > MAX_LINE && !line.ends_with(b"\n");
    if cut {
        input.skip_until(b'\n')?;
    }
    let mut line = String::from_utf8_lossy(&line)
        .trim_end_matches(['\r', '\n'])
        .to_owned();
    if cut {
        line.push_str("...");
    }
    Ok(Some(line))
}

/// Does what a typed line says, or says why not.
///
/// # Errors
///
/// The line to print: why nothing was done.
pub fn take(safety: &impl Safety, line: &str) -> Result<(), String> {
    let mut words = line.split_whitespace();
    let command = (
        words.next(),
        words.next().and_then(|n| n.parse().ok()).map(AlertId),
        words.next(),
    );
    let refused = match command {
        (Some("ack"), Some(id), None) => safety.acknowledge(id).err().map(|why| match why {
            NotAcknowledged::NoSuchAlert => "no such alert",
            NotAcknowledged::Already => "already acknowledged",
            NotAcknowledged::EngineStopped => "the engine stopped",
        }),
        (Some("silence"), Some(id), None) => safety.silence(id).err().map(|why| match why {
            NotSilenced::NoSuchAlert => "no such alert",
            NotSilenced::Acknowledged => "already acknowledged",
            NotSilenced::Ended => "it has ended",
            NotSilenced::EngineStopped => "the engine stopped",
        }),
        _ => {
            return Err(format!(
                "not a command: {line}; the commands are ack N and silence N"
            ));
        }
    };
    refused.map_or(Ok(()), |why| Err(format!("{line}: {why}")))
}

#[cfg(test)]
mod tests;
