use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;

use ingest::watch::LENGTH;

use super::*;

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
        let session = Session::new(&data, 42);
        let started = std::time::Instant::now();
        scope.spawn(move || {
            serve(
                session,
                &heard,
                |value| {
                    let _ = notified.send(value);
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
        assert_eq!(notification.expect("confirmed"), vec![5, 1, 0]);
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
        let session = Session::new(&data, 42);
        scope.spawn(move || {
            serve(
                session,
                &heard,
                |value| {
                    let _ = notified.send(value);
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
