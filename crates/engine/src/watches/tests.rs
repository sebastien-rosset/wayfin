use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;

use engine_api::{CoursePoint, Monotonic, StatementOrigin};
use geodesy::Position;
use ingest::nmea0183::checksum;
use ingest::watch::{CONFIRMATION, LENGTH, VALUES};

use super::*;
use crate::inputs::Pipeline;

/// The oldest or a later record of a watch.
fn record(watch: u8, sequence: u16, oldest: bool) -> [u8; LENGTH] {
    let mut bytes = [0; LENGTH];
    bytes[0] = watch;
    bytes[1..3].copy_from_slice(&sequence.to_le_bytes());
    bytes[3..7].copy_from_slice(&(1000 + u32::from(sequence)).to_le_bytes());
    bytes[7] = if oldest { 0x80 } else { 0 };
    bytes
}

fn directory(name: &str) -> std::path::PathBuf {
    let path = std::env::temp_dir().join(format!("watches-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).expect("a directory");
    path
}

// SPEC-0232, criterion 7.
#[test]
fn each_record_of_each_watch_is_kept_once() {
    let data = directory("once");
    let mut session = Session::new(&data, 42);
    let first = record(3, 0, true);
    let second = record(3, 1, false);
    let other = record(9, 0, true);
    assert_eq!(session.take(&first).expect("kept"), Some(3));
    assert_eq!(session.take(&second).expect("kept"), None);
    assert_eq!(session.take(&first).expect("kept"), None);
    assert_eq!(session.take(&other).expect("kept"), Some(9));
    let kept = std::fs::read(data.join("watch-sessions/42.wrist")).expect("a file");
    assert_eq!(kept, [first, second, other].concat());
}

// SPEC-0232, criteria 6 and 9.
#[test]
fn what_is_not_a_record_changes_nothing() {
    let data = directory("nothing");
    let mut session = Session::new(&data, 42);
    assert_eq!(session.take(b"$GPRMC").expect("refused"), None);
    assert_eq!(
        session.confirmations().expect("none"),
        Vec::<[u8; 3]>::new()
    );
    assert_eq!(std::fs::read_dir(&data).expect("read").count(), 0);
}

// SPEC-0232, criteria 4 and 9: confirmed once it is in the file, again when it is sent again.
#[test]
fn records_are_confirmed_and_confirmed_again_when_sent_again() {
    let data = directory("confirmed");
    let mut session = Session::new(&data, 42);
    session.take(&record(3, 7, true)).expect("kept");
    assert_eq!(session.confirmations().expect("made"), vec![[3, 7, 0]]);
    assert!(session.confirmations().expect("none").is_empty());
    session.take(&record(3, 7, true)).expect("kept");
    assert_eq!(session.confirmations().expect("made"), vec![[3, 7, 0]]);
    // The session's file and nothing else.
    assert_eq!(std::fs::read_dir(&data).expect("read").count(), 1);
}

// SPEC-0232, criterion 4.
#[test]
fn a_record_that_cannot_be_written_is_never_confirmed() {
    let data = directory("unwritable");
    // A file where the sessions' directory belongs.
    std::fs::write(data.join("watch-sessions"), b"").expect("written");
    let mut session = Session::new(&data, 42);
    assert!(session.take(&record(3, 0, true)).is_err());
    assert!(session.confirmations().expect("none").is_empty());
}

// SPEC-0232, criteria 4 and 7.
#[test]
fn what_is_heard_is_kept_and_notified() {
    let data = directory("served");
    let (send, heard) = mpsc::channel();
    let (notified, notifications) = mpsc::channel();
    let (said, events) = mpsc::channel();
    let stop = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let stop = &stop;
        let session = Some(Session::new(&data, 42));
        let started = std::time::Instant::now();
        scope.spawn(move || {
            serve(
                session,
                &heard,
                &mpsc::channel().1,
                |characteristic, value| {
                    let _ = notified.send((characteristic, value));
                },
                |event| {
                    let _ = said.send(event);
                },
                stop,
            );
        });
        send.send(Heard::Problem("Bluetooth is off".to_owned()))
            .expect("sent");
        send.send(Heard::Written(record(5, 1, true).to_vec()))
            .expect("sent");
        let wait = std::time::Duration::from_secs(5);
        let notification = notifications.recv_timeout(wait);
        let after = started.elapsed();
        let problem = events.recv_timeout(wait);
        let reporting = events.recv_timeout(wait);
        stop.store(true, Ordering::Release);
        assert_eq!(
            notification.expect("confirmed"),
            (CONFIRMATION, vec![5, 1, 0])
        );
        assert!(matches!(problem, Ok(Event::Problem(why)) if why.contains("Bluetooth is off")));
        // Confirmations are gathered, not sent record by record.
        assert!(after >= CONFIRM_EVERY, "{after:?}");
        assert!(matches!(reporting, Ok(Event::WatchReporting { watch: 5 })));
    });
}

