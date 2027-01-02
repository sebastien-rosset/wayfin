//! The queue of download jobs (SPEC-0263): what is due is run, what falls short is run later, and
//! one process runs the jobs of a data directory. The download policy says what waits (SPEC-0264).

use std::fs::{File, TryLockError};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::time::Duration;
use std::time::UNIX_EPOCH;

use self::selection::Selection;
use database::jobs::{self as store, Jobs, Stored};
use database::library::Library;
use engine_api::{
    Area, Category, ChartImportError, ChartSet, CurrentsDownloaded, Download, DownloadPolicy,
    Downloaded, ForecastError, ForecastModel, Held, Imported, Job, JobChange, JobError, JobId,
    JobRead, JobRequest, JobState, LegMethod, MAX_JOB_CELLS, ModelKind, ModelUpdateError,
    ModelUpdated, NewJob, Passage, PassageEnd, Position, SHORTEST_REPEAT_MS, Stop, TideError,
    TideSource, TidesDownloaded, UpdateError, Updated, When, is_cell_name,
};
use engine_api::{ConnectionClass, Received};
use serde_json::{Value, json};

use crate::inputs::computer_clock;

mod email;
mod passage;
pub(crate) mod selection;
mod world;
use crate::download::{Failed, file};
mod policy;
mod repeat;
mod size;
#[cfg(test)]
mod tests;

/// The jobs run at once. Requests to one server still take turns (SPEC-0262).
const AT_ONCE: usize = 3;

/// How long a job waits after each run in a row that fell short, in minutes; the last goes on.
const LATER: [i64; 4] = [1, 5, 15, 60];

const DAY_MS: i64 = 24 * 60 * 60 * 1_000;

/// How often a runner looks for a job that became due.
const LOOK: Duration = Duration::from_secs(1);

/// How a run of a job ended.
#[derive(Debug, Clone)]
pub(crate) enum Outcome {
    /// Everything came.
    Complete,
    /// It was told to stop.
    Stopped,
    /// Not everything came; it may another time.
    Short(String),
    /// It cannot be run as asked.
    Refused(String),
    /// It went as it should and is to be run again after so many milliseconds.
    Later(i64),
}

/// Runs a request within a budget of bytes, telling how far it is and hearing whether to go on.
type Run<'a> =
    dyn Fn(&JobRequest, Option<u64>, &mut dyn FnMut(usize, usize) -> bool) -> Outcome + Sync + 'a;

/// The jobs of a data directory.
#[derive(Debug)]
pub(crate) struct Queue {
    data: PathBuf,
    store: Jobs,
    /// Where the boat is, for a run asked for through `engine-api`.
    here: Option<Position>,
    /// Where the tests have the reference files fetched from.
    #[cfg(test)]
    from: Option<String>,
    /// The chart compiler of the tests.
    #[cfg(test)]
    compiler: Option<PathBuf>,
    /// The world map that came with the program, when the client gave its path; none means the
    /// one beside the program.
    bundled: Option<PathBuf>,
}

impl Queue {
    pub(crate) fn open(data: &Path) -> Result<Self, JobError> {
        Ok(Self {
            data: data.to_owned(),
            store: Jobs::open(data).map_err(failed)?,
            here: None,
            #[cfg(test)]
            from: None,
            #[cfg(test)]
            compiler: None,
            bundled: None,
        })
    }

    /// As [`Queue::open`], with where the boat is.
    pub(crate) fn open_at(data: &Path, here: Option<Position>) -> Result<Self, JobError> {
        Self::open(data).map(|queue| Self { here, ..queue })
    }

    /// This queue, with the path of the world map that came with the program (SPEC-0292).
    pub(crate) fn with_bundled(self, bundled: Option<PathBuf>) -> Self {
        Self { bundled, ..self }
    }

