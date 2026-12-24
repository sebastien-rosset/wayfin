//! The track command (SPEC-0105).

use std::ffi::OsString;
use std::io::{self, BufWriter, ErrorKind, Write};
use std::path::Path;
use std::time::Duration;

use engine_api::{TrackError, TrackRequest, Tracks, utc_millis};

use crate::library::shown;
use crate::say;

/// The request of the arguments after `track`; `None` when they are not ones it takes.
pub fn request(arguments: &[OsString]) -> Option<TrackRequest> {
    let mut request = TrackRequest::default();
    let mut recording = None;
    let mut arguments = arguments.iter().map(|argument| argument.to_str());
    while let Some(argument) = arguments.next() {
        match argument? {
            "--from" => request.from = Some(time(arguments.next()??, "T00:00:00Z")?),
            "--to" => request.to = Some(time(arguments.next()??, "T23:59:59.999Z")?),
            "--gap" => {
                let seconds: u64 = arguments.next()??.parse().ok()?;
                request.gap = Some(Duration::from_secs((seconds > 0).then_some(seconds)?));
            }
            name if name.starts_with('-') => return None,
            name => {
                if recording.replace(name).is_some() {
                    return None;
                }
            }
        }
    }
    if let Some(name) = recording {
        name.clone_into(&mut request.recording);
    }
    Some(request)
}

/// A UTC date and time, or a date with the time of day that it stands for.
fn time(text: &str, of_day: &str) -> Option<i64> {
    utc_millis(text).or_else(|| utc_millis(&format!("{text}{of_day}")))
}

pub fn run(data: &Path, request: &TrackRequest) -> Result<(), String> {
    let mut out = BufWriter::new(io::stdout().lock());
    let written = engine::tracks(data).export_track(request, &mut out);
    let written = written.and_then(|report| {
        out.flush()
            .map_err(|error| TrackError::Output(error.kind()))?;
        Ok(report)
    });
    let problems = match written {
        Ok(report) => report.problems,
        // Nobody reads the output any more, which is no failure.
        Err(TrackError::Output(ErrorKind::BrokenPipe)) => return Ok(()),
        Err(TrackError::NoPosition(problems)) => {
            problems.iter().for_each(|problem| say(&shown(problem)));
            return Err(TrackError::NoPosition(problems).to_string());
        }
        Err(TrackError::UnknownRecording) => {
            return Err(format!("there is no recording {}", request.recording));
        }
        // The words of a document are its writer's: nothing in them may act on a terminal.
        Err(TrackError::Document(why)) => {
            return Err(format!(
                "{}\n--gap SECONDS reads the track anyway",
                shown(&why)
            ));
        }
        Err(error) => return Err(shown(&error.to_string())),
    };
    problems.iter().for_each(|problem| say(&shown(problem)));
    if problems.is_empty() {
        Ok(())
    } else {
        Err("not all of the recording could be read".to_owned())
    }
}
