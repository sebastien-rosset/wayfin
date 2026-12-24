//! SPEC-0101, criteria 5 to 8: actions that start real programs.

#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::actions::Service;
use crate::inputs::Pipeline;
use engine_api::Monotonic;
use engine_api::{Alert, Condition, Details, Identity, Origin, Priority, Subject};
use navcore::actions::{ACTION_FAILED, Action, Rule, UNDELIVERED, default_on};
use navcore::alerts::Raise;

/// A directory of this test's own, empty.
fn directory(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("actions-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    assert!(std::fs::create_dir_all(&path).is_ok());
    path
}

fn shell(id: &str, script: &str, extra: &str) -> Rule {
    Rule {
        id: id.to_owned(),
        label: id.to_owned(),
        enabled: true,
        priorities: None,
        kinds: Some(vec!["test.".to_owned()]),
        subjects: None,
        on: default_on(),
        action: Action::Command(
            ["/bin/sh", "-c", script, "sh", extra]
                .map(str::to_owned)
                .to_vec(),
        ),
        repeat: None,
    }
}

fn raise(pipeline: &mut Pipeline, priority: Priority, at: u64) {
    let identity = Identity {
        kind: "test.condition".into(),
        subject: Subject::Source("a b;$(false)".into()),
        origin: Origin::Engine("test".into()),
    };
    let raise = Raise {
        identity,
        priority,
        details: Details::default(),
    };
    pipeline.raise(raise, Monotonic::from_secs(at));
}

/// Steps the service, as time goes by, until `done` says so.
fn until(
    service: &mut Service,
    pipeline: &mut Pipeline,
    what: &str,
    done: impl Fn(&Pipeline) -> bool,
) {
    let started = Instant::now();
    loop {
        service.step(pipeline, Monotonic::from_secs(2));
        if done(pipeline) {
            return;
        }
        assert!(started.elapsed() < Duration::from_secs(20), "{what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn alert(pipeline: &Pipeline, kind: &str) -> Option<Alert> {
    let alerts = pipeline.alerts().load();
    alerts.iter().find(|a| a.identity.kind == kind).cloned()
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

// Criterion 5.
#[test]
fn a_command_is_given_the_alert_in_its_environment() {
    let data = directory("environment");
    let out = data.join("out");
    let script = "printf '%s\\n' \"$ALERT_ID\" \"$ALERT_KIND\" \"$ALERT_SUBJECT\" \"$ALERT_PRIORITY\" \
                  \"$ALERT_CONDITION\" \"$ALERT_TRANSITION\" \"$1\" > \"$2.part\"; mv \"$2.part\" \"$2\"";
    let mut rule = shell("tell", script, "$(false) x");
    if let Action::Command(command) = &mut rule.action {
        command.push(out.display().to_string());
    }
    let mut service = Service::new(&data);
    service.configure(vec![rule]);
    let mut pipeline = Pipeline::new(&[]);
    raise(&mut pipeline, Priority::Alarm, 1);
    until(&mut service, &mut pipeline, "the output", |_| out.exists());
    assert_eq!(
        read(&out),
        "1\ntest.condition\nsource:a b;$(false)\nalarm\nactive\nraised\n$(false) x\n"
    );
}

// Criteria 6 and 8.
#[test]
fn a_failing_command_is_reported_until_it_succeeds() {
    let data = directory("failing");
    let ok = data.join("ok");
    let mut rule = shell("flaky", "test -e \"$1\"", &ok.display().to_string());
    rule.repeat = Some(Duration::from_secs(2));
    let mut service = Service::new(&data);
    service.configure(vec![rule]);
    let mut pipeline = Pipeline::new(&[]);
    raise(&mut pipeline, Priority::Alarm, 1);
    until(&mut service, &mut pipeline, "failed", |p| {
        alert(p, ACTION_FAILED).is_some() && alert(p, UNDELIVERED).is_some()
    });
    let failed = alert(&pipeline, ACTION_FAILED).expect("failed");
    assert_eq!(failed.priority, Priority::Caution);
    assert_eq!(failed.identity.subject, Subject::Output("flaky".into()));
    let problems = service.take_problems();
    assert_eq!(problems.len(), 1, "{problems:?}");
    std::fs::write(&ok, "").expect("written");
    // The repeat tries again.
    let started = Instant::now();
    let mut at = 10;
    while alert(&pipeline, ACTION_FAILED).is_some_and(|a| a.condition != Condition::Ended)
        || alert(&pipeline, UNDELIVERED).is_some_and(|a| a.condition != Condition::Ended)
    {
        service.step(&mut pipeline, Monotonic::from_secs(at));
        at += 1;
        assert!(started.elapsed() < Duration::from_secs(20), "still failed");
        std::thread::sleep(Duration::from_millis(20));
    }
}

// Criterion 7.
#[test]
fn a_command_that_does_not_end_delays_nothing_and_is_stopped() {
    let data = directory("endless");
    let out = data.join("out");
    let mut service = Service::with_limit(&data, Duration::from_millis(500));
    service.configure(vec![
        shell("endless", "exec sleep 60", ""),
        shell("quick", "echo done > \"$1\"", &out.display().to_string()),
    ]);
    let mut pipeline = Pipeline::new(&[]);
    raise(&mut pipeline, Priority::Alarm, 1);
    let started = Instant::now();
    service.step(&mut pipeline, Monotonic::from_secs(1));
    assert!(started.elapsed() < Duration::from_secs(5));
    until(&mut service, &mut pipeline, "the quick one", |_| {
        read(&out) == "done\n"
    });
    until(&mut service, &mut pipeline, "stopped", |p| {
        alert(p, ACTION_FAILED).is_some()
    });
    assert!(started.elapsed() < Duration::from_secs(30));
}

#[test]
fn the_tones_are_written_for_the_player() {
    let data = directory("tones");
    let _service = Service::new(&data);
    for priority in ["emergency", "alarm", "warning", "caution"] {
        let bytes = std::fs::read(data.join(format!("sounds/{priority}.wav"))).expect("a tone");
        assert_eq!((&bytes[..4], &bytes[8..12]), (&b"RIFF"[..], &b"WAVE"[..]));
    }
}

/// Raises an alert about a station of its own.
fn raise_about(pipeline: &mut Pipeline, station: u32, priority: Priority) {
    let identity = Identity {
        kind: "test.condition".into(),
        subject: Subject::Target(station),
        origin: Origin::Engine("test".into()),
    };
    let raise = Raise {
        identity,
        priority,
        details: Details::default(),
    };
    pipeline.raise(raise, Monotonic::from_secs(1));
}

/// A rule that writes down the alert it is given, and ends once `go` is there.
fn blocking(log: &Path, go: &Path) -> Rule {
    let script = "echo \"$ALERT_ID $ALERT_TRANSITION\" >> \"$1\"; while test ! -e \"$2\"; do sleep 0.02; done";
    let mut rule = shell("slow", script, &log.display().to_string());
    if let Action::Command(command) = &mut rule.action {
        command.push(go.display().to_string());
    }
    rule
}

// Criterion 11.
#[test]
fn what_waits_for_a_busy_rule_runs_the_most_urgent_first() {
    let data = directory("queue");
    let (log, go) = (data.join("log"), data.join("go"));
    let mut service = Service::new(&data);
    service.configure(vec![blocking(&log, &go)]);
    let mut pipeline = Pipeline::new(&[]);
    raise_about(&mut pipeline, 1, Priority::Caution);
    until(&mut service, &mut pipeline, "the first", |_| {
        read(&log) == "1 raised\n"
    });
    raise_about(&mut pipeline, 2, Priority::Warning);
    raise_about(&mut pipeline, 3, Priority::Emergency);
    raise_about(&mut pipeline, 4, Priority::Alarm);
    service.step(&mut pipeline, Monotonic::from_secs(2));
    std::fs::write(&go, "").expect("written");
    until(&mut service, &mut pipeline, "all four", |_| {
        read(&log) == "1 raised\n3 raised\n4 raised\n2 raised\n"
    });
}

// Criterion 12.
#[test]
fn what_waits_for_an_alert_that_was_taken_does_not_run() {
    let data = directory("taken");
    let (log, go) = (data.join("log"), data.join("go"));
    let mut service = Service::new(&data);
    service.configure(vec![blocking(&log, &go)]);
    let mut pipeline = Pipeline::new(&[]);
    raise_about(&mut pipeline, 1, Priority::Alarm);
    until(&mut service, &mut pipeline, "the first", |_| {
        read(&log) == "1 raised\n"
    });
    raise_about(&mut pipeline, 2, Priority::Alarm);
    raise_about(&mut pipeline, 3, Priority::Alarm);
    service.step(&mut pipeline, Monotonic::from_secs(2));
    let second = pipeline.alerts().load()[1].id;
    pipeline
        .acknowledge(second, "crew", Monotonic::from_secs(2))
        .expect("acknowledged");
    std::fs::write(&go, "").expect("written");
    until(&mut service, &mut pipeline, "the third", |_| {
        read(&log) == "1 raised\n3 raised\n"
    });
    assert_eq!(service.skipped(), 1);
}

/// Whether a process is still running; one that waits to be reaped is not.
#[cfg(target_os = "linux")]
fn running(process: &str) -> bool {
    let stat = read(Path::new(&format!("/proc/{process}/stat")));
    stat.rsplit_once(") ")
        .is_some_and(|(_, state)| !state.starts_with('Z'))
}

// Criterion 13.
#[cfg(target_os = "linux")]
#[test]
fn stopping_a_run_stops_what_it_started() {
    for (name, change) in [("late", false), ("changed", true)] {
        let data = directory(name);
        let out = data.join("child");
        let limit = if change { 60_000 } else { 500 };
        let mut service = Service::with_limit(&data, Duration::from_millis(limit));
        let script = "sleep 60 & echo $! > \"$1.part\"; mv \"$1.part\" \"$1\"; wait";
        service.configure(vec![shell("parent", script, &out.display().to_string())]);
        let mut pipeline = Pipeline::new(&[]);
        raise_about(&mut pipeline, 1, Priority::Alarm);
        until(&mut service, &mut pipeline, "started", |_| out.exists());
        let child = read(&out).trim().to_owned();
        assert!(running(&child));
        if change {
            service.configure(Vec::new());
        }
        until(&mut service, &mut pipeline, "stopped", |_| !running(&child));
    }
}

// Criterion 8.
#[test]
fn undelivered_ends_when_the_alarm_is_taken() {
    let data = directory("undelivered");
    let mut service = Service::new(&data);
    let mut pipeline = Pipeline::new(&[]);
    raise_about(&mut pipeline, 1, Priority::Alarm);
    service.step(&mut pipeline, Monotonic::from_secs(2));
    let condition = |p: &Pipeline| alert(p, UNDELIVERED).map(|a| a.condition);
    assert_eq!(condition(&pipeline), Some(Condition::Active));
    let first = pipeline.alerts().load()[0].id;
    pipeline
        .acknowledge(first, "crew", Monotonic::from_secs(3))
        .expect("acknowledged");
    service.step(&mut pipeline, Monotonic::from_secs(3));
    assert_eq!(condition(&pipeline), Some(Condition::Ended));
}

// Criterion 6: the alert of one rule ends while another's stays.
#[test]
fn each_rule_has_its_own_failure() {
    let data = directory("two-failures");
    let ok = data.join("ok");
    let mut flaky = shell("flaky", "test -e \"$1\"", &ok.display().to_string());
    flaky.repeat = Some(Duration::from_secs(2));
    let mut service = Service::new(&data);
    service.configure(vec![flaky, shell("broken", "false", "")]);
    assert_eq!(service.skipped(), 0);
    let mut pipeline = Pipeline::new(&[]);
    raise(&mut pipeline, Priority::Caution, 1);
    let failure = |p: &Pipeline, rule: &str| {
        let alerts = p.alerts().load();
        let subject = Subject::Output(rule.into());
        alerts
            .iter()
            .find(|a| a.identity.kind == ACTION_FAILED && a.identity.subject == subject)
            .map(|a| a.condition)
    };
    until(&mut service, &mut pipeline, "both failed", |p| {
        failure(p, "flaky").is_some() && failure(p, "broken").is_some()
    });
    std::fs::write(&ok, "").expect("written");
    let started = Instant::now();
    let mut at = 10;
    while failure(&pipeline, "flaky") != Some(Condition::Ended) {
        service.step(&mut pipeline, Monotonic::from_secs(at));
        at += 1;
        assert!(started.elapsed() < Duration::from_secs(20), "still failed");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(failure(&pipeline, "broken"), Some(Condition::Active));
    assert_eq!(alert(&pipeline, UNDELIVERED), None);
}

// Criterion 13: an engine that ends stops what it runs.
#[cfg(target_os = "linux")]
#[test]
fn dropping_the_service_stops_what_it_started() {
    let data = directory("dropped");
    let out = data.join("child");
    let mut service = Service::new(&data);
    let script = "sleep 60 & echo $! > \"$1.part\"; mv \"$1.part\" \"$1\"; wait";
    service.configure(vec![shell("parent", script, &out.display().to_string())]);
    let mut pipeline = Pipeline::new(&[]);
    raise_about(&mut pipeline, 1, Priority::Alarm);
    until(&mut service, &mut pipeline, "started", |_| out.exists());
    let child = read(&out).trim().to_owned();
    drop(service);
    let started = Instant::now();
    while running(&child) {
        assert!(started.elapsed() < Duration::from_secs(20), "still running");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn inputs_act_with_the_service_they_are_given() {
    let data = directory("inputs");
    let mut inputs = crate::inputs::Inputs::start(&[]);
    assert!(inputs.actions().is_none());
    inputs.act_with(Service::new(&data));
    assert!(inputs.actions().is_some());
}
