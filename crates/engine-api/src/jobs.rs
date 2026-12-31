//! Download jobs: what is to be downloaded, kept until it is cancelled (SPEC-0263).

use std::fmt;

use crate::Download;

/// The shortest interval at which a job repeats.
pub const SHORTEST_REPEAT_MS: i64 = 15 * 60 * 1_000;

/// A job's id in its data directory.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct JobId(pub i64);

impl fmt::Display for JobId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// What a job downloads.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum JobRequest {
    /// A forecast (SPEC-0221).
    Forecast(Download),
}

/// A job to add.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NewJob {
    /// What to download.
    pub request: JobRequest,
    /// The higher starts first.
    pub priority: i32,
    /// It does not start before this time, in milliseconds of UTC; `None` for at once.
    pub not_before: Option<i64>,
    /// How long after it succeeded it is due again, in milliseconds; `None` for once.
    pub every: Option<i64>,
}

/// Where a job stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobState {
    /// To be run, once its time has come.
    Waiting,
    /// Being downloaded.
    Running,
    /// Not run until resumed.
    Paused,
    /// Downloaded, and not to be repeated.
    Done,
    /// It cannot be run as asked.
    Failed,
}

/// A job as it is kept.
#[derive(Debug, Clone, PartialEq)]
pub struct Job {
    /// Its id.
    pub id: JobId,
    /// What it downloads.
    pub request: JobRequest,
    /// The higher starts first.
    pub priority: i32,
    /// Where it stands.
    pub state: JobState,
    /// It does not start before this time, in milliseconds of UTC.
    pub not_before: Option<i64>,
    /// How often it repeats, in milliseconds.
    pub every: Option<i64>,
    /// Answers received in the last or present run.
    pub done: usize,
    /// Answers that run asks for; 0 before it is known.
    pub total: usize,
    /// Why the last run did not get everything.
    pub problem: Option<String>,
}

/// Why an operation on jobs failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JobError {
    /// The job is not added.
    BadRequest(String),
    /// There is no job with this id.
    NotFound(JobId),
    /// The stored jobs cannot be read.
    Unreadable(String),
    /// The store failed.
    Failed(String),
}

impl fmt::Display for JobError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadRequest(why) => write!(f, "not added: {why}"),
            Self::NotFound(id) => write!(f, "no job has the id {id}"),
            Self::Unreadable(why) => write!(f, "the jobs cannot be read: {why}"),
            Self::Failed(why) => write!(f, "the jobs failed: {why}"),
        }
    }
}

impl std::error::Error for JobError {}

/// Reading the jobs of one data directory (ADR-0003, the read group).
pub trait JobRead {
    /// Every job, in the order they were added.
    ///
    /// # Errors
    ///
    /// When they cannot be read.
    fn jobs(&self) -> Result<Vec<Job>, JobError>;
}

/// The operations that change the jobs (ADR-0003, the change group).
pub trait JobChange {
    /// Adds a job.
    ///
    /// # Errors
    ///
    /// When it repeats too often or the store fails.
    fn add(&mut self, job: &NewJob) -> Result<JobId, JobError>;

    /// Removes a job and adds another in one change, so that a newer request takes its place.
    /// The old one stops at its next request if it runs.
    ///
    /// # Errors
    ///
    /// As [`JobChange::add`], or when there is no such job; nothing is changed then.
    fn replace(&mut self, id: JobId, job: &NewJob) -> Result<JobId, JobError>;

    /// Keeps a job from running, and stops it at its next request if it runs.
    ///
    /// # Errors
    ///
    /// When there is no such job or the store fails.
    fn pause(&mut self, id: JobId) -> Result<(), JobError>;

    /// Makes a job due at once.
    ///
    /// # Errors
    ///
    /// When there is no such job or the store fails.
    fn resume(&mut self, id: JobId) -> Result<(), JobError>;

    /// Removes a job, and stops it at its next request if it runs.
    ///
    /// # Errors
    ///
    /// When there is no such job or the store fails.
    fn cancel(&mut self, id: JobId) -> Result<(), JobError>;

    /// Runs the jobs that are due, until none is or `go_on` says no; how many were started, or
    /// `None` when another runner has the data directory.
    ///
    /// # Errors
    ///
    /// When the store fails.
    fn run_due(&mut self, go_on: &(dyn Fn() -> bool + Sync)) -> Result<Option<usize>, JobError>;
}
