//! SPEC-0263: the queue of download jobs.

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::sync::{Mutex, mpsc};
use std::time::Duration;

use engine_api::{
    Area, Category, ChartSet, ConnectionClass, Download, DownloadPolicy, ForecastModel, Held, Job,
    JobChange, JobError, JobId, JobRead, JobRequest, JobState, ModelKind, NewJob, Passage,
    PassageEnd, Position, Situation, When,
};

use super::{Outcome, Queue, written};

mod allowance;
mod budget;
mod repeat;
mod tides;

const MINUTE: i64 = 60_000;

/// The longest a test may take with its directory; each takes under a second.
const PATIENCE: Duration = Duration::from_secs(60);

struct Directory(PathBuf, #[allow(dead_code)] mpsc::Sender<()>);

/// Ends the tests when one is still at it after [`PATIENCE`]: a runner that never ends would
/// otherwise hang them, and a test cannot stop a thread.
fn watchdog() -> mpsc::Sender<()> {
    let (done, is_done) = mpsc::channel();
    std::thread::spawn(move || {
        if is_done.recv_timeout(PATIENCE) == Err(mpsc::RecvTimeoutError::Timeout) {
            std::process::abort();
        }
    });
    done
}

impl Directory {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "jobs-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, SeqCst)
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("directory");
        Self(path, watchdog())
    }

    /// The queue, with the policy as it is.
    fn open_as_it_is(&self) -> Queue {
        Queue::open(&self.0).expect("open")
    }

    /// The queue, on a free connection.
    fn open(&self) -> Queue {
        let mut queue = Queue::open(&self.0).expect("open");
        let policy = DownloadPolicy {
            connection: ConnectionClass::Free,
            ..queue.policy().expect("policy")
        };
        queue.set_policy(&policy).expect("set");
        queue
    }
}