// SPEC-0232, criterion 4: nothing more is taken or confirmed after a record was lost.
#[test]
fn after_a_record_could_not_be_written_nothing_is_confirmed() {
    let data = directory("failed");
    let blocker = data.join("watch-sessions");
    std::fs::write(&blocker, b"").expect("written");
    let (send, heard) = mpsc::channel();
    let (notified, notifications) = mpsc::channel();
    let (said, events) = mpsc::channel();
    let stop = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let stop = &stop;
        let session = Some(Session::new(&data, 42));
        scope.spawn(move || {
            serve(
                session,
                &heard,
                &mpsc::channel().1,
                |characteristic, value| {
                    let _ = notified.send((characteristic, value));
                },
                |event| {
                    let _ = said.send(event);
                },
                stop,
            );
        });
        let wait = std::time::Duration::from_secs(5);
        send.send(Heard::Written(record(5, 1, true).to_vec()))
            .expect("sent");
        let problem = events.recv_timeout(wait);
        std::fs::remove_file(&blocker).expect("removed");
        send.send(Heard::Written(record(5, 2, true).to_vec()))
            .expect("sent");
        let notification = notifications.recv_timeout(CONFIRM_EVERY * 3);
        stop.store(true, Ordering::Release);
        assert!(matches!(problem, Ok(Event::Problem(why)) if why.contains("cannot be written")));
        assert!(notification.is_err());
    });
    assert!(!blocker.exists());
}

// SPEC-0232, criterion 7: a session's file is named by the second it started.
#[test]
fn a_session_is_named_by_its_second() {
    assert_eq!(second(1_900_000_000_999), 1_900_000_000);
    assert_eq!(second(-1000), 0);
}

/// The engine's state after these sentences, heard at 0.
fn boat(sentences: &[&str]) -> Pipeline {
    let mut pipeline = Pipeline::new(&["boat".to_owned()]);
    for body in sentences {
        pipeline.handle(&transport::Event::Line {
            connection: 0,
            at: Duration::ZERO,
            sender: None,
            bytes: format!("${body}*{:02X}", checksum(body)).into_bytes(),
        });
    }
    pipeline.tick(Monotonic::from_millis(0));
    pipeline
}

fn view(pipeline: &Pipeline, millis: u64) -> View {
    View::new(pipeline.cell().load(), Monotonic::from_millis(millis))
        .with_course(pipeline.course().1)
}

/// The numbers and counts of the value messages.
fn values(messages: &[Vec<u8>]) -> Vec<(u8, i32)> {
    messages
        .iter()
        .filter(|message| message[0] == 1 || message[0] == 3)
        .flat_map(|message| message[1..].chunks(4))
        .map(|entry| {
            let count = i32::from_le_bytes([0, entry[1], entry[2], entry[3]]) >> 8;
            (entry[0], count)
        })
        .collect()
}

const WIND_AND_DEPTH: [&str; 2] = ["WIMWV,315.0,R,10.0,N,A", "SDDBT,39.4,f,12.00,M,6.5,F"];

// SPEC-0234, criteria 2 and 3: fresh values go under their numbers, stale and missing ones do not.
#[test]
fn the_fresh_values_are_sent_under_their_numbers() {
    let pipeline = boat(&WIND_AND_DEPTH);
    let sent = values(&feed(&view(&pipeline, 100), None, false));
    // 45 degrees to port, 10 knots, 12 m under the transducer.
    assert_eq!(sent, vec![(1, -785), (2, 514), (10, 1200), (22, 0)]);
    // Stale: only that there is no course is left to say.
    assert_eq!(
        values(&feed(&view(&pipeline, 60_000), None, false)),
        vec![(22, 0)]
    );
}

