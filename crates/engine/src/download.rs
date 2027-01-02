//! Fetching a file when a person asks, and saving it whole (ADR-0038). Every request of every
//! download passes one gate (SPEC-0262).

use std::collections::HashMap;
#[cfg(test)]
use std::io::Read as _;
use std::io::Write as _;
use std::path::Path;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};
use std::time::{Duration, Instant};

use ureq::tls::{Certificate, RootCerts, TlsConfig};

/// The longest a fetch may take: the files are small, and a boat's link slow.
const FETCH_FOR: Duration = Duration::from_secs(300);

/// The longest a connection may take to open.
const CONNECT_FOR: Duration = Duration::from_secs(20);

/// How long before the second and the third try of a small file (SPEC-0262).
const AGAIN: [Duration; 2] = [Duration::from_secs(2), Duration::from_secs(8)];

/// The turns of the servers, shared by every download of the process.
static GATE: LazyLock<Gate> = LazyLock::new(Gate::default);

/// The longest a request waits for a server that asked to be left alone (SPEC-0265).
const LONGEST_WAIT: Duration = Duration::from_secs(60);

/// What is known of a server.
#[derive(Default)]
struct Turn {
    /// When its last request started.
    last: Option<Instant>,
    /// Until when it asked to be left alone.
    until: Option<Instant>,
}

/// One turn for each server.
#[derive(Default)]
struct Gate {
    servers: Mutex<HashMap<String, Arc<Mutex<Turn>>>>,
}

impl Gate {
    /// Asks when no other request to the server is in flight, at least `gap` after the last one
    /// started.
    fn pass<T>(&self, server: &str, gap: Duration, ask: impl FnOnce(&mut Turn) -> T) -> T {
        let turn = self.turn_of(server);
        let mut turn = turn.lock().unwrap_or_else(PoisonError::into_inner);
        turn.begin(gap);
        ask(&mut turn)
    }

    fn turn_of(&self, server: &str) -> Arc<Mutex<Turn>> {
        Arc::clone(
            self.servers
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .entry(server.to_owned())
                .or_default(),
        )
    }
}

impl Turn {
    /// Starts a request, at least `gap` after the last one started.
    fn begin(&mut self, gap: Duration) {
        if let Some(left) = self.last.and_then(|start| gap.checked_sub(start.elapsed())) {
            wait(left);
        }
        self.last = Some(Instant::now());
    }

    /// Waits as long as the server asked to be left alone, and refuses in its place where that
    /// is too long to wait.
    fn heed(&self) -> Result<(), Failed> {
        let left = self
            .until
            .map(|until| until.saturating_duration_since(Instant::now()));
        match left {
            Some(left) if left > LONGEST_WAIT => Err(Failed::Status(503)),
            Some(left) => {
                wait(left);
                Ok(())
            }
            None => Ok(()),
        }
    }

    /// Keeps how long the server now asks to be left alone.
    fn asked(&mut self, asked: Option<Duration>) {
        self.until = asked.and_then(|asked| Instant::now().checked_add(asked));
    }
}

/// The server of an address: its scheme, host and port.
fn server_of(address: &str) -> String {
    let server = match address.split_once("://") {
        Some((scheme, rest)) => {
            let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
            format!("{scheme}://{host}")
        }
        None => address.to_owned(),
    };
    server.to_ascii_lowercase()
}

/// The time a server asks for between two requests.
fn gap_of(server: &str) -> Duration {
    match server.split_once("://").map(|(_, host)| host) {
        Some("nomads.ncep.noaa.gov") => Duration::from_secs(1),
        Some("api.tidesandcurrents.noaa.gov") => Duration::from_millis(100),
        _ => Duration::ZERO,
    }
}

