//! SPEC-0174: fetching a newer magnetic model.

use std::io::Write as _;
use std::net::TcpListener;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use engine_api::{
    Engine, Key, MagneticUpdate, ModelKind, ModelUpdateError, ModelUpdated, Position, Value, When,
    utc_millis,
};

use super::*;
use crate::download::published::{line, serve_published};
use crate::download::serve;

const STANDARD: &str = include_str!("../../../../geodesy/data/WMM.COF");
const HIGH: &str = include_str!("../../../../geodesy/data/WMMHR.COF");

/// A degree 12 model of a tilted dipole, so that it has a variation.
fn model(epoch: f64, name: &str, released: &str) -> String {
    let mut text = format!("{epoch:.1} {name} {released}\n");
    for n in 1..=12 {
        for m in 0..=n {
            let g = if (n, m) == (1, 0) { -29_000 } else { 0 };
            let h = if (n, m) == (1, 1) { 3_000 } else { 0 };
            text.push_str(&format!("{n} {m} {g} {h} 0 0\n"));
        }
    }
    text + "999999\n"
}

fn store(data: &std::path::Path, body: &str) -> (Store, Receiver<String>) {
    let (address, asked) = serve("200 OK", body.as_bytes().to_vec());
    (Store::load(data).0.fetching_from(address, false), asked)
}

/// The files of the models. The jobs store beside them keeps an update (SPEC-0268).
fn held(data: &std::path::Path) -> usize {
    std::fs::read_dir(data)
        .expect("directory")
        .map(|file| file.expect("a file").file_name())
        .filter(|name| !name.to_string_lossy().starts_with("jobs.sqlite"))
        .count()
}

fn date(year: f64) -> Date {
    Date::from_year(year).expect("a date")
}

/// The time at this point of a year, as a client gives it.
fn when(year: f64) -> When {
    let first = format!("{:04.0}-01-01T00:00:00Z", year.floor());
    let millis = utc_millis(&first).expect("a year");
    When::Utc(millis + (year.fract() * 365.0 * 86_400_000.0) as i64)
}

#[test]
fn a_newer_model_is_saved_and_in_force_at_once() {
    let data = folder("update-newer");
    let body = model(2030.0, "NEXT", "11/13/2029");
    let (store, asked) = store(&data, &body);
    let mut applied = None;
    let done = store
        .update_and(ModelKind::Standard, date(2026.0), |models| {
            applied = models.on(date(2031.0)).map(|m| m.name().to_owned());
        })
        .expect("updated");
    let ModelUpdated::Replaced { saved, today } = done else {
        panic!("{done:?}")
    };
    assert_eq!(saved.name, "NEXT");
    assert!((saved.valid_until - 2035.0).abs() < 1e-9);
    // Its years have not begun.
    assert_eq!(today.name, "WMM-2025");
    assert_eq!(applied.as_deref(), Some("NEXT"));
    assert_eq!(
        std::fs::read_to_string(data.join(FILE)).expect("saved"),
        body
    );
    assert_eq!(
        store
            .model(&when(2031.0))
            .expect("asked")
            .expect("a model")
            .name,
        "NEXT"
    );
    assert!(
        asked
            .recv()
            .expect("a request")
            .starts_with("GET /WMM.COF ")
    );
}

#[test]
fn the_high_resolution_model_is_saved_beside_the_standard_one() {
    let data = folder("update-high");
    let standard = model(2025.0, "COARSE", "11/13/2024");
    std::fs::write(data.join(FILE), &standard).expect("written");
    let (store, asked) = store(&data, HIGH);
    let done = store
        .update_magnetic_model(ModelKind::High)
        .expect("updated");
    let ModelUpdated::Replaced { saved, today } = done else {
        panic!("{done:?}")
    };
    assert_eq!(saved.name, "WMMHR-2025");
    assert_eq!(today.name, "WMMHR-2025");
    assert_eq!(
        std::fs::read_to_string(data.join(HIGH_FILE)).expect("saved"),
        HIGH
    );
    assert_eq!(
        std::fs::read_to_string(data.join(FILE)).expect("kept"),
        standard
    );
    assert!(
        asked
            .recv()
            .expect("a request")
            .starts_with("GET /WMMHR.COF ")
    );
}

