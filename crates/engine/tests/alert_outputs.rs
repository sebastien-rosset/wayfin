//! SPEC-0189 on a running engine: alerts reach the connections that ask for them, and a
//! connection that stops taking them is told.

#![allow(clippy::expect_used, clippy::panic)]

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use engine_api::Engine;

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

/// An alarm once the position that the gateways send is heard: its speed is 22 knots.
fn limit(data: &Path) {
    std::fs::create_dir_all(data.join("limits")).expect("directory");
    let text = "schema = 1\npath = \"navigation.speedOverGround\"\nabove = 1.0\ndelay = 0\n";
    std::fs::write(data.join("limits/speed.toml"), text).expect("limit");
}

fn cautioned(engine: &dyn Engine) -> bool {
    engine
        .read()
        .alerts()
        .iter()
        .any(|a| a.identity.kind == "output.stopped")
}

/// Criteria 1, 4 and 10.
#[test]
fn written_where_asked_and_told_when_it_cannot_be() {
    let plain = Gateway::new();
    let asking = Gateway::new();
    let data = data("alerts");
    connect(&data, "a", &plain.document(""));
    connect(&data, "b", &asking.document("alert_output = [\"alr\"]\n"));
    limit(&data);
    let engine = engine::start(&data).expect("an engine");

    wait("the alarm", || (asking.count("ALR") > 0).then_some(()));
    std::thread::sleep(Duration::from_secs(3));
    assert_eq!(plain.count("ALR"), 0);
    assert!(!cautioned(&engine));

    // The other end goes away for good, so that the next report cannot get out.
    drop(asking);
    wait("the caution", || cautioned(&engine).then_some(()));
}
