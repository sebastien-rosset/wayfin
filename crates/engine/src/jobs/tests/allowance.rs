//! SPEC-0343: a download allowance over a day and a month.

use engine_api::{
    Allowance, ConnectionClass, DownloadPolicy, Held, JobChange, JobRead, NewJob, PassageEnd,
    Period, Position, Received,
};

use super::{Directory, Outcome, job, only};
use crate::download::note;

const DAY: i64 = 24 * 3_600_000;

fn now() -> i64 {
    crate::inputs::computer_clock()
}

/// The queue on a metered connection with this allowance a day and a month.
fn metered(data: &Directory, day: Option<u64>, month: Option<u64>) -> super::Queue {
    let mut queue = data.open();
    let policy = DownloadPolicy {
        connection: ConnectionClass::Metered,
        metered_budget: None,
        metered_allowance: Allowance { day, month },
        ..queue.policy().expect("policy")
    };
    queue.set_policy(&policy).expect("set");
    queue
}

fn received(queue: &super::Queue) -> Received {
    queue.received(ConnectionClass::Metered).expect("counted")
}

/// Runs the due jobs at `at`, each receiving `bytes`; how many were started.
fn run(queue: &mut super::Queue, at: i64, bytes: u64) -> usize {
    queue
        .run_with(
            &move || at,
            &|_, _, progress| {
                note(usize::try_from(bytes).expect("fits"));
                progress(1, 1);
                Outcome::Complete
            },
            &|| true,
        )
        .expect("run")
        .expect("alone")
}

// SPEC-0343, criterion 1
#[test]
fn what_a_job_receives_is_counted_by_its_connection() {
    let data = Directory::new();
    let mut queue = metered(&data, None, None);
    queue.add(&job(6)).expect("added");
    assert_eq!(run(&mut queue, now(), 1000), 1);
    let expected = Received {
        day: 1000,
        month: 1000,
    };
    assert_eq!(received(&queue), expected);
    assert_eq!(received(&data.open_as_it_is()), expected);
    assert_eq!(
        queue.received(ConnectionClass::Expensive).expect("counted"),
        Received::default()
    );

    let mut queue = data.open();
    queue.add(&job(7)).expect("added");
    assert_eq!(run(&mut queue, now(), 500), 1);
    assert_eq!(received(&queue), expected);
}

// SPEC-0343, criteria 2 and 6
#[test]
fn a_job_waits_once_the_allowance_is_used_up() {
    for (day, month, period) in [
        (Some(1000), None, Period::Day),
        (None, Some(1000), Period::Month),
    ] {
        let data = Directory::new();
        assert_eq!(
            data.open().policy().expect("policy").metered_allowance,
            Allowance::default()
        );
        let mut queue = metered(&data, day, month);
        assert_eq!(
            queue.policy().expect("policy").metered_allowance,
            Allowance { day, month }
        );
        queue
            .add(&NewJob {
                every: Some(DAY),
                ..job(6)
            })
            .expect("added");
        let at = now();
        assert_eq!(run(&mut queue, at, 0), 0, "larger than what is left");
        assert_eq!(only(&queue).held, Some(Held::Allowance(period)));
        let large = |allowed: Option<u64>| allowed.map(|_| 1_000_000_000);
        let mut queue = metered(&data, large(day), large(month));
        assert_eq!(run(&mut queue, at, 1_000_000_000), 1);
        assert_eq!(only(&queue).held, Some(Held::Allowance(period)));
        let month_of = |at| engine_api::utc_text(at)[..7].to_owned();
        if period == Period::Month {
            if month_of(at) == month_of(at + DAY) {
                assert_eq!(run(&mut queue, at + DAY, 0), 0);
            }
            assert_eq!(run(&mut queue, at + 32 * DAY, 0), 1);
        } else {
            assert_eq!(run(&mut queue, at + DAY, 0), 1);
        }
    }
}

// SPEC-0343, criterion 3
#[test]
fn a_job_larger_than_what_is_left_waits_and_a_passage_fits_it() {
    let data = Directory::new();
    let mut queue = metered(&data, Some(10), None);
    queue.add(&job(6)).expect("added");
    assert_eq!(only(&queue).held, Some(Held::Allowance(Period::Day)));
    assert_eq!(run(&mut queue, now(), 0), 0);

    let budget = std::sync::Mutex::new(None);
    let data = Directory::new();
    let mut queue = metered(&data, Some(40_000_000), None);
    queue.count(now(), 39_000_000).expect("counted");
    queue
        .add(&NewJob {
            request: super::budget::passage(PassageEnd::Point(
                Position::from_degrees(1.0, 179.0).expect("a position"),
            )),
            ..job(6)
        })
        .expect("added");
    queue
        .run_with(
            &now,
            &|_, most, _| {
                *budget.lock().expect("budget") = most;
                Outcome::Complete
            },
            &|| true,
        )
        .expect("run");
    assert_eq!(*budget.lock().expect("budget"), Some(1_000_000));
}

// SPEC-0343, criterion 4
#[test]
fn a_running_job_stops_when_the_allowance_is_used_up() {
    let data = Directory::new();
    let mut queue = metered(&data, Some(1_000_000_000), None);
    queue.add(&job(6)).expect("added");
    let went_on = std::sync::Mutex::new(Vec::new());
    queue
        .run_with(
            &now,
            &|_, _, progress| {
                for _ in 0..3 {
                    note(600_000_000);
                    let go_on = progress(1, 3);
                    went_on.lock().expect("log").push(go_on);
                    if !go_on {
                        return Outcome::Stopped;
                    }
                }
                Outcome::Complete
            },
            &|| went_on.lock().expect("log").len() < 2,
        )
        .expect("run");
    // The loop may take the job again with a count of bytes read just before the last ones, and that
    // run stops at its first request.
    let went_on = went_on.lock().expect("log");
    assert_eq!(went_on.get(..2), Some([true, false].as_slice()));
    assert!(went_on.iter().skip(2).all(|go_on| !go_on), "{went_on:?}");
}

// SPEC-0343, criterion 5
#[test]
fn a_job_added_regardless_runs_and_is_counted() {
    let data = Directory::new();
    let mut queue = metered(&data, Some(10), None);
    queue
        .add(&NewJob {
            regardless: true,
            ..job(6)
        })
        .expect("added");
    assert_eq!(run(&mut queue, now(), 100), 1);
    assert_eq!(received(&queue).day, 100);
}