// SPEC-0234, criterion 3.
#[test]
fn what_a_plugin_an_ai_feature_or_a_replay_said_is_not_sent() {
    let pipeline = boat(&WIND_AND_DEPTH);
    let key = Key::own("environment.depth.belowTransducer").expect("a path");
    let mut reading = view(&pipeline, 100).get(&key).expect("a depth");
    assert!(sendable(&reading));
    for origin in [
        StatementOrigin::Plugin,
        StatementOrigin::Ai,
        StatementOrigin::Replay,
    ] {
        reading.origin = origin;
        assert!(!sendable(&reading), "{origin:?}");
    }
}

// SPEC-0234, criterion 3: a replayed log is sent, and every message of values says it is one.
#[test]
fn a_replayed_log_is_sent_as_replayed() {
    let pipeline = boat(&WIND_AND_DEPTH);
    let live = feed(&view(&pipeline, 100), None, false);
    let replayed = feed(&view(&pipeline, 100), None, true);
    assert_eq!(values(&replayed), values(&live));
    assert!(!replayed.is_empty());
    assert!(replayed.iter().all(|message| message[0] == 3));
}

// SPEC-0234, criterion 5: the course and the next point's name, only while there is a course.
#[test]
fn the_course_is_sent_while_there_is_one() {
    let mut pipeline = boat(&["GPGLL,4807.038,N,01131.000,E,123519,A"]);
    assert_eq!(
        values(&feed(&view(&pipeline, 100), None, false)),
        vec![(22, 0)]
    );
    let to = CoursePoint {
        position: Position::from_degrees(48.2, 11.6).expect("a position"),
        name: "Point Wilson".to_owned(),
    };
    pipeline
        .navigate(
            Monotonic::from_millis(100),
            |navigator, from, alerts, now| navigator.go_to(to, from, alerts, now),
        )
        .expect("a course");
    let course = pipeline.course().1.expect("a course");
    let leg = course.values.expect("computed");
    let messages = feed(&view(&pipeline, 100), Some((20_000.0, 3600.0)), false);
    let sent = values(&messages);
    let of = |number: u8| sent.iter().find(|(n, _)| *n == number).map(|(_, v)| *v);
    assert_eq!(of(16), in_steps(leg.distance, 1.0));
    assert_eq!(of(17), in_steps(leg.bearing.radians(), 0.001));
    assert_eq!(of(18), Some(0));
    assert_eq!(of(20), Some(20_000));
    assert_eq!(of(21), Some(3600));
    assert_eq!(of(22), Some(1));
    assert!(messages.contains(&b"\x02Point Wilson".to_vec()));
    assert!(messages.iter().all(|message| message.len() <= LENGTH));
}

// SPEC-0234, criteria 1, 7 and 8: without `receive` nothing is kept, and the feed still goes.
#[test]
fn the_feed_and_the_records_each_work_alone() {
    let (send, heard) = mpsc::channel();
    let (give, feed) = mpsc::channel();
    let (notified, notifications) = mpsc::channel();
    let stop = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let stop = &stop;
        scope.spawn(move || {
            serve(
                None,
                &heard,
                &feed,
                |characteristic, value| {
                    let _ = notified.send((characteristic, value));
                },
                |_| {},
                stop,
            );
        });
        send.send(Heard::Written(record(5, 1, true).to_vec()))
            .expect("sent");
        give.send(vec![vec![1, 2, 3, 0, 0]]).expect("given");
        let wait = Duration::from_secs(5);
        let first = notifications.recv_timeout(wait);
        let confirmation = notifications.recv_timeout(CONFIRM_EVERY * 3);
        stop.store(true, Ordering::Release);
        assert_eq!(first.expect("fed"), (VALUES, vec![1, 2, 3, 0, 0]));
        assert!(confirmation.is_err());
        assert_ne!(VALUES, CONFIRMATION);
    });
}

// SPEC-0236, criterion 8.
#[test]
fn a_record_with_a_helm_mark_is_kept_with_it() {
    let data = directory("helm");
    let mut session = Session::new(&data, 42);
    let mut at_helm = record(3, 0, true);
    at_helm[7] |= 0x10;
    let mut off_helm = record(3, 1, false);
    off_helm[7] |= 0x20;
    session.take(&at_helm).expect("kept");
    session.take(&off_helm).expect("kept");
    let kept = std::fs::read(data.join("watch-sessions/42.wrist")).expect("a file");
    assert_eq!(kept, [at_helm, off_helm].concat());
}