    /// The lock of the directory's one runner; `None` when another has it.
    fn alone(&self) -> Result<Option<File>, JobError> {
        let unusable = |error: std::io::Error| JobError::Failed(error.to_string());
        // Windows locks only a file that is open for reading or writing, and appending is neither.
        let lock = File::options()
            .read(true)
            .append(true)
            .create(true)
            .open(self.data.join("jobs.lock"))
            .map_err(unusable)?;
        match lock.try_lock() {
            Ok(()) => Ok(Some(lock)),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(error)) => Err(unusable(error)),
        }
    }

    /// [`JobChange::run_due`], with the time and what runs a request given.
    fn run_with(
        &mut self,
        now: &(dyn Fn() -> i64 + Sync),
        run: &Run<'_>,
        go_on: &(dyn Fn() -> bool + Sync),
    ) -> Result<Option<usize>, JobError> {
        let Some(_alone) = self.alone()? else {
            return Ok(None);
        };
        // Nobody else runs them, so a job marked as running was left by a process that ended.
        let data = self.data.clone();
        self.store
            .recover(|id| held_by_hand(&data, id))
            .map_err(failed)?;
        let data = self.data.clone();
        let (ended, has_ended) = mpsc::channel();
        std::thread::scope(|threads| {
            let (mut running, mut started) = (0, 0);
            let mut result = Ok(());
            loop {
                while result.is_ok() && running < AT_ONCE && go_on() {
                    // A policy that cannot be read ends the run here.
                    let claimed = self.policy().and_then(|_| {
                        let is_chart = |job: &Stored| {
                            read_request(&job.request)
                                .is_some_and(|request| category(&request) == Category::Charts)
                        };
                        // One chart set at a time: they come from one server, and each that
                        // waited for it would keep another job from starting.
                        let charting = self
                            .store
                            .all()
                            .map_err(failed)?
                            .iter()
                            .any(|job| job.state == store::RUNNING && is_chart(job));
                        let mailing = email::has_account(&data);
                        // Read before the claim's transaction: a byte counted since costs at
                        // most one job that stops at its first request.
                        let used = self.used_now(now())?;
                        // The policy is the one of the claim's own transaction: a job that
                        // has just stopped for it is not taken again on an older one.
                        let may = |job: &Stored, set: Option<&str>| {
                            policy_of(set)
                                .is_ok_and(|policy| held(&policy, mailing, job, used).is_none())
                                && !(charting && is_chart(job))
                        };
                        self.store.claim(now(), may).map_err(failed)
                    });
                    match claimed {
                        Ok(Some(job)) => {
                            let (data, ended, here) = (&data, ended.clone(), self.here);
                            threads.spawn(move || {
                                let mut ended = Ended {
                                    to: ended,
                                    with: Some(Err(JobError::Failed("a job panicked".to_owned()))),
                                };
                                ended.with = Some(run_one(data, here, job, now, run, go_on));
                            });
                            running += 1;
                            started += 1;
                        }
                        Ok(None) => break,
                        Err(error) => result = Err(error),
                    }
                }
                if running == 0 {
                    break;
                }
                // One that ends frees a place; meanwhile another job may have become due.
                if let Ok(done) = has_ended.recv_timeout(LOOK) {
                    running -= 1;
                    result = result.and(done);
                }
            }
            result.map(|()| Some(started))
        })
    }

    /// The bytes counted on a class of connection in the day and the month of `at`.
    fn used(&self, class: i64, at: i64) -> Result<Received, JobError> {
        let day = at.div_euclid(DAY_MS);
        let month = engine_api::utc_text(at);
        let first = month
            .get(..7)
            .and_then(|month| engine_api::utc_millis(&format!("{month}-01T00:00:00Z")))
            .map_or(day, |start| start.div_euclid(DAY_MS));
        let sum = |from| {
            let bytes = self.store.received(from, day, class).map_err(failed)?;
            Ok::<_, JobError>(u64::try_from(bytes).unwrap_or(0))
        };
        Ok(Received {
            day: sum(day)?,
            month: sum(first)?,
        })
    }

    /// [`Queue::used`] of the connection in use; nothing where it is not counted.
    fn used_now(&self, at: i64) -> Result<Received, JobError> {
        match policy::counted(self.policy()?.connection) {
            Some(class) => self.used(class, at),
            None => Ok(Received::default()),
        }
    }

    /// Counts bytes received on the connection in use (SPEC-0343).
    fn count(&mut self, at: i64, bytes: u64) -> Result<(), JobError> {
        let Some(class) = policy::counted(self.policy()?.connection) else {
            return Ok(());
        };
        let bytes = i64::try_from(bytes).unwrap_or(i64::MAX);
        self.store
            .add_received(at.div_euclid(DAY_MS), class, bytes)
            .map_err(failed)
    }

    /// Counts what this thread has received since it was last counted.
    fn count_received(&mut self, at: i64) {
        let bytes = crate::download::take_received();
        // A store that is busy just now keeps them for the next time.
        if bytes > 0 && self.count(at, bytes).is_err() {
            crate::download::note(usize::try_from(bytes).unwrap_or(usize::MAX));
        }
    }

    fn change(&mut self, id: JobId, what: impl FnOnce(&mut Stored)) -> Result<(), JobError> {
        self.store
            .update(id.0, what)
            .map_err(failed)?
            .map(|_| ())
            .ok_or(JobError::NotFound(id))
    }
}

/// Tells the runner that a job's thread has ended, also when it panicked: the runner would
/// otherwise wait for it for ever.
struct Ended {
    to: mpsc::Sender<Result<(), JobError>>,
    with: Option<Result<(), JobError>>,
}

impl Drop for Ended {
    fn drop(&mut self) {
        if let Some(done) = self.with.take() {
            // A runner that is gone needs no telling.
            let _ = self.to.send(done);
        }
    }
}

/// Runs a claimed job and writes how it ended, unless the job was taken from this run meanwhile.
fn run_one(
    data: &Path,
    here: Option<Position>,
    job: Stored,
    now: &(dyn Fn() -> i64 + Sync),
    run: &Run<'_>,
    go_on: &(dyn Fn() -> bool + Sync),
) -> Result<(), JobError> {
    let mut queue = Queue::open(data)?;
    let (id, turn) = (job.id, job.turn);
    let mine = move |job: &Stored| job.state == store::RUNNING && job.turn == turn;
    let allowed = |queue: &Queue, job: &Stored| {
        // A policy that cannot be read just now does not end the download.
        queue.policy().map_or(true, |policy| {
            let used = queue.used_now(now()).unwrap_or_default();
            // What is under way stops only once nothing is left, whatever it was estimated at.
            let spent =
                !job.regardless && policy::left(&policy, used).is_some_and(|(left, _)| left == 0);
            held(&policy, email::has_account(data), job, Received::default()).is_none() && !spent
        })
    };
    let claimed = job.clone();
    // What the budget is must be known before anything is asked.
    let (budget, unknown) = match queue.policy() {
        _ if job.regardless => (None, None),
        Ok(policy) => {
            let used = queue.used_now(now())?;
            let left = policy::left(&policy, used).map(|(left, _)| left);
            let most = policy::budget(&policy).into_iter().chain(left).min();
            (most, None)
        }
        Err(error) => (None, Some(error.to_string())),
    };
    // What this thread received before is another's.
    crate::download::take_received();
    // What a passage asks for was chosen to fit: a smaller budget ends the run, and the next is
    // planned anew.
    let planned_to_fit = !claimed.regardless
        && matches!(read_request(&claimed.request), Some(JobRequest::Passage(_)));
    let tighter = |queue: &Queue| {
        planned_to_fit
            && queue.policy().is_ok_and(|policy| {
                policy::budget(&policy).is_some_and(|now| budget.is_none_or(|then| now < then))
            })
    };
    let claimed_mail = job.mail.clone();
    let mut mail = claimed_mail.clone();
    let outcome = match read_request(&job.request) {
        _ if unknown.is_some() => Outcome::Short(unknown.unwrap_or_default()),
        Some(JobRequest::Email(wanted)) => {
            let go_on = || allowed(&queue, &claimed) && go_on();
            // A job paused and resumed while it sends is not sent twice.
            match email::alone(data, id) {
                Ok(Some(_held)) => email::run(data, &wanted, &mut mail, now(), &go_on),
                Ok(None) => Outcome::Later(60_000),
                Err(error) => Outcome::Short(error.to_string()),
            }
        }
        Some(request) => run(&request, budget, &mut |done, total| {
            queue.count_received(now());
            let kept = queue.store.update(id, |job| {
                if mine(job) {
                    job.done = i64::try_from(done).unwrap_or(i64::MAX);
                    job.total = i64::try_from(total).unwrap_or(i64::MAX);
                }
            });
            // A store that is busy just now does not end the download.
            let still = !matches!(&kept, Ok(found) if !found.as_ref().is_some_and(mine));
            still && allowed(&queue, &claimed) && !tighter(&queue) && go_on()
        }),
        None => Outcome::Refused("what it asks cannot be read".to_owned()),
    };
    queue.count_received(now());
    let next_local = matches!(outcome, Outcome::Complete);
    queue
        .store
        .update(id, |job| {
            // What was sent stays sent, whatever became of the job meanwhile, unless a client
            // has since said otherwise.
            if job.mail == claimed_mail {
                job.mail = mail;
            }
            if mine(job) {
                let at = now();
                end(job, outcome, at);
                // A daily job set for a local time starts when that clock next shows it.
                if next_local
                    && let Some(every) = job.every
                    && let Some(kept) = job.local.as_deref().and_then(repeat::read)
                    && let Some(next) = repeat::next(data, here, &kept, every, at)
                {
                    job.not_before = Some(next);
                }
            }
        })
        .map_err(failed)?;
    Ok(())
}

