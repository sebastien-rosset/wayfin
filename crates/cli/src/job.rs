//! The commands on the download jobs of a data directory (SPEC-0263).

use std::ffi::OsString;
use std::io::{self, Write};
use std::path::Path;

use engine_api::{Job, JobChange, JobError, JobId, JobRead, JobRequest, JobState, NewJob};

const HOUR_MS: i64 = 60 * 60 * 1_000;

/// What is asked about jobs.
#[derive(Debug, Clone, PartialEq)]
pub enum Request {
    /// Every job.
    List,
    /// A job to add, in the place of another when one is named.
    Add(NewJob, Option<JobId>),
    /// Keep a job from running.
    Pause(JobId),
    /// Make a job due at once.
    Resume(JobId),
    /// Remove a job.
    Cancel(JobId),
    /// Run the jobs that are due, then end.
    Run,
}

/// `job add [--every HOURS] [--priority N] [--replace ID] forecast SOUTH WEST NORTH EAST ...` (as `forecast
/// download`), `job pause ID`, `job resume ID`, `job cancel ID` or `job run`.
pub fn request(arguments: &[OsString]) -> Option<Request> {
    let word = |at: usize| arguments.get(at).and_then(|a| a.to_str());
    let id = || (arguments.len() == 2).then(|| word(1)?.parse().ok().map(JobId))?;
    match word(0)? {
        "add" => added(arguments.get(1..)?).map(|(job, old)| Request::Add(job, old)),
        "pause" => id().map(Request::Pause),
        "resume" => id().map(Request::Resume),
        "cancel" => id().map(Request::Cancel),
        "run" => (arguments.len() == 1).then_some(Request::Run),
        _ => None,
    }
}

fn added(mut arguments: &[OsString]) -> Option<(NewJob, Option<JobId>)> {
    let (mut every, mut priority, mut old) = (None, 0, None);
    loop {
        let (option, rest) = arguments.split_first()?;
        match option.to_str()? {
            "--every" => {
                let hours: i64 = rest.first()?.to_str()?.parse().ok()?;
                every = Some(hours.checked_mul(HOUR_MS)?);
            }
            "--priority" => priority = rest.first()?.to_str()?.parse().ok()?,
            "--replace" => old = Some(JobId(rest.first()?.to_str()?.parse().ok()?)),
            "forecast" => break,
            _ => return None,
        }
        arguments = rest.get(1..)?;
    }
    let mut download = vec![OsString::from("download")];
    download.extend_from_slice(arguments.get(1..)?);
    let crate::forecast::Request::Download(wanted) = crate::forecast::request(&download)? else {
        return None;
    };
    let job = NewJob {
        request: JobRequest::Forecast(wanted),
        priority,
        not_before: None,
        every,
    };
    Some((job, old))
}

pub fn run(data: &Path, request: &Request) -> Result<(), String> {
    let mut jobs = engine::jobs(data).map_err(|error| error.to_string())?;
    let failed = |error: JobError| error.to_string();
    let mut out = io::stdout().lock();
    let written = match request {
        Request::List => jobs
            .jobs()
            .map_err(failed)?
            .iter()
            .try_for_each(|job| write_job(&mut out, job)),
        Request::Add(new, old) => {
            let id = match old {
                Some(old) => jobs.replace(*old, new),
                None => jobs.add(new),
            }
            .map_err(failed)?;
            writeln!(out, "job {id} added")
        }
        Request::Pause(id) => {
            jobs.pause(*id).map_err(failed)?;
            Ok(())
        }
        Request::Resume(id) => {
            jobs.resume(*id).map_err(failed)?;
            Ok(())
        }
        Request::Cancel(id) => {
            jobs.cancel(*id).map_err(failed)?;
            Ok(())
        }
        Request::Run => match jobs.run_due(&|| true).map_err(failed)? {
            Some(ran) => writeln!(out, "{ran} jobs run"),
            None => writeln!(out, "another process runs the jobs of this directory"),
        },
    };
    written.map_err(|error| format!("cannot write: {error}"))
}

fn write_job(out: &mut impl Write, job: &Job) -> io::Result<()> {
    let state = match job.state {
        JobState::Waiting => "waiting",
        JobState::Running => "running",
        JobState::Paused => "paused",
        JobState::Done => "done",
        JobState::Failed => "failed",
    };
    write!(out, "{} {state}, priority {}", job.id, job.priority)?;
    if let Some(every) = job.every {
        write!(out, ", every {} h", every / HOUR_MS)?;
    }
    if job.state == JobState::Running {
        write!(out, ", {} of {}", job.done, job.total)?;
    }
    let JobRequest::Forecast(wanted) = job.request;
    let area = wanted.area;
    write!(
        out,
        ": {} forecast {} {} {} {}",
        crate::forecast::model_word(wanted.model),
        area.south,
        area.west,
        area.north,
        area.east
    )?;
    if let Some(problem) = &job.problem {
        write!(out, " ({problem})")?;
    }
    writeln!(out)
}