std::thread_local! {
    /// The bytes received by the requests of this thread since they were last taken.
    static RECEIVED: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Counts bytes that arrived (SPEC-0343).
pub(crate) fn note(bytes: usize) {
    let bytes = u64::try_from(bytes).unwrap_or(u64::MAX);
    RECEIVED.with(|received| received.set(received.get().saturating_add(bytes)));
}

/// The bytes counted on this thread since the last call.
pub(crate) fn take_received() -> u64 {
    RECEIVED.with(std::cell::Cell::take)
}

pub(crate) mod file;
pub(crate) mod published;

/// [`read`], in the server's turn and after the wait it asked for.
fn gated(
    address: &str,
    request: ureq::RequestBuilder<ureq::typestate::WithoutBody>,
    most: u64,
) -> Result<Vec<u8>, Failed> {
    in_turn(address, || read(request, most))
}

/// What `ask` answers, asked in the server's turn and after the wait it asked for. `ask` also says
/// how long the server now asks to be left alone.
fn in_turn<T>(
    address: &str,
    ask: impl FnOnce() -> (Result<T, Failed>, Option<Duration>),
) -> Result<T, Failed> {
    let server = server_of(address);
    GATE.pass(&server, gap_of(&server), |turn| {
        turn.heed()?;
        let (answer, asked) = ask();
        turn.asked(asked);
        answer
    })
}

#[allow(clippy::disallowed_methods)]
fn wait(length: Duration) {
    std::thread::sleep(length);
}

/// What was asked for did not come.
#[derive(Debug)]
pub(crate) enum Failed {
    /// The server answered with this status.
    Status(u16),
    /// The answer is over the limit.
    TooLarge,
    /// The answer ended before all of it was there.
    CutOff(String),
    /// Nothing was answered.
    Unreached(String),
    /// The whole time for a request ran out.
    Slow(String),
    /// The answer cannot be used.
    Unusable(String),
    /// The caller stopped before it was asked.
    Stopped,
}

impl Failed {
    /// Whether asking again may give another answer (SPEC-0254).
    pub(crate) fn may_pass(&self) -> bool {
        matches!(
            self,
            Self::Status(429 | 500 | 502 | 503 | 504) | Self::CutOff(_) | Self::Unreached(_)
        )
    }
}

impl std::fmt::Display for Failed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Status(status) => write!(f, "the server answered with status {status}"),
            Self::TooLarge => write!(f, "the answer is too large"),
            Self::CutOff(why) => write!(f, "the answer was cut off: {why}"),
            Self::Unreached(why) | Self::Slow(why) | Self::Unusable(why) => why.fmt(f),
            Self::Stopped => write!(f, "stopped"),
        }
    }
}

/// What fetches, keeping connections between requests.
pub(crate) fn agent(https_only: bool) -> ureq::Agent {
    let found = rustls_native_certs::load_native_certs();
    let roots: Vec<_> = found
        .certs
        .iter()
        .map(|certificate| Certificate::from_der(certificate.as_ref()).to_owned())
        .collect();
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let tls = TlsConfig::builder()
        .root_certs(RootCerts::new_with_certs(&roots))
        .unversioned_rustls_crypto_provider(provider)
        .build();
    ureq::Agent::config_builder()
        .https_only(https_only)
        // The headers of a refusal say how long to leave the server alone.
        .http_status_as_error(false)
        .timeout_connect(Some(CONNECT_FOR))
        .timeout_global(Some(FETCH_FOR))
        .tls_config(tls)
        .build()
        .into()
}

/// The answer to one request, at most `most` bytes of it.
pub(crate) fn get(agent: &ureq::Agent, address: &str, most: u64) -> Result<Vec<u8>, Failed> {
    gated(address, agent.get(address), most)
}

/// `length` bytes of a file, from `offset` on.
pub(crate) fn get_range(
    agent: &ureq::Agent,
    address: &str,
    offset: u64,
    length: u64,
) -> Result<Vec<u8>, Failed> {
    let last = offset.saturating_add(length.saturating_sub(1));
    let request = agent
        .get(address)
        .header("Range", format!("bytes={offset}-{last}"));
    let bytes = gated(address, request, length)?;
    if bytes.len() as u64 == length {
        Ok(bytes)
    } else {
        Err(Failed::CutOff("fewer bytes than asked for".to_owned()))
    }
}

/// What a file has from `offset` on, at most `most` bytes: less where it ends before.
pub(crate) fn get_start(
    agent: &ureq::Agent,
    address: &str,
    offset: u64,
    most: u64,
) -> Result<Vec<u8>, Failed> {
    let last = offset.saturating_add(most.saturating_sub(1));
    let request = agent
        .get(address)
        .header("Range", format!("bytes={offset}-{last}"));
    gated(address, request, most)
}

type Response = ureq::http::Response<ureq::Body>;

/// The response to a request; else why there is none, and how long the server asks to be left
/// alone.
fn called(
    request: ureq::RequestBuilder<ureq::typestate::WithoutBody>,
) -> Result<Response, (Failed, Option<Duration>)> {
    let response = request.call().map_err(|error| (unanswered(error), None))?;
    let status = response.status().as_u16();
    if status < 400 {
        return Ok(response);
    }
    Err((Failed::Status(status), asked_for(&response)))
}