/// The file a hand download holds locked while it runs.
fn hand_lock(data: &Path, id: i64) -> PathBuf {
    data.join(format!("job-{id}.lock"))
}

fn held_by_hand(data: &Path, id: i64) -> bool {
    std::fs::File::open(hand_lock(data, id))
        .is_ok_and(|file| matches!(file.try_lock(), Err(TryLockError::WouldBlock)))
}

/// Runs a download asked for by hand, kept as a job while it runs (SPEC-0268): `run` is given what
/// records its progress and says whether it is still wanted, and `ended` what its result means.
/// A store that fails does not stop the download.
pub(crate) fn tracked<T>(
    data: &Path,
    request: &JobRequest,
    run: impl FnOnce(&mut dyn FnMut(usize, usize) -> bool) -> T,
    ended: impl FnOnce(&T) -> Outcome,
) -> T {
    let mut lock = None;
    let kept = Queue::open(data).ok().and_then(|mut queue| {
        let hold = |id| {
            lock = std::fs::File::create(hand_lock(data, id))
                .ok()
                .filter(|file| file.try_lock().is_ok());
        };
        let id = queue.store.add_running(&written(request), hold).ok()?;
        Some((queue, id))
    });
    let Some((mut queue, id)) = kept else {
        return run(&mut |_, _| true);
    };
    crate::download::take_received();
    let result = run(&mut |done, total| {
        queue.count_received(computer_clock());
        let found = queue.store.update(id, |job| {
            if job.state == store::RUNNING {
                job.done = i64::try_from(done).unwrap_or(i64::MAX);
                job.total = i64::try_from(total).unwrap_or(i64::MAX);
            }
        });
        // A store that is busy just now does not end the download.
        !matches!(&found, Ok(job) if job.as_ref().is_none_or(|job| job.state != store::RUNNING))
    });
    queue.count_received(computer_clock());
    let outcome = ended(&result);
    // One that was paused, cancelled or taken meanwhile is left as it is. What cannot be written
    // here is found by the next runner, and downloaded again.
    if matches!(outcome, Outcome::Short(_)) {
        let _ = queue.store.update(id, |job| {
            if job.state == store::RUNNING {
                end(job, outcome, computer_clock());
            }
        });
    } else {
        let running = queue.store.update(id, |_| {});
        if matches!(&running, Ok(Some(job)) if job.state == store::RUNNING) {
            let _ = queue.store.remove(id);
        }
    }
    drop(lock);
    let _ = std::fs::remove_file(hand_lock(data, id));
    result
}

/// What a request is of.
fn category(request: &JobRequest) -> Category {
    match request {
        JobRequest::Forecast(_) | JobRequest::Passage(_) | JobRequest::Email(_) => {
            Category::Weather
        }
        JobRequest::ChartSet(_)
        | JobRequest::ChartCatalogue
        | JobRequest::ChartArea(_)
        | JobRequest::Charts(_) => Category::Charts,
        JobRequest::Tides { .. } | JobRequest::Currents { .. } => Category::CurrentsAndTides,
        JobRequest::TimeZones | JobRequest::MagneticModel(_) | JobRequest::WorldMap => {
            Category::Reference
        }
    }
}

/// What keeps a stored job from running. `mailing` is whether a mail account is set.
fn held(policy: &DownloadPolicy, mailing: bool, job: &Stored, used: Received) -> Option<Held> {
    // One that cannot be read is let through, to fail for what it is.
    let request = read_request(&job.request)?;
    // Without an account the client sends and answers, whatever the job is allowed.
    if !mailing && matches!(request, JobRequest::Email(_)) {
        return Some(Held::NoMailAccount);
    }
    if job.regardless {
        return None;
    }
    policy::holds(policy, category(&request)).or_else(|| {
        // A passage is made to fit instead.
        let size = estimated(&request);
        if let Some((left, period)) = policy::left(policy, used)
            && (left == 0 || size.is_some_and(|size| size > left))
        {
            return Some(Held::Allowance(period));
        }
        let size = size?;
        (size > policy::budget(policy)?).then_some(Held::Budget(size))
    })
}

/// The size of what a request asks for, where it says.
fn estimated(request: &JobRequest) -> Option<u64> {
    match request {
        JobRequest::Forecast(wanted) => Some(size::forecast(wanted)),
        JobRequest::ChartSet(set) => Some(size::chart_set(*set)),
        JobRequest::Currents { area } => Some(crate::forecast::noaa::estimate(*area)),
        JobRequest::Email(wanted) => email::request(wanted)
            .ok()
            .map(|request| request.estimated_bytes),
        JobRequest::ChartCatalogue => Some(selection::CATALOGUE_BYTES),
        JobRequest::WorldMap => Some(world::BYTES),
        _ => None,
    }
}

