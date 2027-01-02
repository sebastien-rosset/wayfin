//! Download jobs: what is to be downloaded, kept until it is cancelled (SPEC-0263).

use crate::{TimeRefused, When, Zone};
use std::fmt;

use crate::{
    Area, Download, EmailRequest, ForecastModel, Imported, ModelKind, Position, TideSource,
};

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

/// A forecast asked of Saildocs by email (SPEC-0287).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EmailForecast {
    /// What is asked for: GFS or IFS.
    pub download: Download,
    /// The grid spacing asked for, degrees.
    pub spacing: f64,
}

/// Where an email job stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MailProgress {
    /// The request is to be sent: by the engine when a mail account is set, else by the client,
    /// which then says so with [`JobChange::sent`].
    ToSend(EmailRequest),
    /// Sent, and no reply yet.
    Awaiting {
        /// What was sent.
        request: EmailRequest,
        /// When, in milliseconds of UTC.
        sent_at: i64,
    },
}

/// What a job downloads.
#[derive(Debug, Clone, PartialEq)]
pub enum JobRequest {
    /// A forecast (SPEC-0221).
    Forecast(Download),
    /// The newer time zone file (SPEC-0155).
    TimeZones,
    /// A newer magnetic model (SPEC-0174).
    MagneticModel(ModelKind),
    /// A forecast by email (SPEC-0287).
    Email(EmailForecast),
    /// The forecast for the way to a destination (SPEC-0267).
    Passage(Passage),
    /// NOAA's current forecasts of an area (SPEC-0281).
    Currents {
        /// Where.
        area: Area,
    },
    /// A set of charts that NOAA publishes (SPEC-0269).
    ChartSet(ChartSet),
    /// NOAA's catalogue of its charts (SPEC-0285).
    ChartCatalogue,
    /// A newer coarse map of the world (SPEC-0286).
    WorldMap,
    /// Every chart of NOAA whose coverage meets an area (SPEC-0285).
    ChartArea(Area),
    /// Charts of NOAA by name (SPEC-0285).
    Charts(Vec<String>),
    /// The tide stations of an area (SPEC-0271).
    Tides {
        /// Where.
        area: Area,
        /// From whom.
        source: TideSource,
    },
}

/// One of the sets of charts that NOAA publishes as a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChartSet {
    /// Every cell.
    All,
    /// The cells of a state, by its two capital letters.
    State([u8; 2]),
    /// The cells of a Coast Guard district, by its number.
    District(u8),
}

/// `all`, the two letters of a state, or `cgd` and the number of a district.
impl fmt::Display for ChartSet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::All => f.write_str("all"),
            Self::State([first, second]) => {
                write!(f, "{}{}", char::from(first), char::from(second))
            }
            Self::District(number) => write!(f, "cgd{number}"),
        }
    }
}

/// As [`ChartSet`] is written.
impl std::str::FromStr for ChartSet {
    type Err = ();

    fn from_str(word: &str) -> Result<Self, ()> {
        if word == "all" {
            return Ok(Self::All);
        }
        if let Some(number) = word.strip_prefix("cgd") {
            let number = number.parse().ok().filter(|n| (1..=99).contains(n));
            return number.map(Self::District).ok_or(());
        }
        match word.as_bytes() {
            &[first, second] if first.is_ascii_uppercase() && second.is_ascii_uppercase() => {
                Ok(Self::State([first, second]))
            }
            _ => Err(()),
        }
    }
}

/// A passage whose forecast a job keeps (SPEC-0267).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Passage {
    /// Whose forecast: a global one.
    pub model: ForecastModel,
    /// Where the boat is bound.
    pub destination: PassageEnd,
    /// The speed it is expected to make, in metres a second.
    pub speed: f64,
    /// Wind, gust, pressure, cloud cover and precipitation.
    pub wind: bool,
    /// Wave height, direction and period.
    pub waves: bool,
}

/// What a passage is bound for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PassageEnd {
    /// A position, by the great circle.
    Point(Position),
    /// Every point of the active course still ahead, each leg along its path (SPEC-0280).
    ActiveCourse,
}

/// A job to add.
#[derive(Debug, Clone, PartialEq)]
pub struct NewJob<T = i64> {
    /// What to download.
    pub request: JobRequest,
    /// The higher starts first.
    pub priority: i32,
    /// It does not start before this time; `None` for at once. The instant is kept.
    pub not_before: Option<T>,
    /// How long after it succeeded it is due again, in milliseconds; `None` for once.
    pub every: Option<i64>,
    /// It runs whatever the download policy says.
    pub regardless: bool,
}

/// What a download is of (SPEC-0264).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Category {
    /// Charts.
    Charts,
    /// Weather.
    Weather,
    /// Currents and tides.
    CurrentsAndTides,
    /// What the app looks things up in: time zones, the magnetic model.
    Reference,
}

/// What the connection in use costs, as the crew or a client says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ConnectionClass {
    /// Nobody has said: nothing starts by itself.
    #[default]
    Unmarked,
    /// It costs nothing to use.
    Free,
    /// It is paid by what is received, as cellular is.
    Metered,
    /// Every byte counts, as over satellite.
    Expensive,
}

/// Something the crew switches on that pauses downloads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Situation {
    /// Its name.
    pub name: String,
    /// Whether it is so now.
    pub active: bool,
    /// The categories it pauses.
    pub paused: Vec<Category>,
}

/// The most that may be received over a day and over a month on a connection, in bytes; `None`
/// for any (SPEC-0343).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Allowance {
    /// Over a day of UTC.
    pub day: Option<u64>,
    /// Over a calendar month of UTC.
    pub month: Option<u64>,
}