/// How long a refusal asks to be left alone.
fn asked_for(response: &Response) -> Option<Duration> {
    matches!(response.status().as_u16(), 429 | 503)
        .then(|| response.headers().get("retry-after"))
        .flatten()
        .and_then(|value| value.to_str().ok()?.trim().parse().ok())
        .map(Duration::from_secs)
}

/// The answer, and how long the server asks to be left alone.
fn read(
    request: ureq::RequestBuilder<ureq::typestate::WithoutBody>,
    most: u64,
) -> (Result<Vec<u8>, Failed>, Option<Duration>) {
    let response = match called(request) {
        Ok(response) => response,
        Err((why, asked)) => return (Err(why), asked),
    };
    let body = as_it_comes(response, most, &mut || true);
    (body, None)
}

/// Why an answer did not come whole.
fn broken(error: std::io::Error) -> Failed {
    match ureq::Error::from(error) {
        ureq::Error::BodyExceedsLimit(_) => Failed::TooLarge,
        error @ ureq::Error::Timeout(ureq::Timeout::Global) => Failed::Slow(error.to_string()),
        error => Failed::CutOff(error.to_string()),
    }
}

/// Why a request had no answer to read.
fn unanswered(error: ureq::Error) -> Failed {
    match error {
        error @ ureq::Error::Timeout(ureq::Timeout::Global) => Failed::Slow(error.to_string()),
        error => Failed::Unreached(error.to_string()),
    }
}

/// The bytes of a large file, within a time of its own; `go_on` is asked as they come, and
/// stops them.
pub(crate) fn get_while(
    agent: &ureq::Agent,
    address: &str,
    most: u64,
    within: Duration,
    go_on: &mut dyn FnMut() -> bool,
) -> Result<Vec<u8>, Failed> {
    let request = agent
        .get(address)
        .config()
        .timeout_global(Some(within))
        .build();
    in_turn(address, || match called(request) {
        Ok(response) => (as_it_comes(response, most, go_on), None),
        Err((why, asked)) => (Err(why), asked),
    })
}

/// The body of a response, part by part.
fn as_it_comes(
    mut response: Response,
    most: u64,
    go_on: &mut dyn FnMut() -> bool,
) -> Result<Vec<u8>, Failed> {
    let mut body = response.body_mut().with_config().limit(most).reader();
    let mut bytes = Vec::new();
    let mut part = vec![0; 64 << 10];
    loop {
        let read = std::io::Read::read(&mut body, &mut part).map_err(broken)?;
        if read == 0 {
            return Ok(bytes);
        }
        note(read);
        bytes.extend_from_slice(&part[..read]);
        if !go_on() {
            return Err(Failed::Stopped);
        }
    }
}

/// The bytes at an address, at most `most` of them, tried again where a failure can pass.
pub(crate) fn fetch(address: &str, https_only: bool, most: u64) -> Result<Vec<u8>, String> {
    let agent = agent(https_only);
    tried(|| get(&agent, address, most), pause).map_err(|error| error.to_string())
}

/// Waits between tries. The unit tests of the callers do not.
fn pause(time: Duration) {
    if !cfg!(test) {
        wait(time);
    }
}

/// What `ask` answers, asked up to twice more where a failure can pass.
fn tried(
    mut ask: impl FnMut() -> Result<Vec<u8>, Failed>,
    mut pause: impl FnMut(Duration),
) -> Result<Vec<u8>, Failed> {
    let mut waits = AGAIN.into_iter();
    loop {
        match ask() {
            Err(why) if why.may_pass() => match waits.next() {
                Some(time) => pause(time),
                None => return Err(why),
            },
            answer => return answer,
        }
    }
}

/// Writes a file beside its place and renames it over it, so that a file cut short never takes
/// its place.
pub(crate) fn save(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut new = path.as_os_str().to_owned();
    new.push(".new");
    std::fs::File::create(&new)
        .and_then(|mut out| {
            out.write_all(bytes)?;
            out.sync_all()
        })
        .and_then(|()| std::fs::rename(&new, path))
        .inspect_err(|_| {
            // What was half written is not left; what cannot be removed stays.
            let _ = std::fs::remove_file(&new);
        })
}

/// The request line a server is asked with next, and the stream to answer on.
#[cfg(test)]
fn asked_next(listener: &std::net::TcpListener) -> (std::net::TcpStream, String) {
    let (mut stream, _) = listener.accept().expect("a request");
    let mut request = [0; 4096];
    let read = stream.read(&mut request).unwrap_or(0);
    let line = String::from_utf8_lossy(&request[..read]);
    let line = line.lines().next().unwrap_or_default().to_owned();
    (stream, line)
}