/// What a job is after a run.
fn end(job: &mut Stored, outcome: Outcome, now: i64) {
    match outcome {
        Outcome::Later(after) => {
            job.attempts = 0;
            job.problem = None;
            job.not_before = Some(now.saturating_add(after));
            job.state = store::WAITING;
        }
        Outcome::Complete => {
            job.mail = None;
            job.attempts = 0;
            job.problem = None;
            job.not_before = job.every.map(|every| now.saturating_add(every));
            job.state = if job.every.is_some() {
                store::WAITING
            } else {
                store::DONE
            };
        }
        Outcome::Stopped => job.state = store::WAITING,
        Outcome::Short(why) => {
            let at = usize::try_from(job.attempts).unwrap_or(usize::MAX);
            let minutes = LATER[at.min(LATER.len() - 1)];
            job.attempts = job.attempts.saturating_add(1);
            job.problem = Some(why);
            job.not_before = Some(now.saturating_add(minutes * 60_000));
            job.state = store::WAITING;
        }
        Outcome::Refused(why) => {
            job.problem = Some(why);
            job.state = store::FAILED;
        }
    }
}

impl JobRead for Queue {
    fn jobs(&self) -> Result<Vec<Job>, JobError> {
        let policy = self.policy()?;
        let mailing = email::has_account(&self.data);
        let used = self.used_now(computer_clock())?;
        // Read once for all jobs, and only when one asks for cells: it is large. One that cannot
        // be read gives no sizes, and the run says what is wrong with it.
        let mut catalogue = None;
        let mut cells_size = |request: &JobRequest| {
            let selection = match request {
                JobRequest::ChartArea(area) => Selection::Area(area),
                JobRequest::Charts(names) => Selection::Named(names),
                _ => return None,
            };
            let held =
                catalogue.get_or_insert_with(|| selection::marked(&self.data).ok().flatten());
            held.as_ref().map(|held| selection::size(held, selection))
        };
        self.store
            .all()
            .map_err(failed)?
            .into_iter()
            .map(|stored| {
                let held = held(&policy, mailing, &stored, used);
                let kept = stored.mail.clone();
                let budget = policy::budget(&policy).filter(|_| !stored.regardless);
                job(stored).map(|job| {
                    let plan = match job.request {
                        JobRequest::Forecast(wanted) => Some(wanted),
                        JobRequest::Passage(of) => self
                            .here
                            .and_then(|here| planned(&self.data, here, &of, budget).ok()?),
                        _ => None,
                    };
                    let size = plan
                        .map(|wanted| size::forecast(&wanted))
                        .or_else(|| estimated(&job.request))
                        .or_else(|| cells_size(&job.request));
                    let mail = match job.request {
                        JobRequest::Email(wanted) if job.state != JobState::Done => {
                            email::progress(&wanted, kept.as_deref())
                        }
                        _ => None,
                    };
                    Job {
                        held,
                        mail,
                        plan,
                        size,
                        ..job
                    }
                })
            })
            .collect()
    }

    fn policy(&self) -> Result<DownloadPolicy, JobError> {
        policy_of(self.store.policy().map_err(failed)?.as_deref())
    }

    fn received(&self, class: ConnectionClass) -> Result<Received, JobError> {
        match policy::counted(class) {
            Some(class) => self.used(class, computer_clock()),
            None => Ok(Received::default()),
        }
    }
}

/// The policy that a store holds as `set`.
fn policy_of(set: Option<&str>) -> Result<DownloadPolicy, JobError> {
    match set {
        None => Ok(DownloadPolicy::default()),
        Some(text) => policy::read(text)
            .ok_or_else(|| JobError::Unreadable("a damaged download policy".to_owned())),
    }
}

/// Whether a passage can be planned: a global source, and a speed a boat makes.
fn checked_passage(of: &Passage) -> Result<(), JobError> {
    use ForecastModel::{Aifs, Gfs, Ifs};
    let why = if !matches!(of.model, Gfs | Ifs | Aifs) {
        "a passage takes GFS, IFS or AIFS, which are global"
    } else if !(0.25..=50.0).contains(&of.speed) {
        "the speed is from 0.5 to 97 knots"
    } else if !(of.wind || of.waves) {
        "neither wind nor waves is asked for"
    } else {
        return Ok(());
    };
    Err(JobError::BadRequest(why.to_owned()))
}

/// Whether a job may be added.
fn checked(new: &NewJob) -> Result<(), JobError> {
    if let JobRequest::Passage(of) = &new.request {
        checked_passage(of)?;
    }
    if let JobRequest::Email(wanted) = &new.request {
        email::request(wanted).map_err(|error| JobError::BadRequest(error.to_string()))?;
    }
    match &new.request {
        JobRequest::ChartArea(area) if !chart::catalogue::is_area(area) => {
            return Err(JobError::BadRequest("that is not an area".to_owned()));
        }
        JobRequest::Charts(names)
            if !(1..=MAX_JOB_CELLS).contains(&names.len())
                || !names.iter().all(|name| is_cell_name(name)) =>
        {
            return Err(JobError::BadRequest(format!(
                "a job takes 1 to {MAX_JOB_CELLS} cells, each named with capital letters and digits"
            )));
        }
        _ => {}
    }
    if let JobRequest::Tides { area, .. } = new.request {
        crate::tides::checked(area).map_err(|error| JobError::BadRequest(error.to_string()))?;
    }
    if let JobRequest::Currents { area } = new.request {
        crate::forecast::noaa::checked(area, crate::forecast::noaa::MODELS)
            .map_err(|why| JobError::BadRequest(why.to_owned()))?;
    }
    if new.every.is_some_and(|every| every < SHORTEST_REPEAT_MS) {
        return Err(JobError::BadRequest(
            "it repeats more often than every 15 minutes".to_owned(),
        ));
    }
    Ok(())
}

