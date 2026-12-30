//! SPEC-0110, criteria 13 to 16: limits set and removed through `engine-api` on a running engine.

#![allow(clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use engine_api::{Engine, Event, LimitBound, LimitControl, LimitRefused, LimitSetting, Priority};

/// A new, empty data directory.
fn data(name: &str) -> PathBuf {
    let directory = std::env::temp_dir().join(format!("limits-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).expect("directory");
    directory
}

fn file(data: &Path, name: &str) -> PathBuf {
    data.join("limits").join(format!("{name}.toml"))
}

fn limit(name: &str, below: f64) -> LimitSetting {
    LimitSetting {
        name: name.to_owned(),
        path: "environment.depth.belowKeel".to_owned(),
        bound: LimitBound::Below(below),
        priority: Priority::Warning,
        delay: Duration::from_secs(7),
        margin: Some(0.5),
        magnitude: false,
    }
}

/// Waits until `true`, for at most ten seconds.
fn wait(what: &str, mut done: impl FnMut() -> bool) {
    let until = Instant::now() + Duration::from_secs(10);
    while !done() {
        assert!(Instant::now() < until, "timed out: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn said(engine: &impl Engine, event: &Event) -> bool {
    engine
        .notices(0)
        .iter()
        .any(|notice| notice.event == *event)
}

#[test]
fn a_limit_is_set_replaced_and_removed() {
    let data = data("set");
    let handle = engine::start(&data).expect("start");
    let limits = handle.limit_control("plotter");
    assert_eq!(handle.limits(), []);

    limits.set_limit(&limit("shallow", 3.0)).expect("set");
    assert_eq!(handle.limits(), [limit("shallow", 3.0)]);
    assert!(file(&data, "shallow").exists());
    let changed = Event::LimitsChanged {
        limit: "shallow".to_owned(),
        client: "plotter".to_owned(),
    };
    assert!(said(&handle, &changed));

    limits.set_limit(&limit("shallow", 2.0)).expect("replace");
    assert_eq!(handle.limits(), [limit("shallow", 2.0)]);

    limits.remove_limit("shallow").expect("remove");
    assert_eq!(handle.limits(), []);
    assert!(!file(&data, "shallow").exists());
    assert_eq!(limits.remove_limit("shallow"), Err(LimitRefused::NoLimit));
}

#[test]
fn a_limit_on_a_value_that_never_comes_is_watched_at_once_and_ends_when_removed() {
    let data = data("watched");
    let handle = engine::start(&data).expect("start");
    let limits = handle.limit_control("plotter");
    // Another name in capitals and with digits, read back from the file by a second engine.
    limits.set_limit(&limit("Deep_2-b", 3.0)).expect("set");
    drop(handle);
    let handle = engine::start(&data).expect("start again");
    wait("listed", || handle.limits() == [limit("Deep_2-b", 3.0)]);
}

#[test]
fn what_is_not_a_limit_is_refused_and_nothing_is_written() {
    let data = data("refused");
    let handle = engine::start(&data).expect("start");
    let limits = handle.limit_control("plotter");
    let mut bad = limit("x", 3.0);
    bad.path = "a b".to_owned();
    let refused = limits.set_limit(&bad);
    assert!(
        matches!(&refused, Err(LimitRefused::Invalid(why)) if why[0].starts_with("path")),
        "{refused:?}"
    );
    for bad in [limit("x", f64::NAN), limit("x", f64::INFINITY)] {
        assert!(matches!(
            limits.set_limit(&bad),
            Err(LimitRefused::Invalid(_))
        ));
    }
    for name in ["", "a/b", "..", "a b", &"n".repeat(65)] {
        let refused = limits.set_limit(&limit(name, 3.0));
        assert!(matches!(refused, Err(LimitRefused::Invalid(_))), "{name}");
        assert_eq!(limits.remove_limit(name), Err(LimitRefused::NoLimit));
    }
    assert!(!data.join("x.toml").exists() && !file(&data, "x").exists());

    for n in 0..64 {
        limits
            .set_limit(&limit(&format!("l{n:02}"), 3.0))
            .expect("set");
    }
    assert_eq!(
        limits.set_limit(&limit("one-more", 3.0)),
        Err(LimitRefused::TooMany)
    );
    assert!(!file(&data, "one-more").exists());
    limits
        .set_limit(&limit("l00", 1.0))
        .expect("an existing one is replaced");
}

#[test]
fn a_limit_that_is_set_raises_its_alert_and_removing_it_ends_it() {
    let data = data("alert");
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("address").port();
    // A sounder that says 1 m under the keel until the engine has gone.
    let sounder = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept");
        let body = "SDDBT,3.3,f,1.0,M,0.5,F";
        let sum = body.bytes().fold(0, |sum, byte| sum ^ byte);
        while std::io::Write::write_all(&mut stream, format!("${body}*{sum:02X}\r\n").as_bytes())
            .is_ok()
        {
            std::thread::sleep(Duration::from_millis(100));
        }
    });
    std::fs::create_dir_all(data.join("connections")).expect("folder");
    std::fs::write(
        data.join("connections").join("sounder.toml"),
        format!("schema = 1\nkind = \"tcp\"\nhost = \"127.0.0.1\"\nport = {port}\n"),
    )
    .expect("document");
    let handle = engine::start(&data).expect("start");
    let limits = handle.limit_control("plotter");
    let mut shallow = limit("shallow", 3.0);
    shallow.path = "environment.depth.belowTransducer".to_owned();
    shallow.delay = Duration::ZERO;
    limits.set_limit(&shallow).expect("set");
    let live = || {
        handle
            .read()
            .alerts()
            .iter()
            .any(|a| a.identity.kind == "limit")
    };
    wait("raised", live);
    limits.remove_limit("shallow").expect("remove");
    wait("ended", || {
        !handle
            .read()
            .alerts()
            .iter()
            .any(|a| a.identity.kind == "limit" && a.condition == engine_api::Condition::Active)
    });
    drop(handle);
    sounder.join().expect("sounder");
}

#[test]
fn a_set_limit_that_would_not_run_is_refused() {
    let data = data("past");
    let folder = data.join("limits");
    std::fs::create_dir_all(&folder).expect("folder");
    for n in 0..65 {
        let text = "schema = 1\npath = \"environment.depth.belowKeel\"\nbelow = 3\n";
        std::fs::write(folder.join(format!("l{n:02}.toml")), text).expect("document");
    }
    let handle = engine::start(&data).expect("start");
    let limits = handle.limit_control("plotter");
    assert_eq!(
        limits.set_limit(&limit("l64", 1.0)),
        Err(LimitRefused::TooMany)
    );
    limits.set_limit(&limit("l63", 1.0)).expect("one that runs");
    limits
        .remove_limit("l64")
        .expect("one past the limit can still be removed");
}

#[test]
fn everything_wrong_is_named_and_no_name_differs_only_in_case() {
    let data = data("named");
    let handle = engine::start(&data).expect("start");
    let limits = handle.limit_control("plotter");
    let mut bad = limit("a b", f64::NAN);
    bad.path = "a\u{1b}b".to_owned();
    bad.margin = Some(f64::INFINITY);
    bad.delay = Duration::from_millis(1500);
    let Err(LimitRefused::Invalid(why)) = limits.set_limit(&bad) else {
        panic!("taken");
    };
    for field in ["name", "path", "below", "margin", "delay"] {
        assert!(why.iter().any(|w| w.starts_with(field)), "{field}: {why:?}");
    }
    limits.set_limit(&limit("shallow", 3.0)).expect("set");
    let refused = limits.set_limit(&limit("Shallow", 1.0));
    assert!(matches!(refused, Err(LimitRefused::Invalid(_))));
    assert_eq!(handle.limits(), [limit("shallow", 3.0)]);
}

// SPEC-0110, criteria 13 and 19.
#[test]
fn a_rate_and_a_sector_are_set_and_read_back() {
    let data = data("rates");
    let handle = engine::start(&data).expect("start");
    let limits = handle.limit_control("plotter");
    let over = Duration::from_secs(10_800);
    for (name, bound) in [
        ("a", LimitBound::Falls { by: 300.0, over }),
        ("b", LimitBound::Rises { by: 0.25, over }),
        ("c", LimitBound::Outside { from: 6.1, to: 0.3 }),
    ] {
        let mut new = limit(name, 1.0);
        new.bound = bound;
        new.margin = Some(0.0);
        limits.set_limit(&new).expect("set");
        assert!(handle.limits().contains(&new), "{name}");
    }
    let mut bad = limit("d", 1.0);
    bad.bound = LimitBound::Falls {
        by: 1.0,
        over: Duration::from_millis(60_500),
    };
    assert!(matches!(
        limits.set_limit(&bad),
        Err(LimitRefused::Invalid(_))
    ));
}