#[cfg(test)]
fn answer(mut stream: std::net::TcpStream, status: &str, body: &[u8]) {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(body);
}

/// A server that answers one request with a status and a body: its address, and the first line of
/// that request. It publishes no SHA-256 beside its file, so the tests that use it are those of
/// SPEC-0292, criterion 5.
#[cfg(test)]
pub(crate) fn serve(
    status: &'static str,
    body: Vec<u8>,
) -> (String, std::sync::mpsc::Receiver<String>) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    let address = listener.local_addr().expect("address");
    let (asked, was_asked) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        loop {
            let (stream, line) = asked_next(&listener);
            if line.contains(".sha256 ") {
                answer(stream, "404 Not Found", b"");
                continue;
            }
            let _ = asked.send(line);
            answer(stream, status, &body);
            break;
        }
    });
    (format!("http://{address}"), was_asked)
}

/// A server of these files, by name, for as long as the test runs: its address, and the names it
/// was asked for.
#[cfg(test)]
pub(crate) fn serve_files(files: Vec<(String, Vec<u8>)>) -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    let address = listener.local_addr().expect("address");
    let asked = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&asked);
    std::thread::spawn(move || {
        loop {
            let (stream, line) = asked_next(&listener);
            let name = line.split(' ').nth(1).unwrap_or_default();
            let name = name.trim_start_matches('/').to_owned();
            seen.lock().expect("lock").push(name.clone());
            match files.iter().find(|(held, _)| *held == name) {
                Some((_, body)) => answer(stream, "200 OK", body),
                None => answer(stream, "404 Not Found", b""),
            }
        }
    });
    (format!("http://{address}"), asked)
}

#[cfg(test)]
mod tests {
    use std::io::{Read as _, Write as _};
    use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
    use std::sync::{Arc, Mutex, mpsc};
    use std::time::{Duration, Instant};

    use super::{Failed, Gate, gap_of, server_of, unanswered};

