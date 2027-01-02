//! SPEC-0344: a daily job keeps its local time.

use engine_api::{JobChange, LocalRepeat, NewJob, When, Zone};

use super::{Directory, Outcome, job, only};

const HOUR: i64 = 3_600_000;

fn utc(text: &str) -> i64 {
    let When::Utc(millis) = text.parse().expect("a time") else {
        panic!("{text}");
    };
    millis
}

/// A job from `start`, repeating every `every`, run once at its time; its next start.
fn next_after(data: &Directory, start: &str, at: &str, every: i64) -> i64 {
    let mut queue = data.open();
    let id = queue
        .add(&NewJob {
            not_before: Some(start.parse().expect("a time")),
            every: Some(every),
            ..job(6)
        })
        .expect("added");
    let now = utc(at);
    queue
        .run_with(&move || now, &|_, _, _| Outcome::Complete, &|| true)
        .expect("run");
    let next = only(&queue).not_before.expect("repeats");
    queue.cancel(id).expect("cancelled");
    next
}

// SPEC-0344, criteria 1 and 4
#[test]
fn a_daily_job_keeps_its_local_time_across_a_clock_change() {
    let data = Directory::new();
    // The clocks of Los Angeles go forward on 2027-03-14.
    let start = "2027-03-13T06:00[America/Los_Angeles]";
    let next = next_after(&data, start, "2027-03-13T14:01Z", 24 * HOUR);
    assert_eq!(next, utc("2027-03-14T13:00Z"));
    let two = next_after(&data, start, "2027-03-13T14:01Z", 48 * HOUR);
    assert_eq!(two, utc("2027-03-15T13:00Z"));

    let mut queue = data.open();
    queue
        .add(&NewJob {
            not_before: Some(start.parse().expect("a time")),
            every: Some(24 * HOUR),
            ..job(6)
        })
        .expect("added");
    drop(queue);
    assert_eq!(
        only(&data.open()).repeats_at,
        Some(LocalRepeat {
            time_of_day: 6 * HOUR,
            zone: Zone::Named("America/Los_Angeles".to_owned()),
        })
    );
}

// SPEC-0344, criterion 2
#[test]
fn a_skipped_time_and_a_repeated_one_are_taken_once() {
    let data = Directory::new();
    let spring = "2027-03-13T02:30[America/Los_Angeles]";
    let skipped = next_after(&data, spring, "2027-03-13T10:31Z", 24 * HOUR);
    assert_eq!(skipped, utc("2027-03-14T10:30Z"));
    let after = next_after(&data, spring, "2027-03-14T10:31Z", 24 * HOUR);
    assert_eq!(after, utc("2027-03-15T09:30Z"));
    let autumn = "2027-11-06T01:30[America/Los_Angeles]";
    let first = next_after(&data, autumn, "2027-11-06T08:31Z", 24 * HOUR);
    assert_eq!(first, utc("2027-11-07T08:30Z"));
    let once = next_after(&data, autumn, "2027-11-07T08:31Z", 24 * HOUR);
    assert_eq!(once, utc("2027-11-08T09:30Z"));
}

// SPEC-0344, criterion 3
#[test]
fn other_repeats_are_after_the_span() {
    let data = Directory::new();
    let local = "2027-03-13T06:00[America/Los_Angeles]";
    let next = next_after(&data, local, "2027-03-13T14:00Z", 6 * HOUR);
    assert_eq!(next, utc("2027-03-13T20:00Z"));
    let instant = "2027-03-13T14:00Z";
    let next = next_after(&data, instant, instant, 24 * HOUR);
    assert_eq!(next, utc("2027-03-14T14:00Z"));
}

// SPEC-0344, criterion 1: a run shortly before the time counts for it.
#[test]
fn a_run_shortly_before_the_time_is_not_repeated_the_same_morning() {
    let data = Directory::new();
    let start = "2027-01-10T06:00Z";
    let local = "2027-01-10T06:00+00:00";
    assert_eq!(utc(start), utc("2027-01-10T06:00Z"));
    let late = next_after(&data, local, "2027-01-11T05:00Z", 24 * HOUR);
    assert_eq!(late, utc("2027-01-12T06:00Z"));
}

// SPEC-0344, criterion 1: `display` is resolved at each run, where the boat is.
#[test]
fn the_display_zone_follows_the_boat() {
    let data = Directory::new();
    std::fs::write(
        data.0.join("display.toml"),
        "schema = 1\ntime_zone = \"position\"\n",
    )
    .expect("written");
    let honolulu = engine_api::Position::from_degrees(21.3, -157.86).expect("a position");
    let mut queue = data.open();
    queue
        .add(&NewJob {
            not_before: Some(When::Local {
                clock: utc("2027-01-10T06:00Z"),
                zone: Zone::Display,
            }),
            every: Some(24 * HOUR),
            ..job(6)
        })
        .expect("added");
    drop(queue);
    let mut queue = super::Queue::open_at(&data.0, Some(honolulu)).expect("open");
    let now = utc("2027-01-12T17:00Z");
    queue
        .run_with(&move || now, &|_, _, _| Outcome::Complete, &|| true)
        .expect("run");
    // 06:00 in Honolulu is 16:00 UTC.
    assert_eq!(only(&queue).not_before, Some(utc("2027-01-13T16:00Z")));
}
