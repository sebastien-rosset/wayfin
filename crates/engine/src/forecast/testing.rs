//! A local server and a data directory for the tests of downloads.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use engine_api::utc_millis;

use super::Forecasts;
use super::nomads::Source;

/// What the server does with a request.
pub(crate) enum Answer {
    Body(u16, Vec<u8>),
    /// Says it has this many bytes, sends the others, and closes.
    CutOff(usize, Vec<u8>),
    /// Closes without a word.
    Nothing,
}

/// The requests in the order they came: when, the path, and the bytes asked for if not all.
pub(crate) type Asked = Arc<Mutex<Vec<(Instant, String, Option<(usize, usize)>)>>>;

/// The same server for another source: the address it answers at.
pub(crate) fn serve_at(
    answer: impl Fn(&str, Option<(usize, usize)>) -> Answer + Send + 'static,
) -> (String, Asked) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let address = listener.local_addr().expect("address");
    let asked: Asked = Arc::default();
    let log = Arc::clone(&asked);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { break };
            let mut request = [0; 4096];
            let read = stream.read(&mut request).unwrap_or(0);
            let text = String::from_utf8_lossy(&request[..read]).to_lowercase();
            let original = String::from_utf8_lossy(&request[..read]).into_owned();
            let path = original
                .split_whitespace()
                .nth(1)
                .unwrap_or_default()
                .to_owned();
            let range = text
                .lines()
                .find_map(|line| line.strip_prefix("range: bytes="))
                .and_then(|range| range.trim().split_once('-'))
                .and_then(|(first, last)| Some((first.parse().ok()?, last.parse().ok()?)));
            log.lock()
                .expect("log")
                .push((Instant::now(), path.clone(), range));
            let (status, length, body) = match answer(&path, range) {
                Answer::Body(status, body) => (status, body.len(), body),
                Answer::CutOff(length, body) => (200, length, body),
                Answer::Nothing => continue,
            };
            let head = format!(
                "HTTP/1.1 {status} X\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n"
            );
            // A client may hang up on an answer that is too large.
            let _ = stream
                .write_all(head.as_bytes())
                .and_then(|()| stream.write_all(&body));
        }
    });
    (format!("http://{address}"), asked)
}

/// A server that answers as `answer` says from a path and the first and last byte asked for.
pub(super) fn serve_ranges(
    answer: impl Fn(&str, Option<(usize, usize)>) -> Answer + Send + 'static,
) -> (Source, Asked) {
    let (base, asked) = serve_at(answer);
    let base_for_currents = base.clone();
    let source = Source {
        address: base.clone(),
        ecmwf: base.clone(),
        meteofrance: base.clone(),
        dwd: base,
        currents: base_for_currents.clone(),
        current_models: super::noaa::MODELS,
        https_only: false,
        pause: Duration::ZERO,
        now: || utc_millis("2026-12-30T20:00:00Z").expect("a time"),
    };
    (source, asked)
}

/// The same, for a server that is only asked for whole files.
pub(super) fn serve(answer: impl Fn(&str) -> Answer + Send + 'static) -> (Source, Asked) {
    serve_ranges(move |path, _| answer(path))
}

pub(super) fn paths(asked: &Asked) -> Vec<String> {
    let asked = asked.lock().expect("log");
    asked.iter().map(|(_, path, _)| path.clone()).collect()
}

/// A data directory of its own, removed when dropped.
pub(super) struct Directory(PathBuf);

impl Directory {
    pub(super) fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let name = format!(
            "forecast-download-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let path = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("directory");
        Self(path)
    }

    pub(super) fn open(&self, source: &Source) -> Forecasts {
        let mut forecasts = Forecasts::open(&self.0).expect("open");
        forecasts.source = source.clone();
        forecasts
    }
}

impl Drop for Directory {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The GRIB2 messages of `bytes` but for those of this parameter category and number.
pub(super) fn without(bytes: &[u8], category: u8, number: u8) -> Vec<u8> {
    let mut kept = Vec::new();
    let mut rest = bytes;
    while !rest.is_empty() {
        let length = u64::from_be_bytes(rest[8..16].try_into().expect("8"));
        let (message, after) = rest.split_at(usize::try_from(length).expect("small"));
        let mut at = 16;
        while message[at + 4] != 4 {
            at += u32::from_be_bytes(message[at..at + 4].try_into().expect("4")) as usize;
        }
        if message[at + 9..at + 11] != [category, number] {
            kept.extend_from_slice(message);
        }
        rest = after;
    }
    assert!(kept.len() < bytes.len(), "no such field");
    kept
}