#[test]
fn a_fetch_that_fails_changes_nothing() {
    let cases = [
        ("missing", serve("404 Not Found", Vec::new()).0),
        // Nothing listens on port 1.
        ("unreachable", "http://127.0.0.1:1".to_owned()),
        ("long", serve("200 OK", vec![b' '; 1_048_577]).0),
    ];
    for (name, address) in cases {
        let data = folder(&format!("update-{name}"));
        let store = Store::load(&data).0.fetching_from(address, false);
        let mut applied = false;
        let error = store
            .update_and(ModelKind::Standard, date(2026.0), |_| applied = true)
            .expect_err(name);
        assert!(
            matches!(error, ModelUpdateError::Fetch(_)),
            "{name}: {error}"
        );
        assert!(!applied, "{name}");
        assert_eq!(held(&data), 0, "{name}");
        assert_eq!(
            store
                .model(&when(2026.0))
                .expect("asked")
                .expect("a model")
                .name,
            "WMM-2025"
        );
    }
}

#[test]
fn what_is_not_the_model_asked_for_is_refused() {
    let next = model(2030.0, "NEXT", "11/13/2029");
    for (name, kind, body) in [
        ("nonsense", ModelKind::Standard, "nonsense"),
        ("cut", ModelKind::Standard, &next[..next.len() / 2]),
        ("high-as-standard", ModelKind::Standard, HIGH),
        ("standard-as-high", ModelKind::High, next.as_str()),
    ] {
        let data = folder(&format!("update-{name}"));
        let (store, _asked) = store(&data, body);
        let error = store.update_magnetic_model(kind).expect_err(name);
        assert!(
            matches!(error, ModelUpdateError::Refused(_)),
            "{name}: {error}"
        );
        assert_eq!(held(&data), 0, "{name}");
    }
}

#[test]
fn a_model_older_than_what_it_would_replace_is_refused() {
    let early = model(2020.0, "EARLY", "12/10/2019");
    let first = model(2025.0, "FIRST", "01/01/2024");
    let next = model(2030.0, "NEXT", "11/13/2029");
    let second = model(2030.0, "SECOND", "06/01/2030");
    for (name, there, body) in [
        ("epoch-built-in", None, &early),
        ("release-built-in", None, &first),
        (
            "epoch-file",
            Some(&next),
            &model(2025.0, "NOW", "12/01/2026"),
        ),
        ("release-file", Some(&second), &next),
    ] {
        let data = folder(&format!("update-{name}"));
        if let Some(there) = there {
            std::fs::write(data.join(FILE), there).expect("written");
        }
        let (store, _asked) = store(&data, body);
        let error = store
            .update_magnetic_model(ModelKind::Standard)
            .expect_err(name);
        assert_eq!(error, ModelUpdateError::Older, "{name}");
        assert_eq!(held(&data), usize::from(there.is_some()), "{name}");
    }
}

#[test]
fn a_file_that_cannot_be_read_or_is_out_of_use_is_replaced() {
    for (name, there) in [
        ("bad", "nonsense".to_owned()),
        ("old", model(2020.0, "OLD", "12/10/2019")),
    ] {
        let data = folder(&format!("update-replace-{name}"));
        std::fs::write(data.join(FILE), there).expect("written");
        let (store, _asked) = store(&data, STANDARD);
        let done = store
            .update_magnetic_model(ModelKind::Standard)
            .expect("updated");
        assert!(
            matches!(done, ModelUpdated::Replaced { .. }),
            "{name}: {done:?}"
        );
        assert_eq!(
            std::fs::read_to_string(data.join(FILE)).expect("saved"),
            STANDARD
        );
        assert_eq!(store.problem(), None, "{name}");
    }
}

