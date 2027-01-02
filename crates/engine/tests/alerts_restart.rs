//! SPEC-0214: alerts across a restart, and their history, through `engine` and `engine-api` alone.

#![allow(clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use engine_api::{Alert, AlertHistory, AlertHistoryRequest, Change, Condition, Engine, Safety};

fn data(name: &str) -> PathBuf {
    let directory = std::env::temp_dir().join(format!("restart-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(directory.join("connections")).expect("a directory");
    directory
}

fn wait<T>(what: &str, mut found: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        if let Some(value) = found() {
            return value;
        }
        assert!(Instant::now() < deadline, "not found: {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn alert(engine: &impl Engine, kind: &str) -> Option<Alert> {
    let view = engine.read();
    view.alerts()
        .iter()
        .find(|a| a.identity.kind == kind)
        .cloned()
}

fn listed(engine: &impl Engine, kind: &str) -> Alert {
    wait(kind, || alert(engine, kind))
}

fn history(data: &Path) -> Vec<(Change, String, Option<String>)> {
    let page = engine::alert_history(data)
        .alert_history(&AlertHistoryRequest::default())
        .expect("the history");
    page.records
        .into_iter()
        .map(|record| {
            let actor = record.alert.acknowledged.map(|a| a.actor);
            (record.change, record.alert.identity.kind.to_string(), actor)
        })
        .collect()
}

// Criteria 1, 3, 4 and 10.
#[test]
fn a_man_overboard_is_there_after_a_restart_with_what_was_done_about_it() {
    let data = data("mob");
    let engine = engine::start(&data).expect("it starts");
    let safety = engine.safety("crew");
    safety.raise_mob().expect("raised");
    let id = listed(&engine, "mob").id;
    safety.silence(id).expect("silenced");
    safety.acknowledge(id).expect("acknowledged");
    let was = wait("the acknowledgement", || {
        alert(&engine, "mob").filter(|a| a.acknowledged.is_some())
    });
    drop(engine);

    let engine = engine::start(&data).expect("it starts again");
    let is = listed(&engine, "mob");
    assert_eq!(is.id, was.id);
    assert_eq!(is.priority, was.priority);
    assert_eq!(is.condition, Condition::Active);
    assert_eq!(is.raised, was.raised);
    assert_eq!(is.acknowledged, was.acknowledged);
    assert_eq!(is.silence, None);
    assert!(engine.read().now() >= was.changed);

    let kinds = history(&data);
    let of_mob: Vec<_> = kinds.iter().filter(|(_, kind, _)| kind == "mob").collect();
    assert_eq!(of_mob.last().map(|(c, _, _)| *c), Some(Change::Raised));
    assert!(of_mob.iter().any(|(change, _, actor)| {
        *change == Change::Acknowledged && actor.as_deref() == Some("crew")
    }));
}

// Criteria 2 and 6: the producers are told before they speak.
#[test]
fn a_drag_alarm_is_unknown_until_the_watch_can_tell() {
    let data = data("anchor");
    std::fs::write(
        data.join("anchor.toml"),
        "schema = 1\nlatitude = 47.0\nlongitude = 11.0\nradius = 40\n",
    )
    .expect("written");
    let body = "GPRMC,123519,A,4807.038,N,01131.000,E,022.4,084.4,230394,003.1,W";
    let sum = body.bytes().fold(0u8, |sum, byte| sum ^ byte);
    let line = format!("${body}*{sum:02X}\r\n");
    let (server, address) = {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let address = listener.local_addr().expect("address");
        (listener, address)
    };
    std::fs::write(
        data.join("connections/gps.toml"),
        format!(
            "schema = 1\nkind = \"tcp\"\nhost = \"{}\"\nport = {}\n",
            address.ip(),
            address.port()
        ),
    )
    .expect("written");

    let engine = engine::start(&data).expect("it starts");
    let (mut peer, _) = server.accept().expect("a connection");
    let was = wait("the drag alarm", || {
        std::io::Write::write_all(&mut peer, line.as_bytes()).expect("written");
        std::thread::sleep(Duration::from_millis(200));
        alert(&engine, "anchor.drag")
    });
    drop(engine);
    drop(peer);
    drop(server);

    // Nothing gives a position now.
    std::fs::remove_file(data.join("connections/gps.toml")).expect("removed");
    let engine = engine::start(&data).expect("it starts again");
    let is = listed(&engine, "anchor.drag");
    assert_eq!(is.id, was.id);
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(listed(&engine, "anchor.drag").condition, Condition::Unknown);
}

/// The data directory for the engine that [`killed`] runs in a process of its own.
const KILL: &str = "ALERTS_KILL_DATA";

/// Runs only as the child of [`a_change_is_there_after_a_kill`].
#[test]
fn killed() {
    let Ok(data) = std::env::var(KILL) else {
        return;
    };
    let engine = engine::start(Path::new(&data)).expect("it starts");
    // The engine makes the file as it starts. A change raised before that also waits for the
    // making, which no bound on a change covers (#1119).
    wait("the file", || {
        let history = engine::alert_history(Path::new(&data));
        let made = Path::new(&data).join("alerts.db").exists();
        (made
            && history
                .alert_history(&AlertHistoryRequest::default())
                .is_ok())
        .then_some(())
    });
    engine.safety("crew").raise_mob().expect("raised");
    listed(&engine, "mob");
    std::fs::write(Path::new(&data).join("raised"), "").expect("written");
    std::thread::sleep(Duration::from_secs(60));
}

// Criterion 7.
#[test]
fn a_change_is_there_after_a_kill() {
    let data = data("kill");
    let mut child = Command::new(std::env::current_exe().expect("this program"))
        .args(["--exact", "killed", "--nocapture"])
        .env(KILL, &data)
        .spawn()
        .expect("started");
    wait("the alert", || data.join("raised").exists().then_some(()));
    std::thread::sleep(Duration::from_secs(1));
    child.kill().expect("killed");
    child.wait().expect("ended");

    let engine = engine::start(&data).expect("it starts again");
    assert_eq!(listed(&engine, "mob").condition, Condition::Active);
}

/// Alerts work, and one caution says that they are not saved.
fn works_unsaved(engine: &engine::Handle) -> Alert {
    let not_saved = listed(engine, "alerts.not-saved");
    let safety = engine.safety("crew");
    safety.raise_mob().expect("raised");
    let id = listed(engine, "mob").id;
    safety.acknowledge(id).expect("acknowledged");
    std::thread::sleep(Duration::from_secs(1));
    let raised = engine
        .alert_transitions(0)
        .iter()
        .filter(|t| t.alert.identity.kind == "alerts.not-saved" && t.change == Change::Raised)
        .count();
    assert_eq!(raised, 1);
    not_saved
}

// Criterion 8: a directory where the file would be refuses every write.
#[test]
fn a_disk_that_refuses_writes_stops_no_alert_and_is_said_once() {
    let data = data("refuses");
    std::fs::create_dir(data.join("alerts.db")).expect("a directory");
    let engine = engine::start(&data).expect("it starts");
    works_unsaved(&engine);
    // Saving works again.
    std::fs::remove_dir(data.join("alerts.db")).expect("removed");
    wait("saving", || {
        alert(&engine, "alerts.not-saved")
            .is_none_or(|a| a.condition == Condition::Ended)
            .then_some(())
    });
}

// Criterion 9.
#[test]
fn a_file_that_cannot_be_read_is_left_unchanged_and_said_why() {
    let data = data("junk");
    let junk = b"not a database at all, but long enough to be refused".to_vec();
    std::fs::write(data.join("alerts.db"), &junk).expect("written");
    let engine = engine::start(&data).expect("it starts");
    let said = works_unsaved(&engine);
    let why = said.details.text.expect("why");
    assert!(why.contains("database"), "{why}");
    drop(engine);
    assert_eq!(std::fs::read(data.join("alerts.db")).expect("read"), junk);
}

// Criterion 12: the clock goes on by the time that the computer's clock says it was off, and never
// less.
#[test]
fn a_restored_alert_is_as_old_as_it_was_and_the_time_off() {
    const HOUR: i64 = 3_600_000;
    for (name, moved, at_least) in [("off", -HOUR, 3600), ("behind", HOUR, 0)] {
        let data = data(name);
        let engine = engine::start(&data).expect("it starts");
        engine.safety("crew").raise_mob().expect("raised");
        listed(&engine, "mob");
        let stopped_at = engine.read().now();
        drop(engine);

        let mut store = database::alerts::AlertStore::open(&data).expect("opens");
        let mut saved = store.load().expect("read").expect("saved");
        saved.time += moved;
        store.save(&saved, &[]).expect("saved");
        drop(store);

        let engine = engine::start(&data).expect("it starts again");
        let is = listed(&engine, "mob");
        let now = engine.read().now();
        assert!(now >= stopped_at, "{name}");
        assert!(
            now.since(is.raised) >= Duration::from_secs(at_least),
            "{name}"
        );
    }
}

// Criterion 1: also the id of an alert that is gone is not used again.
#[test]
fn an_alert_after_a_restart_has_an_id_that_was_never_used() {
    let data = data("ids");
    let engine = engine::start(&data).expect("it starts");
    let safety = engine.safety("crew");
    let mut used = Vec::new();
    for _ in 0..2 {
        safety.raise_mob().expect("raised");
        let id = listed(&engine, "mob").id;
        safety.end_alert(id).expect("ended");
        safety.acknowledge(id).expect("acknowledged");
        wait("it to go", || alert(&engine, "mob").is_none().then_some(()));
        used.push(id);
    }
    drop(engine);

    let engine = engine::start(&data).expect("it starts again");
    engine.safety("crew").raise_mob().expect("raised");
    let id = listed(&engine, "mob").id;
    assert!(used.iter().all(|old| id > *old), "{id:?} after {used:?}");
}
