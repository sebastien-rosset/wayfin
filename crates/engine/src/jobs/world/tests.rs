//! SPEC-0286, criteria 4 and 5.

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};

use engine_api::{
    Area, ConnectionClass, JobChange as _, JobRead as _, JobRequest, JobState, NewJob,
    WorldMapRead as _,
};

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
