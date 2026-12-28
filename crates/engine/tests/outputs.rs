//! SPEC-0188: outputs read and switched through `engine-api`, on a running engine.
//!
//! Criterion 11 of SPEC-0188 is the `compile_fail` doctest of `OutputControl` in `engine-api`.

#![allow(clippy::expect_used, clippy::panic)]

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use engine_api::{
    Bearings, Carries, CoursePoint, Engine, Event, Output, OutputChoice, OutputControl,
    OutputFault, OutputRefused, OutputState, Safety as _,
};
use geodesy::Position;

const RMC: &str = "GPRMC,123519,A,4807.038,N,01131.000,E,022.4,084.4,230394,003.1,W";

/// A new, empty data directory.
fn data(name: &str) -> PathBuf {
    let directory = std::env::temp_dir().join(format!("outputs-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(directory.join("connections")).expect("directory");
    directory
}

fn file(data: &Path, id: &str) -> PathBuf {
    data.join("connections").join(format!("{id}.toml"))
}

fn connect(data: &Path, id: &str, body: &str) {
    std::fs::write(file(data, id), body).expect("document");
}

/// An instrument on the other end of a TCP connection: it sends the position while `fed`, and keeps
/// the lines that it is sent.
struct Gateway {
    port: u16,
    fed: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    lines: Arc<Mutex<Vec<String>>>,
    thread: Option<JoinHandle<()>>,
}

impl Gateway {
    fn new() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let port = listener.local_addr().expect("address").port();
        listener.set_nonblocking(true).expect("nonblocking");
        let fed = Arc::new(AtomicBool::new(true));
        let stop = Arc::new(AtomicBool::new(false));
        let lines = Arc::new(Mutex::new(Vec::new()));
        let thread = {
            let (fed, stop, lines) = (Arc::clone(&fed), Arc::clone(&stop), Arc::clone(&lines));
            std::thread::spawn(move || serve(&listener, &fed, &stop, &lines))
        };
        Self {
            port,
            fed,
            stop,
            lines,
            thread: Some(thread),
        }
    }

    fn document(&self, more: &str) -> String {
        format!(
            "schema = 1\nkind = \"tcp\"\nhost = \"127.0.0.1\"\nport = {}\n{more}",
            self.port
        )
    }

    fn count(&self, formatter: &str) -> usize {
        let lines = self.lines.lock().expect("lines");
        lines.iter().filter(|l| l.contains(formatter)).count()
    }
}

impl Drop for Gateway {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn serve(listener: &TcpListener, fed: &AtomicBool, stop: &AtomicBool, lines: &Mutex<Vec<String>>) {
    let checksum = RMC.bytes().fold(0, |sum, byte| sum ^ byte);
    let position = format!("${RMC}*{checksum:02X}\r\n");
    let mut client: Option<(TcpStream, BufReader<TcpStream>)> = None;
    let mut fed_at = None::<Instant>;
    let mut line = String::new();
    while !stop.load(Ordering::Acquire) {
        if let Ok((stream, _)) = listener.accept() {
            stream.set_nonblocking(false).expect("blocking");
            stream
                .set_read_timeout(Some(Duration::from_millis(20)))
                .expect("timeout");
            let reader = BufReader::new(stream.try_clone().expect("clone"));
            client = Some((stream, reader));
        }
        let Some((stream, reader)) = &mut client else {
            std::thread::sleep(Duration::from_millis(10));
            continue;
        };
        if fed.load(Ordering::Acquire)
            && fed_at.is_none_or(|at| at.elapsed() >= Duration::from_millis(300))
        {
            let _ = stream.write_all(position.as_bytes());
            fed_at = Some(Instant::now());
        }
        match reader.read_line(&mut line) {
            Ok(0) => client = None,
            Ok(_) => {
                lines
                    .lock()
                    .expect("lines")
                    .push(line.trim_end().to_owned());
                line.clear();
            }
            Err(_) => {}
        }
    }
}

/// What `found` gives once it gives something.
fn wait<T>(what: &str, mut found: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        if let Some(value) = found() {
            return value;
        }
        assert!(Instant::now() < deadline, "never: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn output(engine: &dyn Engine, id: &str) -> Option<Output> {
    engine.outputs().into_iter().find(|o| o.connection == id)
}

fn states(engine: &dyn Engine, id: &str) -> Vec<(String, OutputState)> {
    output(engine, id)
        .map(|o| {
            o.course
                .into_iter()
                .chain(o.relay)
                .map(|s| (s.name, s.state))
                .collect()
        })
        .unwrap_or_default()
}

fn all(engine: &dyn Engine, id: &str, state: OutputState) -> Option<()> {
    let states = states(engine, id);
    (!states.is_empty() && states.iter().all(|(_, s)| *s == state)).then_some(())
}

fn course(names: &[&str]) -> OutputChoice {
    OutputChoice {
        course: names.iter().map(|&n| n.to_owned()).collect(),
        ..OutputChoice::default()
    }
}

fn stopped(engine: &dyn Engine) -> bool {
    engine
        .read()
        .alerts()
        .iter()
        .any(|a| a.identity.kind == "output.stopped")
}

fn there() -> CoursePoint {
    CoursePoint {
        position: Position::from_degrees(48.2, 11.7).expect("a position"),
        name: "HOME".to_owned(),
    }
}

/// Criteria 1, 2 and 3.
#[test]
fn switched_on_and_off() {
    let gateway = Gateway::new();
    let data = data("switch");
    connect(&data, "nmea", &gateway.document(""));
    let engine = engine::start(&data).expect("an engine");

    let off = wait("the connection", || output(&engine, "nmea"));
    assert_eq!(off.carries, Carries::Sentences);
    assert!(off.course.is_empty() && off.relay.is_empty());

    let deck = engine.safety("deck");
    wait("a position", || deck.go_to(there()).ok());
    let control = engine.output_control("a");
    control
        .set_outputs("nmea", &course(&["apb", "rmb"]))
        .expect("switched on");
    let on = output(&engine, "nmea").expect("listed");
    let names: Vec<&str> = on.course.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["apb", "rmb"]);
    wait("sentences", || {
        (gateway.count("APB") > 0 && gateway.count("RMB") > 0).then_some(())
    });
    wait("sending", || all(&engine, "nmea", OutputState::Sending));
    assert!(engine.notices(0).iter().any(|n| n.event
        == Event::OutputsChanged {
            connection: "nmea".to_owned(),
            client: "a".to_owned(),
        }));

    control.set_outputs("nmea", &course(&[])).expect("off");
    assert!(output(&engine, "nmea").expect("listed").course.is_empty());
    std::thread::sleep(Duration::from_millis(500));
    let sent = gateway.count("APB");
    std::thread::sleep(Duration::from_secs(2));
    assert_eq!(gateway.count("APB"), sent);
    assert!(!stopped(&engine));
    let text = std::fs::read_to_string(file(&data, "nmea")).expect("document");
    assert!(!text.contains("course_output"), "{text}");
}

/// Criteria 4, 5 and 10.
#[test]
fn kept_in_the_document() {
    let gateway = Gateway::new();
    let data = data("kept");
    let before = gateway.document("# the cockpit plotter\npriority = 7 # first\n");
    connect(&data, "nmea", &before);
    let engine = engine::start(&data).expect("an engine");
    let choice = OutputChoice {
        course: vec!["xte".to_owned()],
        bearings: Bearings::True,
        relay: vec!["depth".to_owned()],
    };
    engine
        .output_control("a")
        .set_outputs("nmea", &choice)
        .expect("switched on");
    let text = std::fs::read_to_string(file(&data, "nmea")).expect("document");
    assert!(text.starts_with(&before), "{text}");
    drop(engine);

    let engine = engine::start(&data).expect("an engine");
    let again = output(&engine, "nmea").expect("listed");
    assert_eq!(again.bearings, Bearings::True);
    assert_eq!(again.course.len(), 1);
    assert_eq!(again.relay.len(), 1);

    connect(
        &data,
        "nmea",
        &gateway.document("course_output = [\"rmb\"]\n"),
    );
    wait("the editor's choice", || {
        let now = output(&engine, "nmea")?;
        (now.course.first()?.name == "rmb" && now.relay.is_empty()).then_some(())
    });
}

/// Criterion 6.
#[test]
fn refused_and_left_as_it_was() {
    let gateway = Gateway::new();
    let data = data("refused");
    connect(&data, "nmea", &gateway.document(""));
    connect(
        &data,
        "old",
        "schema = 1\nkind = \"log\"\nfile = \"none.log\"\n",
    );
    let engine = engine::start(&data).expect("an engine");
    let control = engine.output_control("a");
    let unchanged = |id: &str, choice: &OutputChoice| {
        let before = std::fs::read(file(&data, id)).ok();
        let refused = control.set_outputs(id, choice).expect_err("refused");
        assert_eq!(std::fs::read(file(&data, id)).ok(), before);
        refused
    };

    assert_eq!(
        unchanged("none", &course(&["apb"])),
        OutputRefused::NoConnection
    );
    assert_eq!(
        unchanged("../nmea", &course(&["apb"])),
        OutputRefused::NoConnection
    );
    assert!(matches!(
        unchanged("old", &course(&["apb"])),
        OutputRefused::CannotCarry(_)
    ));
    assert!(matches!(
        unchanged("nmea", &course(&["navigation"])),
        OutputRefused::CannotCarry(_)
    ));
    assert!(matches!(
        unchanged("nmea", &course(&["nonsense"])),
        OutputRefused::CannotCarry(_)
    ));
    connect(&data, "nmea", "schema = 1\nkind = ");
    assert!(matches!(
        unchanged("nmea", &course(&["apb"])),
        OutputRefused::Unreadable(_)
    ));
}

/// Criteria 8 and 9.
#[test]
fn says_each_state() {
    let gateway = Gateway::new();
    let data = data("states");
    connect(
        &data,
        "a",
        &gateway.document("course_output = [\"apb\"]\nrelay = [\"depth\"]\n"),
    );
    let second = Gateway::new();
    // Only the first gives the position, so that it can go stale.
    second.fed.store(false, Ordering::Release);
    connect(
        &data,
        "b",
        &second.document("course_output = [\"apb\"]\npriority = 200\n"),
    );
    // Nothing listens there.
    connect(
        &data,
        "d",
        "schema = 1\nkind = \"tcp\"\nhost = \"127.0.0.1\"\nport = 9\nrelay = [\"depth\"]\n",
    );
    connect(
        &data,
        "c",
        "schema = 1\nkind = \"tcp\"\nhost = \"127.0.0.1\"\nport = 9\nenabled = false\n\
         relay = [\"wind\"]\n",
    );
    let engine = engine::start(&data).expect("an engine");
    wait("no course", || all(&engine, "a", OutputState::Waiting));
    wait("not chosen", || all(&engine, "b", OutputState::NotChosen));
    wait("not open", || all(&engine, "c", OutputState::NotOpen));
    wait("refused", || all(&engine, "d", OutputState::NotOpen));

    let deck = engine.safety("deck");
    wait("a position", || deck.go_to(there()).ok());
    let apb = |state| {
        states(&engine, "a")
            .contains(&("apb".to_owned(), state))
            .then_some(())
    };
    wait("sending", || apb(OutputState::Sending));
    gateway.fed.store(false, Ordering::Release);
    wait("stale", || apb(OutputState::Stopped(OutputFault::Stale)));
    gateway.fed.store(true, Ordering::Release);
    wait("sending again", || apb(OutputState::Sending));
}