impl Queue {
    /// A job as it is kept: its start resolved once (SPEC-0293).
    fn resolved(&self, new: &NewJob<When>) -> Result<NewJob, JobError> {
        let not_before = new
            .not_before
            .clone()
            .map(|when| crate::local_time::at_data(&self.data, "not before", when))
            .transpose()
            .map_err(JobError::Time)?;
        Ok(NewJob {
            request: new.request.clone(),
            priority: new.priority,
            not_before,
            every: new.every,
            regardless: new.regardless,
        })
    }
}

/// A job as the store takes it.
fn kept_as<'a>(new: &NewJob, request: &'a str, local: Option<&'a str>) -> store::New<'a> {
    store::New {
        request,
        priority: i64::from(new.priority),
        not_before: new.not_before,
        every: new.every,
        regardless: new.regardless,
        local,
    }
}

impl JobChange for Queue {
    fn add(&mut self, new: &NewJob<When>) -> Result<JobId, JobError> {
        let local = repeat::kept(new).map(|kept| repeat::written(&kept));
        let new = &self.resolved(new)?;
        checked(new)?;
        self.store
            .add(&kept_as(new, &written(&new.request), local.as_deref()))
            .map(JobId)
            .map_err(failed)
    }

    fn replace(&mut self, id: JobId, new: &NewJob<When>) -> Result<JobId, JobError> {
        let local = repeat::kept(new).map(|kept| repeat::written(&kept));
        let new = &self.resolved(new)?;
        checked(new)?;
        self.store
            .replace(
                id.0,
                &kept_as(new, &written(&new.request), local.as_deref()),
            )
            .map_err(failed)?
            .map(JobId)
            .ok_or(JobError::NotFound(id))
    }

    fn pause(&mut self, id: JobId) -> Result<(), JobError> {
        self.change(id, |job| job.state = store::PAUSED)
    }

    fn resume(&mut self, id: JobId) -> Result<(), JobError> {
        self.change(id, |job| {
            job.not_before = None;
            job.attempts = 0;
            // One that ended is asked again from the start.
            if matches!(job.state, store::DONE | store::FAILED) {
                job.mail = None;
            }
            // One that runs goes on.
            if job.state != store::RUNNING {
                job.state = store::WAITING;
            }
        })
    }

    fn cancel(&mut self, id: JobId) -> Result<(), JobError> {
        if self.store.remove(id.0).map_err(failed)? {
            Ok(())
        } else {
            Err(JobError::NotFound(id))
        }
    }

    fn sent(&mut self, id: JobId) -> Result<(), JobError> {
        self.sent_at(id, computer_clock())
    }

    fn reply(&mut self, id: JobId, file: &[u8]) -> Result<Imported, JobError> {
        self.answered(id, file, computer_clock())
    }

    fn set_policy(&mut self, policy: &DownloadPolicy) -> Result<(), JobError> {
        self.store
            .set_policy(&policy::written(policy))
            .map_err(failed)
    }

    fn run_due(&mut self, go_on: &(dyn Fn() -> bool + Sync)) -> Result<Option<usize>, JobError> {
        let here = self.here;
        self.run_from(&move || here, go_on)
    }
}

/// Where the boat is now, when it is known and fresh.
type Here<'a> = dyn Fn() -> Option<Position> + Sync + 'a;

impl Queue {
    /// Runs the due jobs, asking where the boat is when a job needs to know.
    fn run_from(
        &mut self,
        here: &Here<'_>,
        go_on: &(dyn Fn() -> bool + Sync),
    ) -> Result<Option<usize>, JobError> {
        let files = Files {
            data: self.data.clone(),
            here,
            #[cfg(test)]
            from: self.from.clone(),
            #[cfg(test)]
            compiler: self.compiler.clone(),
            bundled: self.bundled.clone(),
        };
        let download =
            move |request: &JobRequest,
                  budget: Option<u64>,
                  progress: &mut dyn FnMut(usize, usize) -> bool| {
                files.download(request, budget, progress)
            };
        self.run_with(&computer_clock, &download, go_on)
    }
}

/// What a run of a request works on.
struct Files<'a> {
    data: PathBuf,
    here: &'a Here<'a>,
    #[cfg(test)]
    from: Option<String>,
    /// The chart compiler of the tests.
    #[cfg(test)]
    compiler: Option<PathBuf>,
    bundled: Option<PathBuf>,
}

impl Files<'_> {
    /// Runs a request against its server.
    fn download(
        &self,
        request: &JobRequest,
        budget: Option<u64>,
        progress: &mut dyn FnMut(usize, usize) -> bool,
    ) -> Outcome {
        match request {
            JobRequest::Forecast(wanted) => forecast(&self.data, wanted, progress),
            JobRequest::Passage(of) => match (self.here)() {
                None => Outcome::Short("the boat's position is not known".to_owned()),
                Some(here) => match planned(&self.data, here, of, budget) {
                    Ok(None) => Outcome::Complete,
                    Ok(Some(wanted)) => forecast(&self.data, &wanted, progress),
                    Err(why) => Outcome::Short(why),
                },
            },
            // Run by the queue itself, which keeps what it has sent.
            JobRequest::Email(_) => Outcome::Refused("it is not a download".to_owned()),
            JobRequest::TimeZones => {
                let zones = crate::local_time::Zones::load(&self.data).0;
                #[cfg(test)]
                let zones = match &self.from {
                    Some(from) => zones.fetching_from(format!("{from}/timezones.tzf"), false),
                    None => zones,
                };
                zones_ended(&zones.update())
            }
            JobRequest::MagneticModel(kind) => {
                let models = crate::magnetic::Store::load(&self.data).0;
                #[cfg(test)]
                let models = match &self.from {
                    Some(from) => models.fetching_from(from.clone(), false),
                    None => models,
                };
                let today = crate::magnetic::date_of(computer_clock());
                model_ended(&models.update_and(*kind, today, |_| {}))
            }
            JobRequest::ChartSet(set) => self.chart_set(*set, progress),
            JobRequest::ChartCatalogue => self.chart_catalogue(progress),
            JobRequest::WorldMap => self.world_map(progress),
            JobRequest::ChartArea(area) => self.cells(Selection::Area(area), budget, progress),
            JobRequest::Charts(names) => self.cells(Selection::Named(names), budget, progress),
            JobRequest::Tides { area, source } => self.tides(*area, *source, progress),
            JobRequest::Currents { area } => self.currents(*area, progress),
        }
    }
}