impl Drop for Directory {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn request(hours: u32) -> JobRequest {
    JobRequest::Forecast(Download {
        model: ForecastModel::Hrrr,
        area: Area {
            south: -1.5,
            north: 2.0,
            west: 170.0,
            east: -170.0,
        },
        wind: true,
        waves: false,
        hours,
        step: 3,
    })
}

fn job(hours: u32) -> NewJob<When> {
    NewJob {
        request: request(hours),
        priority: 0,
        not_before: None,
        every: None,
        regardless: false,
    }
}

fn hours(request: &JobRequest) -> u32 {
    match request {
        JobRequest::Forecast(wanted) => wanted.hours,
        _ => panic!("a forecast job"),
    }
}

fn only(queue: &Queue) -> Job {
    let mut jobs = queue.jobs().expect("jobs");
    assert_eq!(jobs.len(), 1);
    jobs.remove(0)
}

/// Runs the due jobs at `now`, each ending as `outcome` says.
fn run(queue: &mut Queue, now: i64, outcome: Outcome) -> Option<usize> {
    let runs = AtomicUsize::new(0);
    queue
        .run_with(
            &move || now,
            &|_, _, progress| {
                // A job that is due again at once would be run for ever.
                assert!(runs.fetch_add(1, SeqCst) < 8, "run again and again");
                progress(2, 2);
                outcome.clone()
            },
            &|| true,
        )
        .expect("run")
}

// SPEC-0263, criterion 1
#[test]
fn a_job_is_kept_with_its_request() {
    let data = Directory::new();
    let new = NewJob {
        priority: 3,
        not_before: Some(When::Utc(5)),
        every: Some(15 * MINUTE),
        ..job(6)
    };
    let id = data.open().add(&new).expect("added");
    let kept = only(&data.open());
    assert_eq!(
        (
            kept.id,
            kept.request,
            kept.priority,
            kept.not_before,
            kept.every
        ),
        (id, new.request, 3, Some(5), new.every)
    );
    assert_eq!(
        (kept.state, kept.done, kept.problem),
        (JobState::Waiting, 0, None)
    );
}

// SPEC-0263, criterion 2
#[test]
fn due_jobs_start_by_priority_then_age() {
    let data = Directory::new();
    let mut queue = data.open();
    for (hours, priority) in [(1, 0), (2, 1), (3, 0), (4, 1), (5, -1)] {
        queue
            .add(&NewJob {
                priority,
                ..job(hours)
            })
            .expect("added");
    }
    let started = Mutex::new(Vec::new());
    let (open, most) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let ran = queue
        .run_with(
            &|| 0,
            &|wanted, _, progress| {
                started.lock().expect("lock").push(hours(wanted));
                most.fetch_max(open.fetch_add(1, SeqCst) + 1, SeqCst);
                super::wait(Duration::from_millis(100));
                open.fetch_sub(1, SeqCst);
                progress(7, 7);
                Outcome::Complete
            },
            &|| true,
        )
        .expect("run");
    assert_eq!((ran, most.load(SeqCst)), (Some(5), 3));
    let mut first = started.lock().expect("lock").clone();
    first[..3].sort_unstable();
    assert_eq!(first[..3], [1, 2, 4]);
    let jobs = queue.jobs().expect("jobs");
    assert!(
        jobs.iter()
            .all(|j| j.state == JobState::Done && (j.done, j.total) == (7, 7))
    );
}

// SPEC-0263, criterion 3
#[test]
fn a_job_waits_for_its_time_and_repeats() {
    let data = Directory::new();
    let mut queue = data.open();
    let new = NewJob {
        not_before: Some(When::Utc(100)),
        every: Some(15 * MINUTE),
        ..job(6)
    };
    queue.add(&new).expect("added");
    assert_eq!(run(&mut queue, 99, Outcome::Complete), Some(0));
    assert_eq!(run(&mut queue, 100, Outcome::Complete), Some(1));
    let again = only(&queue);
    assert_eq!(
        (again.state, again.not_before),
        (JobState::Waiting, Some(100 + 15 * MINUTE))
    );
    let often = NewJob {
        every: Some(15 * MINUTE - 1),
        ..job(6)
    };
    assert!(matches!(queue.add(&often), Err(JobError::BadRequest(_))));
}

// SPEC-0263, criterion 4
#[test]
fn a_paused_job_is_not_run_until_resumed() {
    let data = Directory::new();
    let mut queue = data.open();
    let id = queue.add(&job(6)).expect("added");
    queue.pause(id).expect("paused");
    assert_eq!(run(&mut queue, 0, Outcome::Complete), Some(0));
    queue.resume(id).expect("resumed");
    let other = Mutex::new(data.open());
    queue
        .run_with(
            &|| 0,
            &|_, _, progress| {
                assert!(progress(1, 4));
                other.lock().expect("lock").pause(id).expect("paused");
                assert!(!progress(2, 4));
                Outcome::Stopped
            },
            &|| true,
        )
        .expect("run");
    assert_eq!(only(&queue).state, JobState::Paused);
    queue.resume(id).expect("resumed");
    assert_eq!(run(&mut queue, 0, Outcome::Complete), Some(1));
    assert_eq!(only(&queue).state, JobState::Done);
    queue.resume(id).expect("resumed");
    assert_eq!(only(&queue).state, JobState::Waiting);
    assert!(matches!(
        queue.pause(JobId(9)),
        Err(JobError::NotFound(JobId(9)))
    ));
    assert!(matches!(queue.resume(JobId(9)), Err(JobError::NotFound(_))));
}

// SPEC-0263, criterion 5
#[test]
fn a_cancelled_job_is_gone_and_stops() {
    let data = Directory::new();
    let mut queue = data.open();
    let id = queue.add(&job(6)).expect("added");
    let other = Mutex::new(data.open());
    queue
        .run_with(
            &|| 0,
            &|_, _, progress| {
                other.lock().expect("lock").cancel(id).expect("cancelled");
                assert!(!progress(1, 4));
                Outcome::Stopped
            },
            &|| true,
        )
        .expect("run");
    assert_eq!(queue.jobs().expect("jobs"), []);
    assert!(matches!(queue.cancel(id), Err(JobError::NotFound(_))));
}

// SPEC-0263, criterion 6
#[test]
fn a_download_that_falls_short_is_tried_later_and_later() {
    let data = Directory::new();
    let mut queue = data.open();
    let id = queue.add(&job(6)).expect("added");
    let mut now = 0;
    for minutes in [1, 5, 15, 60, 60] {
        let short = Outcome::Short("no answer".to_owned());
        assert_eq!(run(&mut queue, now, short), Some(1));
        let kept = only(&queue);
        assert_eq!(
            (kept.state, kept.not_before, kept.problem.as_deref()),
            (
                JobState::Waiting,
                Some(now + minutes * MINUTE),
                Some("no answer")
            )
        );
        now += minutes * MINUTE;
    }
    assert_eq!(run(&mut queue, now, Outcome::Complete), Some(1));
    assert_eq!(only(&queue).problem, None);
    queue.resume(id).expect("resumed");
    run(&mut queue, now, Outcome::Refused("out of range".to_owned()));
    let kept = only(&queue);
    assert_eq!(
        (kept.state, kept.problem.as_deref()),
        (JobState::Failed, Some("out of range"))
    );
    assert_eq!(run(&mut queue, i64::MAX, Outcome::Complete), Some(0));
}

// SPEC-0263, criteria 7 and 9
#[test]
fn one_runner_has_a_directory_and_stops_when_told() {
    let data = Directory::new();
    let mut queue = data.open();
    let id = queue.add(&job(6)).expect("added");
    let runs = AtomicUsize::new(0);
    let other = Mutex::new(data.open());
    let asked = AtomicUsize::new(0);
    queue
        .run_with(
            &|| 0,
            &|_, _, progress| {
                let mut other = other.lock().expect("lock");
                // A runner that goes on when told to stop takes the job again, and would for
                // ever: the job is taken away, so that the test ends and fails below.
                if runs.fetch_add(1, SeqCst) > 0 {
                    other.cancel(id).expect("cancelled");
                    return Outcome::Stopped;
                }
                assert_eq!(run(&mut other, 0, Outcome::Complete), None);
                asked.store(1, SeqCst);
                assert!(!progress(1, 4));
                Outcome::Stopped
            },
            &|| asked.load(SeqCst) == 0,
        )
        .expect("run");
    assert_eq!(runs.load(SeqCst), 1);
    assert_eq!(only(&queue).state, JobState::Waiting);
}

// SPEC-0263, criterion 8
#[test]
fn a_job_left_running_is_taken_up() {
    let data = Directory::new();
    data.open().add(&job(6)).expect("added");
    database::jobs::Jobs::open(&data.0)
        .expect("open")
        .claim(0, |_, _| true)
        .expect("claimed");
    let mut queue = data.open();
    assert_eq!(only(&queue).state, JobState::Running);
    assert_eq!(run(&mut queue, 0, Outcome::Complete), Some(1));
}

// SPEC-0263, criterion 10
#[test]
fn a_running_engine_runs_a_due_job() {
    let data = Directory::new();
    // Out of range, so that nothing is asked of any server. The connection is free.
    data.open().add(&job(10_000)).expect("added");
    let engine = crate::start(&data.0).expect("started");
    for _ in 0..200 {
        if only(&data.open()).state == JobState::Failed {
            break;
        }
        super::wait(Duration::from_millis(50));
    }
    drop(engine);
    assert_eq!(only(&data.open()).state, JobState::Failed);
}

// SPEC-0263, criterion 12
#[test]
fn a_job_is_replaced_by_a_newer_one() {
    let data = Directory::new();
    let mut queue = data.open();
    let old = queue.add(&job(6)).expect("added");
    let new = queue.replace(old, &job(12)).expect("replaced");
    let kept = only(&queue);
    assert_eq!((kept.id, hours(&kept.request)), (new, 12));
    assert!(matches!(
        queue.replace(old, &job(3)),
        Err(JobError::NotFound(_))
    ));
    assert_eq!(only(&queue).id, new);

    let other = Mutex::new(data.open());
    queue
        .run_with(
            &|| 0,
            &|wanted, _, progress| {
                if hours(wanted) == 12 {
                    let mut other = other.lock().expect("lock");
                    other.replace(new, &job(3)).expect("replaced");
                    assert!(!progress(1, 4));
                    return Outcome::Stopped;
                }
                Outcome::Complete
            },
            &|| true,
        )
        .expect("run");
    assert_eq!(hours(&only(&queue).request), 3);
}

fn policy(queue: &mut Queue, change: impl FnOnce(&mut DownloadPolicy)) {
    let mut policy = queue.policy().expect("policy");
    change(&mut policy);
    queue.set_policy(&policy).expect("set");
}

// SPEC-0264, criterion 1
#[test]
fn a_new_directory_has_the_usual_policy() {
    use Category::{Charts, CurrentsAndTides, Reference, Weather};
    let data = Directory::new();
    let policy = Queue::open(&data.0)
        .expect("open")
        .policy()
        .expect("policy");
    assert_eq!(policy.connection, ConnectionClass::Unmarked);
    assert_eq!(policy.free, [Charts, Weather, CurrentsAndTides, Reference]);
    assert_eq!(policy.metered, [Weather, CurrentsAndTides, Reference]);
    assert_eq!(policy.expensive, []);
    let race = Situation {
        name: "ocean race".to_owned(),
        active: false,
        paused: vec![Charts, Reference],
    };
    assert_eq!(policy.situations, [race]);
}

// SPEC-0264, criterion 2
#[test]
fn a_policy_is_kept() {
    let data = Directory::new();
    let mut queue = data.open();
    let set = DownloadPolicy {
        connection: ConnectionClass::Expensive,
        free: vec![],
        metered: vec![Category::Charts],
        expensive: vec![Category::Weather],
        metered_budget: Some(1),
        expensive_budget: None,
        metered_allowance: engine_api::Allowance {
            day: Some(3),
            month: None,
        },
        expensive_allowance: engine_api::Allowance {
            day: None,
            month: Some(4),
        },
        situations: vec![Situation {
            name: "night".to_owned(),
            active: true,
            paused: vec![Category::CurrentsAndTides],
        }],
    };
    queue.set_policy(&set).expect("set");
    let reopened = Queue::open(&data.0).expect("open");
    assert_eq!(reopened.policy().expect("policy"), set);
}

// SPEC-0264, criterion 3
#[test]
fn a_job_waits_for_a_connection_that_allows_it() {
    let data = Directory::new();
    let mut queue = data.open();
    queue.add(&job(6)).expect("added");
    for class in [ConnectionClass::Unmarked, ConnectionClass::Expensive] {
        policy(&mut queue, |p| p.connection = class);
        assert_eq!(run(&mut queue, 0, Outcome::Complete), Some(0));
        assert_eq!(only(&queue).held, Some(Held::Connection(class)));
    }
    policy(&mut queue, |p| p.connection = ConnectionClass::Metered);
    assert_eq!(only(&queue).held, None);
    assert_eq!(run(&mut queue, 0, Outcome::Complete), Some(1));
}

// SPEC-0264, criterion 4
#[test]
fn a_situation_holds_what_it_pauses() {
    let data = Directory::new();
    let mut queue = data.open();
    queue.add(&job(6)).expect("added");
    policy(&mut queue, |p| {
        p.situations[0].active = true;
        p.situations[0].paused = vec![Category::Weather];
    });
    assert_eq!(run(&mut queue, 0, Outcome::Complete), Some(0));
    assert_eq!(
        only(&queue).held,
        Some(Held::Situation("ocean race".to_owned()))
    );
    policy(&mut queue, |p| p.situations[0].active = false);
    assert_eq!(run(&mut queue, 0, Outcome::Complete), Some(1));
}

// SPEC-0264, criterion 5
#[test]
fn a_job_added_regardless_runs() {
    let data = Directory::new();
    let mut queue = data.open();
    policy(&mut queue, |p| p.connection = ConnectionClass::Unmarked);
    let new = NewJob {
        regardless: true,
        ..job(6)
    };
    queue.add(&new).expect("added");
    assert_eq!(only(&queue).held, None);
    assert_eq!(run(&mut queue, 0, Outcome::Complete), Some(1));
}

// SPEC-0264, criterion 6
#[test]
fn a_running_job_stops_when_it_comes_to_be_held() {
    let data = Directory::new();
    let mut queue = data.open();
    queue.add(&job(6)).expect("added");
    let other = Mutex::new(data.open());
    queue
        .run_with(
            &|| 0,
            &|_, _, progress| {
                assert!(progress(1, 4));
                policy(&mut other.lock().expect("lock"), |p| {
                    p.connection = ConnectionClass::Expensive;
                });
                assert!(!progress(2, 4));
                Outcome::Stopped
            },
            &|| true,
        )
        .expect("run");
    assert_eq!(only(&queue).state, JobState::Waiting);
}

fn of(request: JobRequest) -> NewJob<When> {
    NewJob { request, ..job(6) }
}

const REFERENCES: [JobRequest; 3] = [
    JobRequest::TimeZones,
    JobRequest::MagneticModel(ModelKind::Standard),
    JobRequest::MagneticModel(ModelKind::High),
];

// SPEC-0266, criteria 1 and 2
#[test]
fn a_reference_update_is_a_job_of_reference_data() {
    let data = Directory::new();
    let mut queue = data.open();
    for request in REFERENCES {
        queue.add(&of(request.clone())).expect("added");
    }
    let kept: Vec<_> = data
        .open()
        .jobs()
        .expect("jobs")
        .iter()
        .map(|j| j.request.clone())
        .collect();
    assert_eq!(kept, REFERENCES);
    policy(&mut queue, |p| p.situations[0].active = true);
    let held = queue.jobs().expect("jobs");
    let race = Some(Held::Situation("ocean race".to_owned()));
    assert!(held.iter().all(|job| job.held == race));
}

// SPEC-0266, criterion 3
#[test]
fn a_reference_file_that_cannot_be_fetched_is_tried_again() {
    for request in REFERENCES {
        let data = Directory::new();
        let mut queue = data.open();
        let (address, asked) = crate::download::serve("404 Not Found", Vec::new());
        queue.from = Some(address);
        queue.add(&of(request.clone())).expect("added");
        assert_eq!(queue.run_due(&|| true).expect("run"), Some(1));
        asked.recv_timeout(Duration::from_secs(10)).expect("asked");
        let kept = only(&queue);
        assert_eq!(kept.state, JobState::Waiting);
        assert!(kept.problem.expect("why").contains("404"), "{request:?}");
    }
}

// SPEC-0266, criteria 3 and 4
#[test]
fn nothing_newer_is_a_success_and_anything_else_is_tried_again() {
    use engine_api::{ModelUpdateError, UpdateError};
    assert!(matches!(
        super::zones_ended(&Err(UpdateError::Older)),
        Outcome::Complete
    ));
    assert!(matches!(
        super::zones_ended(&Err(UpdateError::Refused("a page".to_owned()))),
        Outcome::Short(_)
    ));
    assert!(matches!(
        super::model_ended(&Err(ModelUpdateError::Older)),
        Outcome::Complete
    ));
    assert!(matches!(
        super::model_ended(&Err(ModelUpdateError::NotSaved("full".to_owned()))),
        Outcome::Short(_)
    ));
}

fn to(latitude: f64, longitude: f64) -> Passage {
    Passage {
        model: ForecastModel::Gfs,
        destination: PassageEnd::Point(
            Position::from_degrees(latitude, longitude).expect("a position"),
        ),
        speed: 3.0,
        wind: true,
        waves: true,
    }
}

// SPEC-0267, criteria 3 and 4
#[test]
fn a_passage_run_needs_the_position_and_ends_on_arrival() {
    let data = Directory::new();
    let mut queue = data.open();
    queue
        .add(&of(JobRequest::Passage(to(21.3, -157.9))))
        .expect("added");
    assert_eq!(queue.run_due(&|| true).expect("run"), Some(1));
    let kept = only(&queue);
    assert_eq!(kept.state, JobState::Waiting);
    assert!(kept.problem.expect("why").contains("position"));

    let data = Directory::new();
    let mut queue = data.open();
    queue
        .add(&of(JobRequest::Passage(to(21.3, -157.9))))
        .expect("added");
    queue.here = Some(Position::from_degrees(21.301, -157.9).expect("a position"));
    assert_eq!(queue.run_due(&|| true).expect("run"), Some(1));
    assert_eq!(only(&queue).state, JobState::Done);
}

// SPEC-0267, criteria 5 and 6
#[test]
fn a_passage_job_is_checked_and_kept() {
    let data = Directory::new();
    let mut queue = data.open();
    let good = to(21.3, -157.9);
    for bad in [
        Passage {
            model: ForecastModel::Hrrr,
            ..good
        },
        Passage { speed: 0.1, ..good },
        Passage {
            speed: 60.0,
            ..good
        },
        Passage {
            speed: f64::NAN,
            ..good
        },
        Passage {
            wind: false,
            waves: false,
            ..good
        },
    ] {
        let refused = queue.add(&of(JobRequest::Passage(bad)));
        assert!(matches!(refused, Err(JobError::BadRequest(_))), "{bad:?}");
    }
    queue.add(&of(JobRequest::Passage(good))).expect("added");
    assert_eq!(only(&data.open()).request, JobRequest::Passage(good));
    policy(&mut queue, |p| p.connection = ConnectionClass::Metered);
    assert_eq!(only(&queue).held, None);
    policy(&mut queue, |p| p.connection = ConnectionClass::Expensive);
    assert!(only(&queue).held.is_some());
}

/// A hand download that asks the queue about itself while it runs.
fn by_hand(data: &Directory, ends: Outcome, meanwhile: impl FnOnce(&mut Queue, JobId)) {
    let mut ends = Some(ends);
    super::tracked(
        &data.0,
        &JobRequest::TimeZones,
        |watch| {
            let mut queue = data.open();
            let id = only(&queue).id;
            meanwhile(&mut queue, id);
            watch(0, 1)
        },
        |_| ends.take().expect("once"),
    );
}

// SPEC-0268, criteria 1 and 2
#[test]
fn a_hand_download_is_listed_while_it_runs() {
    for ends in [
        Outcome::Complete,
        Outcome::Stopped,
        Outcome::Refused("no".to_owned()),
    ] {
        let data = Directory::new();
        by_hand(&data, ends, |queue, _| {
            assert_eq!(only(queue).state, JobState::Running);
            assert_eq!(queue.run_due(&|| true).expect("run"), Some(0));
            assert_eq!(only(queue).state, JobState::Running);
        });
        assert!(data.open().jobs().expect("jobs").is_empty());
    }
}

// SPEC-0268, criterion 3
#[test]
fn a_hand_download_that_falls_short_stays() {
    let data = Directory::new();
    by_hand(&data, Outcome::Short("no link".to_owned()), |_, _| {});
    let kept = only(&data.open());
    assert_eq!(kept.state, JobState::Waiting);
    assert_eq!(kept.problem.as_deref(), Some("no link"));
    assert!(kept.regardless && kept.held.is_none() && kept.not_before.is_some());
}

// SPEC-0268, criterion 4
#[test]
fn a_hand_download_left_behind_is_taken_up() {
    let data = Directory::new();
    let mut queue = data.open();
    queue
        .store
        .add_running(&written(&JobRequest::TimeZones), |_| {})
        .expect("added");
    let (address, asked) = crate::download::serve("404 Not Found", Vec::new());
    queue.from = Some(address);
    assert_eq!(queue.run_due(&|| true).expect("run"), Some(1));
    asked.recv_timeout(Duration::from_secs(10)).expect("asked");
}

// SPEC-0268, criterion 5
#[test]
fn a_hand_download_stops_when_cancelled() {
    for pause in [false, true] {
        let data = Directory::new();
        let went_on = super::tracked(
            &data.0,
            &JobRequest::TimeZones,
            |watch| {
                let mut queue = data.open();
                let id = only(&queue).id;
                if pause {
                    queue.pause(id).expect("paused");
                } else {
                    queue.cancel(id).expect("cancelled");
                }
                watch(0, 1)
            },
            |_| Outcome::Stopped,
        );
        assert!(!went_on);
        let left = data.open().jobs().expect("jobs");
        assert_eq!(left.len(), usize::from(pause));
    }
}

// SPEC-0268, criterion 6
#[test]
fn a_hand_download_runs_without_a_store() {
    let data = Directory::new();
    std::fs::create_dir_all(data.0.join(database::jobs::FILE)).expect("in the way");
    let ran = super::tracked(
        &data.0,
        &JobRequest::TimeZones,
        |watch| watch(0, 1),
        |_| Outcome::Complete,
    );
    assert!(ran);
}

// SPEC-0263, criterion 6: a run that ends badly does not leave the runner waiting.
#[test]
#[should_panic(expected = "a scoped thread panicked")]
fn a_job_that_panics_does_not_hang_the_runner() {
    let data = Directory::new();
    let mut queue = data.open();
    queue.add(&job(6)).expect("added");
    let _ = queue.run_with(&|| 0, &|_, _, _| panic!("a job"), &|| true);
}

// SPEC-0267, criterion 5
#[test]
fn a_passage_of_wind_alone_or_waves_alone_is_added() {
    let data = Directory::new();
    let mut queue = data.open();
    let good = to(21.3, -157.9);
    for passage in [
        Passage {
            waves: false,
            ..good
        },
        Passage {
            wind: false,
            ..good
        },
    ] {
        queue.add(&of(JobRequest::Passage(passage))).expect("added");
    }
}

// SPEC-0266, criterion 1 and SPEC-0263, criterion 3
#[test]
fn a_stopped_forecast_waits_and_the_shortest_repeat_is_a_quarter_hour() {
    assert_eq!(engine_api::SHORTEST_REPEAT_MS, 900_000);
    let done = engine_api::Downloaded {
        products: Vec::new(),
        stopped: true,
    };
    assert!(matches!(super::forecast_ended(&Ok(done)), Outcome::Stopped));
    let done = engine_api::Downloaded {
        products: Vec::new(),
        stopped: false,
    };
    assert!(matches!(
        super::forecast_ended(&Ok(done)),
        Outcome::Complete
    ));
}

// SPEC-0267, criterion 4: the position is the one of the time the job runs.
#[test]
fn a_passage_job_asks_where_the_boat_is_when_it_runs() {
    let data = Directory::new();
    let mut queue = data.open();
    queue
        .add(&of(JobRequest::Passage(to(21.3, -157.9))))
        .expect("added");
    let asked = AtomicUsize::new(0);
    let here = || {
        asked.fetch_add(1, SeqCst);
        None
    };
    assert_eq!(queue.run_from(&here, &|| true).expect("run"), Some(1));
    assert_eq!(asked.load(SeqCst), 1);
    assert!(only(&queue).problem.expect("why").contains("position"));
}

fn washington() -> JobRequest {
    JobRequest::ChartSet("WA".parse().expect("a set"))
}

// SPEC-0269, criterion 5
#[test]
fn a_chart_set_job_is_kept_and_held_as_charts() {
    let data = Directory::new();
    let mut queue = data.open();
    queue.add(&of(washington())).expect("added");
    assert_eq!(only(&data.open()).request, washington());
    policy(&mut queue, |p| p.connection = ConnectionClass::Metered);
    assert!(only(&queue).held.is_some());
    for bad in ["", "wa", "W1", "cgd", "cgd0", "cgd100", "../x"] {
        assert!(bad.parse::<ChartSet>().is_err(), "{bad}");
    }
    for good in ["all", "WA", "cgd13"] {
        assert_eq!(good.parse::<ChartSet>().expect("a set").to_string(), good);
    }
}

// SPEC-0269, criterion 6
#[test]
fn a_set_the_server_does_not_have_fails() {
    let data = Directory::new();
    let mut queue = data.open();
    let (address, asked) = crate::download::serve("404 Not Found", Vec::new());
    queue.from = Some(address);
    queue.add(&of(washington())).expect("added");
    assert_eq!(queue.run_due(&|| true).expect("run"), Some(1));
    let got = asked.recv_timeout(Duration::from_secs(10)).expect("asked");
    assert!(got.contains("/WA_ENCs.zip"));
    assert_eq!(only(&queue).state, JobState::Failed);
}

// SPEC-0269, criteria 3 and 6: a set fetched and not compiled is kept, and told a mebibyte at a
// time.
#[test]
fn a_set_that_could_not_be_compiled_is_not_fetched_again() {
    let data = Directory::new();
    let (address, asked) = crate::download::serve("200 OK", vec![0; 3 << 20]);
    let files = super::Files {
        data: data.0.clone(),
        here: &|| None,
        from: Some(address),
        compiler: None,
        bundled: None,
    };
    let mut told = Vec::new();
    let mut progress = |done, total| {
        if total > 0 && told.last() != Some(&(done, total)) {
            told.push((done, total));
        }
        true
    };
    let set = ChartSet::State(*b"WA");
    let first = files.chart_set(set, &mut progress);
    assert!(matches!(first, Outcome::Short(_)), "no compiler is there");
    assert_eq!(told, [(0, 3), (1, 3), (2, 3), (3, 3)]);
    assert!(data.0.join("charts-incoming/WA_ENCs.zip").exists());
    let _ = asked.recv_timeout(Duration::from_secs(10)).expect("asked");
    // The server answers once: asking again would fail otherwise than for want of a compiler.
    let second = files.chart_set(set, &mut |_, _| true);
    let (Outcome::Short(first), Outcome::Short(second)) = (first, second) else {
        panic!("tried again later");
    };
    assert_eq!(first, second);
}

// SPEC-0269, criteria 7 and 8: a set fetched long ago is asked about, a refused one is not fetched.
#[test]
fn an_old_or_refused_set_is_asked_about() {
    let set = ChartSet::State(*b"WA");
    for refused in [false, true] {
        let data = Directory::new();
        let folder = data.0.join("charts-incoming");
        std::fs::create_dir_all(&folder).expect("folder");
        if refused {
            std::fs::write(folder.join("WA_ENCs.zip.refused"), "\"one\"").expect("a tag");
        } else {
            let zip = folder.join("WA_ENCs.zip");
            std::fs::write(&zip, b"zip").expect("a set");
            std::fs::write(folder.join("WA_ENCs.zip.tag"), "\"one\"").expect("a tag");
            let old = std::time::UNIX_EPOCH + Duration::from_secs(1_000);
            let file = std::fs::File::options()
                .write(true)
                .open(&zip)
                .expect("open");
            file.set_modified(old).expect("aged");
        }
        let (address, asked) = crate::download::serve("304 Not Modified", Vec::new());
        let files = super::Files {
            data: data.0.clone(),
            here: &|| None,
            from: Some(address),
            compiler: None,
            bundled: None,
        };
        let outcome = files.chart_set(set, &mut |_, _| true);
        let Outcome::Short(why) = outcome else {
            panic!("{refused}: tried again later");
        };
        assert_eq!(why.contains("could not be read"), refused, "{why}");
        let _ = asked.recv_timeout(Duration::from_secs(10)).expect("asked");
    }
}

// SPEC-0269, criterion 9: chart sets run one at a time and leave room for the rest.
#[test]
fn one_chart_set_runs_at_a_time() {
    let data = Directory::new();
    let mut queue = data.open();
    for request in [washington(), washington(), washington()] {
        queue.add(&of(request.clone())).expect("added");
    }
    let (now, most) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let ran = queue
        .run_with(
            &|| 0,
            &|_, _, _| {
                most.fetch_max(now.fetch_add(1, SeqCst) + 1, SeqCst);
                std::thread::park_timeout(Duration::from_millis(50));
                now.fetch_sub(1, SeqCst);
                Outcome::Complete
            },
            &|| true,
        )
        .expect("run");
    assert_eq!(ran, Some(3));
    assert_eq!(most.load(SeqCst), 1);
}

/// SPEC-0281, criterion 6.
#[test]
fn a_current_job_is_kept_held_and_estimated() {
    let data = Directory::new();
    let area = Area {
        south: 37.7,
        north: 37.9,
        west: -122.6,
        east: -122.3,
    };
    let new = NewJob {
        request: JobRequest::Currents { area },
        ..job(6)
    };
    let mut queue = data.open_as_it_is();
    queue.add(&new).expect("added");
    let kept = only(&data.open_as_it_is());
    assert_eq!(kept.request, new.request);
    assert_eq!(kept.held, Some(Held::Connection(ConnectionClass::Unmarked)));
    assert!(kept.size.is_some_and(|size| size > 0), "{kept:?}");
    assert_eq!(super::category(&new.request), Category::CurrentsAndTides);
    let nowhere = NewJob {
        request: JobRequest::Currents {
            area: Area {
                south: 0.0,
                north: 1.0,
                west: 0.0,
                east: 1.0,
            },
        },
        ..job(6)
    };
    assert!(matches!(queue.add(&nowhere), Err(JobError::BadRequest(_))));
}

/// SPEC-0281, criteria 4 to 6: a job with a model that failed is tried again.
#[test]
fn a_current_job_with_a_failed_model_is_not_complete() {
    let done = |failed: Option<&str>, stopped| {
        super::currents_ended(&Ok(engine_api::CurrentsDownloaded {
            models: vec![engine_api::CurrentModelDownload {
                model: "sfbofs".to_owned(),
                run: Some(0),
                files: 1,
                held: 0,
                bytes: 1,
                failed: failed.map(str::to_owned),
            }],
            stopped,
        }))
    };
    assert!(matches!(done(None, false), Outcome::Complete));
    assert!(matches!(done(None, true), Outcome::Stopped));
    assert!(matches!(done(Some("gone"), false), Outcome::Short(why) if why == "sfbofs: gone"));
}