#[test]
fn the_model_already_there_is_up_to_date_and_nothing_is_written() {
    let data = folder("update-built-in");
    let (held_store, _asked) = store(&data, STANDARD);
    assert_eq!(
        held_store.update_magnetic_model(ModelKind::Standard),
        Ok(ModelUpdated::UpToDate)
    );
    assert_eq!(held(&data), 0);

    let next = model(2030.0, "NEXT", "11/13/2029");
    std::fs::write(data.join(FILE), &next).expect("written");
    // Writing would fail, so up to date means nothing was written.
    std::fs::create_dir(data.join(format!("{FILE}.new"))).expect("directory");
    let (held_store, _asked) = store(&data, &next);
    assert_eq!(
        held_store.update_magnetic_model(ModelKind::Standard),
        Ok(ModelUpdated::UpToDate)
    );
}

#[test]
fn a_model_that_cannot_be_saved_is_said_and_not_used() {
    let data = folder("update-unwritable");
    std::fs::create_dir(data.join(format!("{FILE}.new"))).expect("directory");
    let (store, _asked) = store(&data, &model(2030.0, "NEXT", "11/13/2029"));
    let error = store
        .update_magnetic_model(ModelKind::Standard)
        .expect_err("not saved");
    assert!(matches!(error, ModelUpdateError::NotSaved(_)), "{error}");
    assert_eq!(
        store
            .model(&when(2031.0))
            .expect("asked")
            .expect("a model")
            .name,
        "WMM-2025"
    );
}

// Criterion 7.
#[test]
fn with_no_engine_the_next_load_uses_the_fetched_model() {
    let data = folder("update-next-start");
    let (store, _asked) = store(&data, &model(2030.0, "NEXT", "11/13/2029"));
    store
        .update_magnetic_model(ModelKind::Standard)
        .expect("updated");
    let again = Store::load(&data).0;
    assert_eq!(
        again
            .model(&when(2031.0))
            .expect("asked")
            .expect("a model")
            .name,
        "NEXT"
    );
}

// Criterion 8.
#[test]
fn an_engine_that_is_asked_for_no_update_opens_no_connection_for_one() {
    let data = folder("update-unasked");
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    listener.set_nonblocking(true).expect("nonblocking");
    let address = format!("http://{}", listener.local_addr().expect("address"));
    let mut engine = crate::start(&data).expect("started");
    engine.magnetic = engine.magnetic.clone().fetching_from(address, false);
    let place = Position::from_degrees(48.0, 11.0).expect("a place");
    let _ = engine.variation(place, &when(2026.0));
    let _ = engine.problem();
    std::thread::sleep(Duration::from_millis(300));
    assert!(listener.accept().is_err());
}

#[test]
fn the_published_addresses_are_of_the_repository_and_https() {
    assert!(super::super::PUBLISHED.starts_with("https://"));
    assert!(super::super::PUBLISHED.ends_with("/releases/download/magnetic-v1"));
}

/// A connection that sends a position, with no date, as long as the engine reads it.
fn receiver(data: &std::path::Path) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("address").port();
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("the engine");
        let body = "GPGLL,4807.038,N,01131.000,E,123519,A,A";
        let sum = body.bytes().fold(0, |sum, byte| sum ^ byte);
        while stream
            .write_all(format!("${body}*{sum:02X}\r\n").as_bytes())
            .is_ok()
        {
            std::thread::sleep(Duration::from_millis(100));
        }
    });
    std::fs::create_dir_all(data.join("connections")).expect("directory");
    std::fs::write(
        data.join("connections/gps.toml"),
        format!("schema = 1\nkind = \"tcp\"\nhost = \"127.0.0.1\"\nport = {port}\n"),
    )
    .expect("written");
}