impl Files<'_> {
    /// Fetches NOAA's current forecasts of an area (SPEC-0281).
    fn currents(&self, area: Area, progress: &mut dyn FnMut(usize, usize) -> bool) -> Outcome {
        let done = crate::forecast::Forecasts::open(&self.data).and_then(|mut forecasts| {
            #[cfg(test)]
            if let Some(from) = &self.from {
                forecasts.fetching_currents_from(from.clone());
            }
            forecasts.fetch_currents(area, progress)
        });
        currents_ended(&done)
    }

    /// Fetches the tide stations of an area (SPEC-0271).
    fn tides(
        &self,
        area: Area,
        source: TideSource,
        progress: &mut dyn FnMut(usize, usize) -> bool,
    ) -> Outcome {
        let done = crate::tides::Tides::open(&self.data).and_then(|mut tides| {
            #[cfg(test)]
            if let Some(from) = &self.from {
                tides.fetching_from(from.clone());
            }
            tides.fetch(area, source, progress)
        });
        tides_ended(&done)
    }
}

/// What a passage job asks for from `here`, within a budget; `None` once nothing is ahead, and
/// why when it cannot be told.
fn planned(
    data: &Path,
    here: Position,
    of: &Passage,
    budget: Option<u64>,
) -> Result<Option<Download>, String> {
    let way = match of.destination {
        PassageEnd::Point(to) => vec![(to, LegMethod::GreatCircle)],
        PassageEnd::ActiveCourse => {
            let course = Library::open(data)
                .and_then(|library| library.active_course())
                .map_err(|error| error.to_string())?
                .ok_or("no course is followed")?;
            let last = course.index + 1 >= course.points.len();
            let ahead = if course.arrived && last {
                &[][..]
            } else {
                course.points.get(course.index..).unwrap_or_default()
            };
            ahead
                .iter()
                .map(|point| (point.position, point.leg.method))
                .collect()
        }
    };
    let Some(wanted) = passage::plan(here, &way, of) else {
        return Ok(None);
    };
    match budget {
        None => Ok(Some(wanted)),
        Some(budget) => passage::fit(wanted, budget).map(Some).ok_or_else(|| {
            "the forecast is over what this connection's budget or allowance leaves, even at its \
             smallest"
                .to_owned()
        }),
    }
}

/// What a tide download came to.
pub(crate) fn tides_ended(done: &Result<TidesDownloaded, TideError>) -> Outcome {
    match done {
        Ok(done) if done.stopped => Outcome::Stopped,
        Ok(done) if done.unanswered || (done.stations == 0 && !done.failed.is_empty()) => {
            Outcome::Short(done.failed.first().map_or_else(
                || "the server stopped answering".to_owned(),
                |(id, why)| format!("station {id}: {why}"),
            ))
        }
        Ok(_) => Outcome::Complete,
        Err(TideError::BadRequest(why)) => Outcome::Refused(why.clone()),
        Err(error) => Outcome::Short(error.to_string()),
    }
}

/// What a current download came to.
pub(crate) fn currents_ended(done: &Result<CurrentsDownloaded, ForecastError>) -> Outcome {
    match done {
        Ok(done) if done.stopped => Outcome::Stopped,
        Ok(done) => done
            .models
            .iter()
            .find_map(|model| Some((&model.model, model.failed.as_ref()?)))
            .map_or(Outcome::Complete, |(model, why)| {
                Outcome::Short(format!("{model}: {why}"))
            }),
        Err(ForecastError::BadRequest(why)) => Outcome::Refused(why.clone()),
        Err(error) => Outcome::Short(error.to_string()),
    }
}

/// Where NOAA publishes its sets.
const CHART_SETS: &str = "https://charts.noaa.gov/ENCs";
/// The most a set may be, well over the whole of NOAA's.
const MOST_SET: u64 = 2 << 30;
/// How long a fetched set is compiled without asking the server again.
const FRESH: Duration = Duration::from_secs(24 * 60 * 60);

impl Files<'_> {
    /// Fetches a chart set and compiles it (SPEC-0269).
    fn chart_set(&self, set: ChartSet, progress: &mut dyn FnMut(usize, usize) -> bool) -> Outcome {
        let name = match set {
            ChartSet::All => "All_ENCs.zip".to_owned(),
            ChartSet::State(_) => format!("{set}_ENCs.zip"),
            ChartSet::District(number) => format!("{number:02}CGD_ENCs.zip"),
        };
        let (from, https) = (CHART_SETS, true);
        #[cfg(test)]
        let (from, https) = self
            .from
            .as_deref()
            .map_or((from, https), |from| (from, false));
        let folder = self.data.join("charts-incoming");
        if let Err(error) = std::fs::create_dir_all(&folder) {
            return Outcome::Short(format!("{}: {error}", folder.display()));
        }
        let into = folder.join(&name);
        let (compiled, tag) = (
            file::beside(&into, ".compiled"),
            file::beside(&into, ".tag"),
        );
        // A file fetched a while ago and not yet compiled may not be the server's any more.
        let refused = file::beside(&into, ".refused");
        let age = std::fs::metadata(&into)
            .and_then(|file| file.modified())
            .map(|written| {
                let written = written.duration_since(UNIX_EPOCH).unwrap_or_default();
                let now = Duration::from_millis(u64::try_from(computer_clock()).unwrap_or(0));
                now.saturating_sub(written)
            })
            .ok();
        if age.is_none_or(|age| age >= FRESH) {
            let tag_of = match age {
                Some(_) => &tag,
                None if refused.exists() => &refused,
                None => &compiled,
            };
            let known = std::fs::read_to_string(tag_of).ok();
            let mut said = None;
            let got = file::get_file(
                &crate::download::agent(https),
                &format!("{from}/{name}"),
                &into,
                known.as_deref(),
                MOST_SET,
                &mut |there, total| {
                    let mebibytes = |bytes: u64| usize::try_from(bytes >> 20).unwrap_or(usize::MAX);
                    // Told once a mebibyte: each telling is a write. With nothing there yet, as
                    // while waiting for the server, each asking is a telling.
                    there > 0 && said.replace(mebibytes(there)) == Some(mebibytes(there))
                        || progress(mebibytes(there), mebibytes(total))
                },
            );
            match got {
                Ok(file::Got::Unchanged) if age.is_some() => {}
                Ok(file::Got::Unchanged) if refused.exists() => {
                    return Outcome::Short(
                        "the server still has the set that could not be read".to_owned(),
                    );
                }
                Ok(file::Got::Unchanged) => return Outcome::Complete,
                Ok(file::Got::File(_)) => {}
                Err(Failed::Stopped) => return Outcome::Stopped,
                Err(why @ Failed::Status(404)) => return Outcome::Refused(why.to_string()),
                Err(why) => return Outcome::Short(why.to_string()),
            }
        }
        let stop = Stop::default();
        let mut library =
            crate::charts::library::Library::new(&self.data, self.compiler().as_deref());
        let added = library.add_set_watched(
            &into,
            &mut |_| {
                if !progress(0, 0) {
                    stop.stop();
                }
            },
            &stop,
        );
        match added {
            Ok(_) => {
                // What cannot be written here means the file is fetched again another time.
                if std::fs::rename(&tag, &compiled).is_err() {
                    let _ = std::fs::remove_file(&compiled);
                }
                let _ = std::fs::remove_file(&into);
                let _ = std::fs::remove_file(&refused);
                Outcome::Complete
            }
            Err(ChartImportError::Cancelled { .. }) => Outcome::Stopped,
            Err(error) => {
                // A file that is no set is not fetched again until the server's is another; one
                // the compiler never read is kept.
                if matches!(error, ChartImportError::NotAnExchangeSet(_)) {
                    // Without a tag the next run fetches it again, which only costs the data.
                    let _ = std::fs::rename(&tag, &refused);
                    let _ = std::fs::remove_file(&into);
                }
                Outcome::Short(error.to_string())
            }
        }
    }
}

