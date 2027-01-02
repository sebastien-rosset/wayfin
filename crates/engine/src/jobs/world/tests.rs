//! SPEC-0286, criteria 4 and 5.

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};

use engine_api::{
    Area, ConnectionClass, JobChange as _, JobRead as _, JobRequest, JobState, NewJob,
    WorldMapRead as _,
};

use crate::download::published::{line, serve_published};
use crate::jobs::Queue;

struct Directory(PathBuf);

impl Directory {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "world-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, SeqCst)
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("a directory");
        Self(path)
    }
}

impl Drop for Directory {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A map with names and no tiles, built on `day`.
fn map(day: &str) -> Vec<u8> {
    let mut out = b"WORLDMAP1\n".to_vec();
    for text in [day, "credit"] {
        out.extend(u16::try_from(text.len()).expect("short").to_le_bytes());
        out.extend(text.as_bytes());
    }
    out.push(3);
    for (side, rank) in [(90_u16, 1_u8), (30, 5), (5, 99)] {
        out.extend(side.to_le_bytes());
        out.push(rank);
    }
    // zlib of nothing.
    let names = [0x78, 0x9c, 0x03, 0x00, 0x00, 0x00, 0x00, 0x01];
    out.extend(u32::try_from(names.len()).expect("short").to_le_bytes());
    out.extend(0_u32.to_le_bytes());
    out.extend(names);
    out
}

fn rotten(day: &str) -> Vec<u8> {
    let mut out = map(day);
    let last = out.len() - 1;
    out[last] ^= 0xff;
    out
}

/// The day of the map that is in use.
fn made(data: &Directory, bundled: &std::path::Path) -> Option<String> {
    let all = Area {
        south: -90.0,
        north: 90.0,
        west: -180.0,
        east: 180.0,
    };
    let maps = crate::world_map(&data.0, Some(bundled));
    maps.world_map(&all, 0)
        .expect("readable")
        .map(|map| map.made)
}

// Criterion 4
#[test]
fn the_later_built_of_the_downloaded_and_the_bundled_map_is_used() {
    let data = Directory::new();
    let bundled = data.0.join("bundled.bin");
    assert_eq!(made(&data, &bundled), None);
    std::fs::write(&bundled, map("2027-02-01")).expect("bundled");
    assert_eq!(made(&data, &bundled).as_deref(), Some("2027-02-01"));
    let downloaded = data.0.join("world-map.bin");
    std::fs::write(&downloaded, map("2027-01-01")).expect("older");
    assert_eq!(made(&data, &bundled).as_deref(), Some("2027-02-01"));
    std::fs::write(&downloaded, map("2027-03-01")).expect("newer");
    assert_eq!(made(&data, &bundled).as_deref(), Some("2027-03-01"));
    std::fs::write(&downloaded, b"damaged").expect("damaged");
    assert_eq!(made(&data, &bundled).as_deref(), Some("2027-02-01"));
    // Sound as far as its directory, with names that do not unpack.
    std::fs::write(&downloaded, rotten("2027-03-01")).expect("rotten");
    assert_eq!(made(&data, &bundled).as_deref(), Some("2027-02-01"));
}

/// Runs a world map job against a server that answers with `body`.
fn fetched(data: &Directory, body: Vec<u8>) -> (JobState, Option<String>) {
    answered(data, "200 OK", body)
}

fn answered(data: &Directory, status: &'static str, body: Vec<u8>) -> (JobState, Option<String>) {
    let (address, asked) = crate::download::serve(status, body);
    let mut queue = Queue::open(&data.0).expect("a queue");
    queue.from = Some(address);
    let mut policy = queue.policy().expect("a policy");
    policy.connection = ConnectionClass::Free;
    queue.set_policy(&policy).expect("set");
    let id = queue
        .add(&NewJob {
            request: JobRequest::WorldMap,
            priority: 0,
            not_before: None,
            every: None,
            regardless: false,
        })
        .expect("added");
    // Another test's child process can hold the runner's lock for a moment.
    while queue.run_due(&|| true).expect("run").is_none() {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(
        asked
            .recv_timeout(std::time::Duration::from_secs(10))
            .expect("asked")
            .contains("/world-map.bin")
    );
    let jobs = queue.jobs().expect("jobs");
    let job = jobs.into_iter().find(|job| job.id == id).expect("listed");
    assert_eq!(job.request, JobRequest::WorldMap);
    (job.state, job.problem)
}

// Criterion 5
#[test]
fn a_job_replaces_the_map_only_with_a_sound_one_that_is_no_older() {
    let data = Directory::new();
    let held = data.0.join("world-map.bin");
    assert_eq!(fetched(&data, map("2027-02-01")).0, JobState::Done);
    assert_eq!(std::fs::read(&held).expect("held"), map("2027-02-01"));
    let (state, problem) = fetched(&data, b"<html>sign in</html>".to_vec());
    assert_eq!(state, JobState::Waiting);
    assert!(problem.expect("why").contains("not a world map"));
    assert_eq!(fetched(&data, map("2027-01-01")).0, JobState::Done);
    assert_eq!(std::fs::read(&held).expect("held"), map("2027-02-01"));
    assert_eq!(fetched(&data, map("2027-03-01")).0, JobState::Done);
    assert_eq!(std::fs::read(&held).expect("held"), map("2027-03-01"));
    std::fs::write(&held, rotten("2027-04-01")).expect("rotten");
    assert_eq!(fetched(&data, map("2027-03-01")).0, JobState::Done);
    assert_eq!(std::fs::read(&held).expect("held"), map("2027-03-01"));
}

// Criterion 5
#[test]
fn a_map_unchanged_on_the_server_is_kept() {
    let data = Directory::new();
    let held = data.0.join("world-map.bin");
    std::fs::write(&held, map("2027-02-01")).expect("held");
    std::fs::write(data.0.join("world-map.bin.tag"), "\"a\"").expect("its tag");
    assert_eq!(
        answered(&data, "304 Not Modified", Vec::new()).0,
        JobState::Done
    );
    assert_eq!(std::fs::read(&held).expect("held"), map("2027-02-01"));
}

// Criterion 4: a download of the same day is used.
#[test]
fn of_two_maps_of_one_day_the_downloaded_one_is_used() {
    let data = Directory::new();
    let bundled = data.0.join("bundled.bin");
    let mut other = map("2027-02-01");
    let credit = other
        .windows(6)
        .position(|at| at == b"credit")
        .expect("a credit");
    other[credit] = b'C';
    std::fs::write(&bundled, map("2027-02-01")).expect("bundled");
    std::fs::write(data.0.join("world-map.bin"), other).expect("downloaded");
    let all = Area {
        south: -90.0,
        north: 90.0,
        west: -180.0,
        east: 180.0,
    };
    let used = crate::world_map(&data.0, Some(&bundled)).world_map(&all, 0);
    assert_eq!(used.expect("readable").expect("a map").credit, "Credit");
}

// Criterion 2
#[test]
fn a_file_is_over_its_limit_only_past_it() {
    let data = Directory::new();
    let path = data.0.join("world-map.bin");
    let limit = chart::world::MAX_WORLD_BYTES as u64;
    for (length, over) in [(limit, false), (limit + 1, true)] {
        std::fs::File::create(&path)
            .and_then(|file| file.set_len(length))
            .expect("a file");
        let why = crate::world::read_file(&path).expect_err("no map");
        assert_eq!(why.to_string().contains("over its limit"), over, "{why}");
    }
}

/// Runs a world map job against a server that publishes `said` beside `body`, with a map beside
/// the program: what the job came to, and what the server was asked for.
fn published(
    data: &Directory,
    bundled: Option<&std::path::Path>,
    body: Vec<u8>,
    said: Vec<u8>,
) -> (JobState, Option<String>, Vec<String>) {
    let (address, asked) = serve_published("world-map.bin", body, said);
    let mut queue = Queue::open(&data.0)
        .expect("a queue")
        .with_bundled(bundled.map(std::path::Path::to_owned));
    queue.from = Some(address);
    let mut policy = queue.policy().expect("a policy");
    policy.connection = ConnectionClass::Free;
    queue.set_policy(&policy).expect("set");
    let id = queue
        .add(&NewJob {
            request: JobRequest::WorldMap,
            priority: 0,
            not_before: None,
            every: None,
            regardless: false,
        })
        .expect("added");
    while queue.run_due(&|| true).expect("run").is_none() {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let jobs = queue.jobs().expect("jobs");
    let job = jobs.into_iter().find(|job| job.id == id).expect("listed");
    let asked = asked.lock().expect("lock").clone();
    (job.state, job.problem, asked)
}

// SPEC-0292, criteria 1 and 10
#[test]
fn a_map_already_held_or_beside_the_program_is_not_fetched() {
    let new = map("2027-02-01");
    let said = line(&new, "world-map.bin");
    for at in ["world-map.bin", "bundled.bin"] {
        let data = Directory::new();
        std::fs::write(data.0.join(at), &new).expect("held");
        let bundled = data.0.join("bundled.bin");
        let (state, _, asked) = published(&data, Some(&bundled), new.clone(), said.clone());
        assert_eq!(state, JobState::Done, "{at}");
        assert_eq!(asked, ["world-map.bin.sha256"], "{at}");
        assert_eq!(
            data.0.join("world-map.bin").exists(),
            at == "world-map.bin",
            "{at}"
        );
    }
}

// SPEC-0292, criteria 3 and 7
#[test]
fn a_map_not_held_or_damaged_is_fetched() {
    let new = map("2027-02-01");
    let said = line(&new, "world-map.bin");
    for held in [None, Some(map("2027-01-01")), Some(rotten("2027-02-01"))] {
        let data = Directory::new();
        let path = data.0.join("world-map.bin");
        if let Some(held) = held {
            std::fs::write(&path, held).expect("held");
        }
        std::fs::write(data.0.join("world-map.bin.tag"), "\"a\"").expect("its tag");
        // A damaged download is fetched again also when the bundled one is the published one.
        let bundled = data.0.join("bundled.bin");
        if std::fs::read(&path).is_ok_and(|held| held == rotten("2027-02-01")) {
            std::fs::write(&bundled, &new).expect("bundled");
        }
        let (state, _, asked) = published(&data, Some(&bundled), new.clone(), said.clone());
        assert_eq!(state, JobState::Done);
        assert_eq!(asked, ["world-map.bin.sha256", "world-map.bin"]);
        assert_eq!(std::fs::read(&path).expect("held"), new);
    }
}

// SPEC-0292, criteria 4 and 6
#[test]
fn a_map_without_the_published_hash_is_not_installed() {
    let (old, new) = (map("2027-01-01"), map("2027-02-01"));
    let cases = [
        line(&map("2027-03-01"), "world-map.bin"),
        b"<html>sign in</html>".to_vec(),
    ];
    for said in cases {
        let data = Directory::new();
        let path = data.0.join("world-map.bin");
        std::fs::write(&path, &old).expect("held");
        let (state, problem, _) = published(&data, None, new.clone(), said);
        assert_eq!(state, JobState::Waiting);
        assert!(problem.expect("why").contains("SHA-256"));
        assert_eq!(std::fs::read(&path).expect("held"), old);
    }
}

// SPEC-0292, criterion 9
#[test]
fn a_published_map_older_than_the_held_one_is_fetched_once() {
    let data = Directory::new();
    let (newer, older) = (map("2027-03-01"), map("2027-02-01"));
    std::fs::write(data.0.join("world-map.bin"), &newer).expect("held");
    let said = line(&older, "world-map.bin");
    let (state, _, asked) = published(&data, None, older.clone(), said.clone());
    assert_eq!(state, JobState::Done);
    assert_eq!(asked, ["world-map.bin.sha256", "world-map.bin"]);
    let (state, _, asked) = published(&data, None, older, said);
    assert_eq!(state, JobState::Done);
    assert_eq!(asked, ["world-map.bin.sha256"]);
    assert_eq!(
        std::fs::read(data.0.join("world-map.bin")).expect("held"),
        newer
    );
}

// SPEC-0292, criterion 1: of two copies, the one in use is compared.
#[test]
fn a_bundled_map_that_is_not_in_use_does_not_count() {
    let data = Directory::new();
    let (held, new) = (map("2027-01-01"), map("2027-02-01"));
    let bundled = data.0.join("bundled.bin");
    std::fs::write(data.0.join("world-map.bin"), &new).expect("held");
    std::fs::write(&bundled, &held).expect("bundled");
    let said = line(&held, "world-map.bin");
    let (_, _, asked) = published(&data, Some(&bundled), held, said);
    assert_eq!(asked, ["world-map.bin.sha256", "world-map.bin"]);
}