/// What an allowance is over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Period {
    /// A day.
    Day,
    /// A month.
    Month,
}

/// The bytes the downloads have received on a connection, today and this month.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Received {
    /// Today.
    pub day: u64,
    /// This month.
    pub month: u64,
}

/// What may be downloaded by the jobs, and when (SPEC-0264).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadPolicy {
    /// The connection in use.
    pub connection: ConnectionClass,
    /// The categories a free connection allows.
    pub free: Vec<Category>,
    /// The categories a metered connection allows.
    pub metered: Vec<Category>,
    /// The categories an expensive connection allows.
    pub expensive: Vec<Category>,
    /// The situations.
    pub situations: Vec<Situation>,
    /// The most a job may take by itself on a metered connection, in bytes; `None` for any
    /// (SPEC-0280).
    pub metered_budget: Option<u64>,
    /// As `metered_budget`, on an expensive connection.
    pub expensive_budget: Option<u64>,
    /// The allowance of a metered connection.
    pub metered_allowance: Allowance,
    /// The allowance of an expensive connection.
    pub expensive_allowance: Allowance,
}

impl Default for DownloadPolicy {
    fn default() -> Self {
        use Category::{Charts, CurrentsAndTides, Reference, Weather};
        Self {
            connection: ConnectionClass::Unmarked,
            free: vec![Charts, Weather, CurrentsAndTides, Reference],
            metered: vec![Weather, CurrentsAndTides, Reference],
            expensive: Vec::new(),
            metered_budget: Some(50_000_000),
            expensive_budget: Some(2_000_000),
            metered_allowance: Allowance::default(),
            expensive_allowance: Allowance::default(),
            situations: vec![Situation {
                name: "ocean race".to_owned(),
                active: false,
                paused: vec![Charts, Reference],
            }],
        }
    }
}

/// What keeps a job from running.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Held {
    /// The connection does not allow its category.
    Connection(ConnectionClass),
    /// An active situation pauses its category.
    Situation(String),
    /// It is estimated at this many bytes, more than the connection's budget.
    Budget(u64),
    /// The day's or the month's allowance is used up, or it is estimated at more than is left.
    Allowance(Period),
    /// No mail account is set, so the engine can neither send the request nor collect its reply.
    NoMailAccount,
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

/// The local time a daily job keeps (SPEC-0344).
#[derive(Debug, Clone, PartialEq)]
pub struct LocalRepeat {
    /// The time of day, in milliseconds after midnight.
    pub time_of_day: i64,
    /// Whose clock.
    pub zone: Zone,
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
    /// For a job that repeats at a local time, that time.
    pub repeats_at: Option<LocalRepeat>,
    /// Answers received in the last or present run.
    pub done: usize,
    /// Answers that run asks for; 0 before it is known.
    pub total: usize,
    /// Why the last run did not get everything.
    pub problem: Option<String>,
    /// Whether it runs whatever the download policy says.
    pub regardless: bool,
    /// What keeps it from running.
    pub held: Option<Held>,
    /// For an email job that is not done, where its request stands.
    pub mail: Option<MailProgress>,
    /// The forecast it would ask for now: as requested, or planned for a passage (SPEC-0280).
    pub plan: Option<Download>,
    /// The estimated bytes of a run, for a forecast, a passage and a chart set.
    pub size: Option<u64>,
}

/// Why an operation on jobs failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JobError {
    /// A time of the request names no instant (SPEC-0293).
    Time(TimeRefused),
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
            Self::Time(why) => why.fmt(f),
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

    /// The download policy.
    ///
    /// # Errors
    ///
    /// When it cannot be read.
    fn policy(&self) -> Result<DownloadPolicy, JobError>;

    /// What has been received on a metered or an expensive connection; nothing is counted on
    /// another.
    ///
    /// # Errors
    ///
    /// When it cannot be read.
    fn received(&self, class: ConnectionClass) -> Result<Received, JobError>;
}

/// The operations that change the jobs (ADR-0003, the change group).
pub trait JobChange {
    /// Adds a job.
    ///
    /// # Errors
    ///
    /// When it repeats too often or the store fails.
    fn add(&mut self, job: &NewJob<When>) -> Result<JobId, JobError>;

    /// Removes a job and adds another in one change, so that a newer request takes its place.
    /// The old one stops at its next request if it runs.
    ///
    /// # Errors
    ///
    /// As [`JobChange::add`], or when there is no such job; nothing is changed then.
    fn replace(&mut self, id: JobId, job: &NewJob<When>) -> Result<JobId, JobError>;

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

    /// Sets the download policy; a running job it holds stops at its next request.
    ///
    /// # Errors
    ///
    /// When the store fails.
    fn set_policy(&mut self, policy: &DownloadPolicy) -> Result<(), JobError>;

    /// Says that the client has sent the request of an email job itself.
    ///
    /// # Errors
    ///
    /// When there is no such email job or the store fails.
    fn sent(&mut self, id: JobId) -> Result<(), JobError>;

    /// Gives the file that came in reply to an email job: it is imported and the job is done.
    ///
    /// # Errors
    ///
    /// When there is no such email job, or the file is refused; the job is then unchanged.
    fn reply(&mut self, id: JobId, file: &[u8]) -> Result<Imported, JobError>;

    /// Runs the jobs that are due, until none is or `go_on` says no; how many were started, or
    /// `None` when another runner has the data directory.
    ///
    /// # Errors
    ///
    /// When the store fails.
    fn run_due(&mut self, go_on: &(dyn Fn() -> bool + Sync)) -> Result<Option<usize>, JobError>;
}