/// A file that is no newer than the one held is what was wanted; anything else may pass.
pub(crate) fn zones_ended(done: &Result<Updated, UpdateError>) -> Outcome {
    match done {
        Ok(_) | Err(UpdateError::Older) => Outcome::Complete,
        Err(error) => Outcome::Short(error.to_string()),
    }
}

/// As [`zones_ended`].
pub(crate) fn model_ended(done: &Result<ModelUpdated, ModelUpdateError>) -> Outcome {
    match done {
        Ok(_) | Err(ModelUpdateError::Older) => Outcome::Complete,
        Err(error) => Outcome::Short(error.to_string()),
    }
}

fn forecast(
    data: &Path,
    wanted: &Download,
    progress: &mut dyn FnMut(usize, usize) -> bool,
) -> Outcome {
    let done = crate::forecast::Forecasts::open(data)
        .and_then(|mut forecasts| forecasts.fetch(wanted, progress));
    forecast_ended(&done)
}

/// What a forecast download came to.
pub(crate) fn forecast_ended(done: &Result<Downloaded, ForecastError>) -> Outcome {
    match done {
        Ok(done) if done.stopped => Outcome::Stopped,
        Ok(done) => done
            .products
            .iter()
            .find_map(|product| product.failed.as_ref())
            .map_or(Outcome::Complete, |(hour, why)| {
                Outcome::Short(format!("hour {hour}: {why}"))
            }),
        Err(ForecastError::BadRequest(why)) => Outcome::Refused(why.clone()),
        Err(error) => Outcome::Short(error.to_string()),
    }
}

/// Runs the due jobs of a directory until `stop` is set, for a running engine. A directory with no
/// jobs is not given a store.
pub(crate) fn run_while(
    data: &Path,
    stop: &Arc<AtomicBool>,
    here: &(dyn Fn() -> Option<Position> + Sync),
    bundled: &(dyn Fn() -> Option<PathBuf> + Sync),
) {
    let go_on = || !stop.load(Ordering::Acquire);
    while go_on() {
        if data.join(store::FILE).exists() {
            // A client that reads the jobs is told what is wrong with their store.
            let _ = Queue::open(data)
                .and_then(|queue| queue.with_bundled(bundled()).run_from(here, &go_on));
        }
        wait(LOOK);
    }
}

#[allow(clippy::disallowed_methods)]
fn wait(length: Duration) {
    std::thread::sleep(length);
}

fn failed(error: database::jobs::Unusable) -> JobError {
    use database::jobs::Unusable;
    match error {
        Unusable::Unreadable(why) => JobError::Unreadable(why),
        Unusable::Busy(why) | Unusable::Failed(why) => JobError::Failed(why),
    }
}

/// A stored job as a client reads it.
fn job(stored: Stored) -> Result<Job, JobError> {
    let damaged = || JobError::Unreadable(format!("job {} is damaged", stored.id));
    Ok(Job {
        id: JobId(stored.id),
        request: read_request(&stored.request).ok_or_else(damaged)?,
        priority: i32::try_from(stored.priority).map_err(|_| damaged())?,
        state: match stored.state {
            store::WAITING => JobState::Waiting,
            store::RUNNING => JobState::Running,
            store::PAUSED => JobState::Paused,
            store::DONE => JobState::Done,
            store::FAILED => JobState::Failed,
            _ => return Err(damaged()),
        },
        not_before: stored.not_before,
        every: stored.every,
        repeats_at: stored.local.as_deref().and_then(repeat::read),
        done: usize::try_from(stored.done).map_err(|_| damaged())?,
        total: usize::try_from(stored.total).map_err(|_| damaged())?,
        problem: stored.problem,
        regardless: stored.regardless,
        held: None,
        mail: None,
        plan: None,
        size: None,
    })
}

const MODELS: [(ForecastModel, &str); 6] = [
    (ForecastModel::Gfs, "gfs"),
    (ForecastModel::Ifs, "ifs"),
    (ForecastModel::Aifs, "aifs"),
    (ForecastModel::Arome, "arome"),
    (ForecastModel::Hrrr, "hrrr"),
    (ForecastModel::IconEu, "icon-eu"),
];