// Criterion 6.
#[test]
fn a_running_engine_publishes_the_variation_of_the_fetched_model() {
    let data = folder("update-running");
    receiver(&data);
    let mut engine = crate::start(&data).expect("started");
    let path = Key::own("navigation.magneticVariation").expect("a path");
    let published = |engine: &crate::Handle| match engine.read().get(&path)?.value {
        Value::Number(radians) => Some(radians),
        _ => None,
    };
    let wait = |found: &dyn Fn() -> Option<f64>| {
        let until = Instant::now() + Duration::from_secs(10);
        loop {
            if let Some(value) = found() {
                return value;
            }
            assert!(Instant::now() < until, "no variation");
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    let before = wait(&|| published(&engine));
    // East positive: the tilted dipole gives a variation far from the built-in one.
    let body = model(2025.0, "TILTED", "01/01/2026");
    let (address, _asked) = serve("200 OK", body.into_bytes());
    engine.magnetic = engine.magnetic.clone().fetching_from(address, false);
    engine
        .update_magnetic_model(ModelKind::Standard)
        .expect("updated");
    let place = Position::from_degrees(48.1173, 11.516_666).expect("a place");
    let answered = engine
        .variation(place, &when(2026.9))
        .expect("a variation")
        .variation
        .radians();
    assert!((answered - before).abs() > 0.05, "{answered} {before}");
    wait(&|| published(&engine).filter(|now| (now - before).abs() > 0.05));
}

#[test]
fn a_file_that_is_not_used_is_said_by_the_store_and_the_running_engine() {
    let data = folder("update-problem");
    assert_eq!(Store::load(&data).0.problem(), None);
    std::fs::write(data.join(FILE), "nonsense").expect("written");
    let engine = crate::start(&data).expect("started");
    for problem in [Store::load(&data).0.problem(), engine.problem()] {
        let problem = problem.expect("a problem");
        assert!(problem.starts_with(FILE), "{problem}");
    }
}

fn put(data: &std::path::Path, name: &str, content: &str) {
    std::fs::write(data.join(name), content).expect("written");
}

fn named(store: &Store, year: f64) -> String {
    store
        .model(&when(year))
        .expect("asked")
        .expect("a model")
        .name
}

// SPEC-0148 criterion 16: files of two epochs each answer their years.
#[test]
fn a_model_of_later_years_leaves_the_present_ones_to_the_other_file() {
    let data = folder("two-epochs");
    put(&data, HIGH_FILE, HIGH);
    put(&data, FILE, &model(2030.0, "NEXT", "11/13/2029"));
    let store = Store::load(&data).0;
    assert_eq!(named(&store, 2026.0), "WMMHR-2025");
    assert_eq!(named(&store, 2031.0), "NEXT");
    assert_eq!(store.problem(), None);
}

// SPEC-0148 criterion 16.
#[test]
fn a_model_file_under_any_name_of_its_family_is_read() {
    let data = folder("kept-names");
    put(&data, "WMM-2025.COF", &model(2025.0, "NOW", "12/01/2026"));
    put(&data, FILE, &model(2030.0, "NEXT", "11/13/2029"));
    put(&data, "other.COF", "nonsense");
    let store = Store::load(&data).0;
    assert_eq!(named(&store, 2027.0), "NOW");
    assert_eq!(named(&store, 2031.0), "NEXT");
    assert_eq!(store.problem(), None);
}

// SPEC-0148 criterion 6.
#[test]
fn a_file_of_earlier_years_answers_them_only() {
    let data = folder("earlier-years");
    put(&data, FILE, &model(2020.0, "EARLY", "12/01/2021"));
    let store = Store::load(&data).0;
    assert_eq!(named(&store, 2022.0), "EARLY");
    assert_eq!(named(&store, 2026.0), "WMM-2025");
    assert_eq!(store.problem(), None);
}

// SPEC-0174 criterion 10.
#[test]
fn the_model_that_an_update_replaces_keeps_answering_its_years() {
    for (kind, file, kept) in [
        (ModelKind::Standard, FILE, "WMM-2025.COF"),
        (ModelKind::High, HIGH_FILE, "WMMHR-2025.COF"),
    ] {
        let data = folder(&format!("update-keeps-{kept}"));
        let (there, next) = match kind {
            ModelKind::Standard => (
                model(2025.0, "NOW", "12/01/2026"),
                model(2030.0, "NEXT", "11/13/2029"),
            ),
            ModelKind::High => (
                HIGH.to_owned(),
                HIGH.replacen("2025.0", "2030.0", 1)
                    .replacen("WMMHR-2025", "WMMHR-2030", 1),
            ),
        };
        put(&data, file, &there);
        let (store, _asked) = store(&data, &next);
        let before = named(&store, 2027.0);
        store.update_magnetic_model(kind).expect("updated");
        assert_eq!(named(&store, 2027.0), before);
        assert_ne!(named(&store, 2031.0), before);
        assert_eq!(
            std::fs::read_to_string(data.join(kept)).expect("kept"),
            there
        );
        assert_eq!(named(&Store::load(&data).0, 2027.0), before);
    }
}

// SPEC-0174 criterion 10: a new release for the same years leaves nothing behind.
#[test]
fn a_newer_release_of_the_same_years_replaces_the_file() {
    let data = folder("update-release");
    put(&data, FILE, &model(2025.0, "FIRST", "12/01/2026"));
    let (store, _asked) = store(&data, &model(2025.0, "SECOND", "12/02/2026"));
    store
        .update_magnetic_model(ModelKind::Standard)
        .expect("updated");
    assert_eq!(held(&data), 1);
}

fn until(what: impl Fn() -> bool) {
    let end = Instant::now() + Duration::from_secs(10);
    while !what() {
        assert!(Instant::now() < end, "it did not happen");
        std::thread::sleep(Duration::from_millis(20));
    }
}

// SPEC-0174 criterion 11.
#[test]
fn a_running_engine_takes_a_file_that_another_process_wrote() {
    let data = folder("update-followed");
    receiver(&data);
    let engine = crate::start(&data).expect("started");
    let path = Key::own("navigation.magneticVariation").expect("a path");
    let published = || match engine.read().get(&path)?.value {
        Value::Number(radians) => Some(radians),
        _ => None,
    };
    until(|| published().is_some());
    let before = published().expect("a variation");

    // As `magnetic update` on the command line does.
    let (other, _asked) = store(&data, &model(2025.0, "TILTED", "01/01/2026"));
    other
        .update_magnetic_model(ModelKind::Standard)
        .expect("updated");
    until(|| published().is_some_and(|now| (now - before).abs() > 0.05));
    assert_eq!(
        engine
            .model(&when(2026.0))
            .expect("asked")
            .expect("a model")
            .name,
        "TILTED"
    );

    // And when the file is taken away.
    std::fs::remove_file(data.join(FILE)).expect("removed");
    until(|| {
        engine
            .model(&when(2026.0))
            .expect("asked")
            .is_some_and(|m| m.name == "WMM-2025")
    });
    until(|| published().is_some_and(|now| (now - before).abs() < 0.01));
}

// SPEC-0174 criterion 11.
#[test]
fn a_running_engine_says_what_is_wrong_with_a_file_that_appears() {
    let data = folder("update-followed-bad");
    let engine = crate::start(&data).expect("started");
    assert_eq!(engine.problem(), None);
    put(&data, FILE, "nonsense");
    until(|| engine.problem().is_some_and(|why| why.starts_with(FILE)));
}

// SPEC-0174 criterion 10: a kept file of a later release is not overwritten.
#[test]
fn a_later_release_that_was_kept_stays() {
    let data = folder("update-kept-later");
    let later = model(2025.0, "LATER", "12/02/2026");
    put(&data, "WMM-2025.COF", &later);
    put(&data, FILE, &model(2025.0, "FIRST", "12/01/2026"));
    let (store, _asked) = store(&data, &model(2030.0, "NEXT", "11/13/2029"));
    store
        .update_magnetic_model(ModelKind::Standard)
        .expect("updated");
    let kept = std::fs::read_to_string(data.join("WMM-2025.COF")).expect("kept");
    assert_eq!(kept, later);
}

// SPEC-0174 criterion 3, with a file to keep.
#[test]
fn a_save_that_fails_leaves_the_kept_files_as_they_were() {
    let there = model(2025.0, "NOW", "12/02/2026");
    let older = model(2025.0, "BEFORE", "12/01/2026");
    for kept in [None, Some(&older)] {
        let data = folder(&format!("update-unsaved-{}", kept.is_some()));
        put(&data, FILE, &there);
        if let Some(kept) = kept {
            put(&data, "WMM-2025.COF", kept);
        }
        std::fs::create_dir(data.join(format!("{FILE}.new"))).expect("directory");
        let (store, _asked) = store(&data, &model(2030.0, "NEXT", "11/13/2029"));
        store
            .update_magnetic_model(ModelKind::Standard)
            .expect_err("not saved");
        assert_eq!(
            std::fs::read_to_string(data.join("WMM-2025.COF")).ok(),
            kept.cloned()
        );
    }
}

// SPEC-0148 criterion 16: of one epoch and degree the latest release answers, whatever the names.
#[test]
fn of_one_epoch_the_latest_release_answers() {
    let data = folder("releases");
    put(&data, FILE, &model(2025.0, "OLD", "12/01/2026"));
    put(&data, "WMM-a.COF", &model(2025.0, "UNDATED", "-"));
    put(&data, "WMM-b.COF", &model(2025.0, "NEW", "12/03/2026"));
    put(&data, "WMM-c.COF", &model(2025.0, "BETWEEN", "12/02/2026"));
    assert_eq!(named(&Store::load(&data).0, 2026.0), "NEW");
}

// SPEC-0174 criterion 11.
#[test]
fn a_running_engine_takes_a_file_that_changed() {
    let data = folder("update-changed");
    put(&data, FILE, &model(2025.0, "ONE", "12/01/2026"));
    let engine = crate::start(&data).expect("started");
    assert_eq!(
        engine
            .model(&when(2026.0))
            .expect("asked")
            .expect("a model")
            .name,
        "ONE"
    );
    put(&data, FILE, &model(2025.0, "OTHER", "12/02/2026"));
    until(|| {
        engine
            .model(&when(2026.0))
            .expect("asked")
            .is_some_and(|m| m.name == "OTHER")
    });
}

// A pipe would hold up whoever reads it, which is also the running engine.
#[cfg(unix)]
#[test]
fn what_is_no_regular_file_is_not_read() {
    let data = folder("update-pipe");
    let made = std::process::Command::new("mkfifo")
        .arg(data.join(FILE))
        .status()
        .expect("mkfifo");
    assert!(made.success());
    let (said, problem) = std::sync::mpsc::channel();
    std::thread::spawn(move || said.send(Store::load(&data).0.problem()));
    let problem = problem
        .recv_timeout(Duration::from_secs(5))
        .expect("the load returns")
        .expect("a problem");
    assert!(problem.starts_with(FILE), "{problem}");
}

// SPEC-0148 criterion 16: of two files that are alike in all else, the usual name answers.
#[test]
fn of_two_files_of_one_release_the_usual_name_answers() {
    for (usual, other) in [(FILE, "WMM-z.COF"), (HIGH_FILE, "WMMHR-z.COF")] {
        let data = folder(&format!("usual-{usual}"));
        let of = |name: &str| match usual {
            FILE => model(2025.0, name, "12/01/2026"),
            _ => HIGH.replacen("WMMHR-2025", name, 1),
        };
        put(&data, usual, &of("USUAL"));
        put(&data, other, &of("OTHER"));
        assert_eq!(named(&Store::load(&data).0, 2026.0), "USUAL");
    }
}

/// A store whose server publishes `said` beside the standard model `body`.
fn published(
    data: &std::path::Path,
    body: &str,
    said: Vec<u8>,
) -> (Store, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
    let (address, asked) = serve_published(FILE, body.as_bytes().to_vec(), said);
    (Store::load(data).0.fetching_from(address, false), asked)
}

fn update(store: &Store) -> Result<ModelUpdated, ModelUpdateError> {
    store.update_and(ModelKind::Standard, date(2026.0), |_| {})
}

// SPEC-0292, criteria 1 and 2
#[test]
fn a_model_already_held_or_built_in_is_not_fetched() {
    let next = model(2030.0, "NEXT", "11/13/2029");
    for (name, body, there) in [
        ("sha-held", next.as_str(), Some(next.as_str())),
        ("sha-built-in", STANDARD, None),
    ] {
        let data = folder(name);
        if let Some(there) = there {
            std::fs::write(data.join(FILE), there).expect("written");
        }
        let files = held(&data);
        let (store, asked) = published(&data, body, line(body.as_bytes(), FILE));
        assert_eq!(update(&store), Ok(ModelUpdated::UpToDate), "{name}");
        assert_eq!(*asked.lock().expect("lock"), ["WMM.COF.sha256"], "{name}");
        assert_eq!(held(&data), files, "{name}");
    }
}

// SPEC-0292, criteria 3 and 7
#[test]
fn a_model_not_held_or_damaged_is_fetched() {
    let next = model(2030.0, "NEXT", "11/13/2029");
    for (name, held, body) in [
        ("sha-new", None, next.as_str()),
        ("sha-damaged", Some("nonsense"), STANDARD),
    ] {
        let data = folder(name);
        if let Some(held) = held {
            std::fs::write(data.join(FILE), held).expect("written");
        }
        let (store, asked) = published(&data, body, line(body.as_bytes(), FILE));
        let done = update(&store).expect(name);
        assert!(matches!(done, ModelUpdated::Replaced { .. }), "{name}");
        assert_eq!(
            *asked.lock().expect("lock"),
            ["WMM.COF.sha256", "WMM.COF"],
            "{name}"
        );
        assert_eq!(std::fs::read_to_string(data.join(FILE)).expect(name), body);
    }
}

// SPEC-0292, criteria 4 and 6
#[test]
fn a_model_without_the_published_hash_is_not_installed() {
    let next = model(2030.0, "NEXT", "11/13/2029");
    let other = line(b"another", FILE);
    for (name, said, refused) in [
        ("sha-other", other, true),
        ("sha-nonsense", b"nonsense".to_vec(), false),
        ("sha-long", vec![b'0'; 2000], false),
    ] {
        let data = folder(name);
        let (store, _asked) = published(&data, &next, said);
        let error = update(&store).expect_err(name);
        assert_eq!(
            matches!(error, ModelUpdateError::Refused(_)),
            refused,
            "{name}: {error}"
        );
        assert!(!data.join(FILE).exists(), "{name}");
    }
}

// SPEC-0292, criterion 2: a built-in copy counts only with no file in the data directory.
#[test]
fn a_stale_file_beside_the_built_in_model_is_replaced() {
    let data = folder("sha-stale");
    std::fs::write(data.join(FILE), model(2025.0, "OLD", "01/01/2024")).expect("written");
    let (store, asked) = published(&data, STANDARD, line(STANDARD.as_bytes(), FILE));
    let done = update(&store).expect("updated");
    assert!(matches!(done, ModelUpdated::Replaced { .. }), "{done:?}");
    assert_eq!(asked.lock().expect("lock").len(), 2);
}