    // SPEC-0262, criterion 1
    #[test]
    fn two_downloads_ask_a_server_one_after_the_other() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let address = format!("http://{}/file", listener.local_addr().expect("address"));
        let open = Arc::new(AtomicUsize::new(0));
        let most = Arc::new(AtomicUsize::new(0));
        let (seen, held) = (Arc::clone(&most), Arc::clone(&open));
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { break };
                let (open, most) = (Arc::clone(&held), Arc::clone(&seen));
                std::thread::spawn(move || {
                    let _ = stream.read(&mut [0; 4096]);
                    most.fetch_max(open.fetch_add(1, SeqCst) + 1, SeqCst);
                    super::wait(Duration::from_millis(100));
                    open.fetch_sub(1, SeqCst);
                    let answer =
                        "HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
                    let _ = stream.write_all(answer.as_bytes());
                });
            }
        });
        std::thread::scope(|threads| {
            for _ in 0..2 {
                threads.spawn(|| super::fetch(&address, false, 10).expect("an answer"));
            }
        });
        assert_eq!(most.load(SeqCst), 1);
    }

    // SPEC-0262, criterion 1
    #[test]
    fn a_server_has_one_request_at_a_time() {
        let gate = Gate::default();
        let ended = Mutex::new(false);
        let (begun, has_begun) = mpsc::channel();
        std::thread::scope(|threads| {
            threads.spawn(|| {
                gate.pass("http://a", Duration::ZERO, |_| {
                    begun.send(()).expect("sent");
                    super::wait(Duration::from_millis(100));
                    *ended.lock().expect("lock") = true;
                });
            });
            has_begun.recv().expect("the first is in");
            gate.pass("http://a", Duration::ZERO, |_| {
                assert!(*ended.lock().expect("lock"));
            });
        });
    }

    // SPEC-0262, criterion 2
    #[test]
    fn starts_are_kept_apart_whoever_asks() {
        let gate = Gate::default();
        let gap = Duration::from_millis(80);
        let start = || gate.pass("http://a", gap, |_| Instant::now());
        let (first, second) = std::thread::scope(|threads| {
            let other = threads.spawn(start);
            (start(), other.join().expect("joined"))
        });
        assert!(first.max(second) - first.min(second) >= gap);
    }

    // SPEC-0262, criterion 2
    #[test]
    fn the_servers_that_ask_for_time_are_given_it() {
        let gap = |address| gap_of(&server_of(address));
        assert_eq!(
            gap("https://nomads.ncep.noaa.gov/cgi-bin/filter_gfs_0p25.pl?a=/b"),
            Duration::from_secs(1)
        );
        assert_eq!(
            gap("https://API.tidesandcurrents.noaa.gov/mdapi"),
            Duration::from_millis(100)
        );
        assert_eq!(
            gap("https://example.org/nomads.ncep.noaa.gov"),
            Duration::ZERO
        );
        assert_eq!(server_of("http://127.0.0.1:81/x"), "http://127.0.0.1:81");
    }

    /// A server whose first answer asks to be left alone this many seconds; how often it was
    /// asked.
    fn busy(seconds: u32) -> (String, Arc<AtomicUsize>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let address = format!("http://{}/file", listener.local_addr().expect("address"));
        let asked = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&asked);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { break };
                let _ = stream.read(&mut [0; 4096]);
                let status = if counted.fetch_add(1, SeqCst) == 0 {
                    format!("503 Busy\r\nRetry-After: {seconds}")
                } else {
                    "200 OK".to_owned()
                };
                let answer =
                    format!("HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                let _ = stream.write_all(answer.as_bytes());
            }
        });
        (address, asked)
    }

    // SPEC-0265, criterion 5
    #[test]
    fn a_server_that_asks_for_a_wait_is_given_it() {
        let (address, asked) = busy(1);
        let agent = super::agent(false);
        let first = super::get(&agent, &address, 10);
        assert!(matches!(first, Err(Failed::Status(503))), "{first:?}");
        let since = Instant::now();
        super::get(&agent, &address, 10).expect("an answer");
        assert!(since.elapsed() >= Duration::from_millis(900));
        assert_eq!(asked.load(SeqCst), 2);
    }

    // SPEC-0265, criterion 6
    #[test]
    fn a_server_that_asks_for_long_is_not_asked() {
        let (address, asked) = busy(90);
        let agent = super::agent(false);
        let _ = super::get(&agent, &address, 10);
        let since = Instant::now();
        let second = super::get(&agent, &address, 10);
        assert!(matches!(second, Err(Failed::Status(503))), "{second:?}");
        assert!(since.elapsed() < Duration::from_secs(5));
        assert_eq!(asked.load(SeqCst), 1);
    }

    // SPEC-0262, criterion 3
    #[test]
    fn another_server_is_not_waited_for() {
        let gate = Gate::default();
        gate.pass("http://a", Duration::ZERO, |_| {
            gate.pass("http://b", Duration::ZERO, |_| {});
        });
    }

    // SPEC-0262, criterion 4
    #[test]
    fn a_small_file_is_tried_again_after_a_failure_that_can_pass() {
        let mut answers = vec![
            Ok(b"held".to_vec()),
            Err(Failed::Status(503)),
            Err(Failed::Status(503)),
        ];
        let mut waited = Vec::new();
        let got = super::tried(
            || answers.pop().expect("an answer"),
            |time| waited.push(time),
        );
        assert_eq!(got.expect("the third try"), b"held");
        assert_eq!(waited, [Duration::from_secs(2), Duration::from_secs(8)]);

        let mut asked = 0;
        let got = super::tried(
            || {
                asked += 1;
                Err(Failed::Status(404))
            },
            |_| {},
        );
        assert!(matches!(got, Err(Failed::Status(404))));
        assert_eq!(asked, 1);
    }

    // SPEC-0254, criterion 3
    #[test]
    fn a_request_that_ran_out_its_time_is_not_tried_again() {
        let slow = unanswered(ureq::Error::Timeout(ureq::Timeout::Global));
        assert!(matches!(slow, Failed::Slow(_)) && !slow.may_pass());
        let unreached = unanswered(ureq::Error::Timeout(ureq::Timeout::Connect));
        assert!(matches!(unreached, Failed::Unreached(_)) && unreached.may_pass());
    }

    // SPEC-0262, criterion 1: a large file is asked for as a small one is.
    #[test]
    fn a_large_file_that_is_refused_is_not_taken_for_its_bytes() {
        let (address, _asked) = super::serve("404 Not Found", b"not here".to_vec());
        let agent = super::agent(false);
        let within = Duration::from_secs(10);
        let answer = super::get_while(&agent, &address, 100, within, &mut || true);
        assert!(matches!(answer, Err(Failed::Status(404))), "{answer:?}");
    }

    // SPEC-0343, criterion 1
    #[test]
    fn what_is_received_is_counted() {
        let (address, _asked) = super::serve("200 OK", vec![b'x'; 70_000]);
        let agent = super::agent(false);
        super::take_received();
        let got = super::get(&agent, &address, 100_000).expect("got");
        assert_eq!(got.len(), 70_000);
        assert_eq!(super::take_received(), 70_000);
        assert_eq!(super::take_received(), 0);
    }
}