/// A request as the store keeps it.
fn written(request: &JobRequest) -> String {
    let wanted = match request {
        JobRequest::Forecast(wanted) => wanted,
        JobRequest::TimeZones => return json!({ "kind": "time zones" }).to_string(),
        JobRequest::Email(wanted) => return email::written(wanted).to_string(),
        JobRequest::ChartCatalogue => return json!({ "kind": "chart catalogue" }).to_string(),
        JobRequest::WorldMap => return json!({ "kind": "world map" }).to_string(),
        JobRequest::ChartArea(area) => {
            return json!({
                "kind": "chart area",
                "area": [area.south, area.west, area.north, area.east],
            })
            .to_string();
        }
        JobRequest::Charts(names) => {
            return json!({ "kind": "charts", "names": names }).to_string();
        }
        JobRequest::Tides { area, source } => {
            let from = match source {
                TideSource::Automatic => "automatic",
                TideSource::Noaa => "noaa",
                TideSource::OpenWaters => "openwaters",
            };
            return json!({
                "kind": "tides",
                "area": [area.south, area.west, area.north, area.east],
                "from": from,
            })
            .to_string();
        }
        JobRequest::Currents { area } => {
            return json!({
                "kind": "currents",
                "area": [area.south, area.west, area.north, area.east],
            })
            .to_string();
        }
        JobRequest::ChartSet(set) => {
            return json!({ "kind": "chart set", "set": set.to_string() }).to_string();
        }
        JobRequest::MagneticModel(kind) => {
            let high = *kind == ModelKind::High;
            return json!({ "kind": "magnetic model", "high": high }).to_string();
        }
        JobRequest::Passage(of) => {
            return json!({
                "kind": "passage",
                "model": model_name(of.model),
                "to": match of.destination {
                    PassageEnd::Point(to) => {
                        json!([to.latitude_degrees(), to.longitude_degrees()])
                    }
                    PassageEnd::ActiveCourse => json!("course"),
                },
                "speed": of.speed,
                "wind": of.wind,
                "waves": of.waves,
            })
            .to_string();
        }
    };
    let model = model_name(wanted.model);
    let area = wanted.area;
    json!({
        "kind": "forecast",
        "model": model,
        "area": [area.south, area.west, area.north, area.east],
        "wind": wanted.wind,
        "waves": wanted.waves,
        "hours": wanted.hours,
        "step": wanted.step,
    })
    .to_string()
}

fn model_name(model: ForecastModel) -> &'static str {
    MODELS
        .iter()
        .find(|(known, _)| *known == model)
        .map_or("", |(_, name)| name)
}

fn read_request(text: &str) -> Option<JobRequest> {
    let value: Value = serde_json::from_str(text).ok()?;
    match value.get("kind")?.as_str()? {
        "forecast" => {}
        "email" => return email::read(&value),
        "time zones" => return Some(JobRequest::TimeZones),
        "chart catalogue" => return Some(JobRequest::ChartCatalogue),
        "world map" => return Some(JobRequest::WorldMap),
        "chart area" => {
            let edge = |at: usize| value.get("area")?.get(at)?.as_f64();
            return Some(JobRequest::ChartArea(Area {
                south: edge(0)?,
                west: edge(1)?,
                north: edge(2)?,
                east: edge(3)?,
            }));
        }
        "charts" => {
            let names = value.get("names")?.as_array()?;
            let names = names.iter().map(|name| name.as_str().map(str::to_owned));
            return names.collect::<Option<_>>().map(JobRequest::Charts);
        }
        "magnetic model" => {
            let high = value.get("high")?.as_bool()?;
            let kind = if high {
                ModelKind::High
            } else {
                ModelKind::Standard
            };
            return Some(JobRequest::MagneticModel(kind));
        }
        "tides" => {
            let edge = |at: usize| value.get("area")?.get(at)?.as_f64();
            let area = Area {
                south: edge(0)?,
                west: edge(1)?,
                north: edge(2)?,
                east: edge(3)?,
            };
            let source = match value.get("from")?.as_str()? {
                "automatic" => TideSource::Automatic,
                "noaa" => TideSource::Noaa,
                "openwaters" => TideSource::OpenWaters,
                _ => return None,
            };
            return Some(JobRequest::Tides { area, source });
        }
        "currents" => {
            let edge = |at: usize| value.get("area")?.get(at)?.as_f64();
            return Some(JobRequest::Currents {
                area: Area {
                    south: edge(0)?,
                    west: edge(1)?,
                    north: edge(2)?,
                    east: edge(3)?,
                },
            });
        }
        "chart set" => {
            let set = value.get("set")?.as_str()?.parse().ok()?;
            return Some(JobRequest::ChartSet(set));
        }
        "passage" => {
            let name = value.get("model")?.as_str()?;
            let to = value.get("to")?;
            let degrees = |at: usize| to.get(at)?.as_f64();
            let destination = if to.as_str() == Some("course") {
                PassageEnd::ActiveCourse
            } else {
                PassageEnd::Point(Position::from_degrees(degrees(0)?, degrees(1)?).ok()?)
            };
            return Some(JobRequest::Passage(Passage {
                model: MODELS.iter().find(|(_, known)| *known == name)?.0,
                destination,
                speed: value.get("speed")?.as_f64()?,
                wind: value.get("wind")?.as_bool()?,
                waves: value.get("waves")?.as_bool()?,
            }));
        }
        _ => return None,
    }
    let name = value.get("model")?.as_str()?;
    let (model, _) = MODELS.iter().find(|(_, known)| *known == name)?;
    let edge = |at: usize| value.get("area")?.get(at)?.as_f64();
    let number = |key: &str| u32::try_from(value.get(key)?.as_u64()?).ok();
    Some(JobRequest::Forecast(Download {
        model: *model,
        area: Area {
            south: edge(0)?,
            west: edge(1)?,
            north: edge(2)?,
            east: edge(3)?,
        },
        wind: value.get("wind")?.as_bool()?,
        waves: value.get("waves")?.as_bool()?,
        hours: number("hours")?,
        step: number("step")?,
    }))
}
