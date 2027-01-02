//! SPEC-0285, criteria 3 to 8, and the jobs that are refused (criterion 9).

use std::collections::HashMap;
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex};

use engine_api::{
    Area, Category, ChartCell, ChartSigning, ChartValue, ConnectionClass, Installation, Job,
    JobChange, JobError, JobRead as _, JobRequest, JobState, NewJob, When,
};

use super::{due, held, mark};
use crate::jobs::Queue;

/// A data directory that goes with the test.
struct Directory(PathBuf);

impl Directory {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "selection-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, SeqCst)
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("a directory");
        Self(path)
    }

    /// The cells the stand-in compiler was given.
    fn compiled(&self) -> Vec<String> {
        let told = std::fs::read_to_string(self.0.join("compiled")).unwrap_or_default();
        told.lines().map(str::to_owned).collect()
    }
}

impl Drop for Directory {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// One cell of a degree square whose south-west corner is given.
fn cell(name: &str, south: f64, west: f64, size: u64) -> String {
    let (north, east) = (south + 1.0, west + 1.0);
    let ring: String = [
        (south, west),
        (north, west),
        (north, east),
        (south, east),
        (south, west),
    ]
    .iter()
    .map(|(lat, long)| format!("<vertex><lat>{lat}</lat><long>{long}</long></vertex>"))
    .collect();
    format!(
        "<cell><name>{name}</name><lname>{name}</lname><cscale>22000</cscale>\
         <status>Active</status><zipfile_size>{size}</zipfile_size><edtn>2</edtn><updn>1</updn>\
         <isdt>2026-08-04</isdt><cov><panel><type>E</type>{ring}</panel></cov></cell>"
    )
}

fn catalogue(cells: &[String]) -> Vec<u8> {
    format!(
        "<EncProductCatalog><Header><dt_valid>now</dt_valid></Header>{}</EncProductCatalog>",
        cells.concat()
    )
    .into_bytes()
}

/// A server that answers each path with its file, or 404, for as long as it is asked.
fn serve(files: Vec<(&str, Vec<u8>)>) -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    let address = format!("http://{}", listener.local_addr().expect("address"));
    let files: HashMap<String, Vec<u8>> = files
        .into_iter()
        .map(|(name, body)| (format!("/{name}"), body))
        .collect();
    let asked = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&asked);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { break };
            let mut request = [0; 4096];
            let read = stream.read(&mut request).unwrap_or(0);
            let text = String::from_utf8_lossy(&request[..read]);
            let path = text
                .split_whitespace()
                .nth(1)
                .unwrap_or_default()
                .to_owned();
            let (status, body) = files
                .get(&path)
                .map_or(("404 Not Found", &[][..]), |body| ("200 OK", body));
            seen.lock().expect("lock").push(path);
            let head = format!(
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(body);
        }
    });
    (address, asked)
}

/// A queue that fetches from a server and compiles with the stand-in.
fn queue(data: &Directory, from: &str) -> Queue {
    let mut queue = Queue::open(&data.0).expect("a queue");
    queue.from = Some(from.to_owned());
    let stand_in = if cfg!(windows) {
        "stand-in-cells.cmd"
    } else {
        "stand-in-cells.sh"
    };
    let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    queue.compiler = Some(tests.join(stand_in));
    let mut policy = queue.policy().expect("a policy");
    policy.connection = ConnectionClass::Free;
    queue.set_policy(&policy).expect("set");
    queue
}

fn job(request: JobRequest) -> NewJob<When> {
    NewJob {
        request,
        priority: 0,
        not_before: None,
        every: None,
        regardless: false,
    }
}

/// Runs what is due. Another test's child process holds an inherited runner lock for the moment
/// before it starts its program, and the run then does nothing: asked again until it runs.
fn ran(queue: &mut Queue) {
    while queue.run_due(&|| true).expect("run").is_none() {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

fn run(queue: &mut Queue, request: JobRequest) -> Job {
    let id = queue.add(&job(request)).expect("added");
    ran(queue);
    let jobs = queue.jobs().expect("jobs");
    jobs.into_iter().find(|job| job.id == id).expect("listed")
}

fn names(names: &[&str]) -> JobRequest {
    JobRequest::Charts(names.iter().map(|&name| name.to_owned()).collect())
}

const AROUND: Area = Area {
    south: 47.2,
    north: 47.8,
    west: -122.8,
    east: -122.2,
};

fn three() -> Vec<String> {
    vec![
        cell("US4NEAR", 47.0, -123.0, 10),
        cell("US5FAR", 30.0, -80.0, 20),
        cell("US5NEAR", 47.0, -123.0, 30),
    ]
}

fn installed(name: &str, edition: u32, update: u32) -> ChartCell {
    ChartCell {
        name: name.to_owned(),
        agency: 550,
        edition,
        update,
        issued: (2026, 8, 4),
        behind: None,
        usage: ChartValue::Given(5),
        scale: ChartValue::Given(22_000),
        vertical_datum: ChartValue::Given(21),
        sounding_datum: ChartValue::Given(12),
        signing: ChartSigning::NotSigned,
    }
}

// Criteria 3 and 10
#[test]
fn each_cell_says_whether_it_is_installed() {
    let mut read = chart::catalogue::read(&catalogue(&three())).expect("a catalogue");
    mark(
        &mut read,
        &[installed("US4NEAR", 2, 0), installed("US5NEAR", 2, 1)],
    );
    let states: Vec<_> = read.cells.iter().map(|cell| cell.installed).collect();
    assert_eq!(
        states,
        [
            Installation::Older,
            Installation::NotInstalled,
            Installation::Current
        ]
    );
    // Criterion 10: one of NOAA's that the catalogue no longer has is named, another agency's not.
    assert!(read.withdrawn.is_empty());
    let other = ChartCell {
        agency: 1,
        ..installed("XXOTHER", 1, 0)
    };
    mark(
        &mut read,
        &[
            installed("US5GONE", 3, 0),
            installed("US4NEAR", 2, 0),
            other,
            installed("US5NEAR", 2, 1),
        ],
    );
    assert_eq!(read.withdrawn, ["US5GONE"]);
    // Criterion 4: a current cell is not fetched.
    let fetched: Vec<_> = due(read.cells.iter().collect())
        .iter()
        .map(|cell| cell.name.clone())
        .collect();
    assert_eq!(fetched, ["US4NEAR", "US5FAR"]);
    let data = Directory::new();
    assert_eq!(held(&data.0), Ok(None));
}

// Criteria 4 and 7
#[test]
fn an_area_job_fetches_and_compiles_the_cells_that_meet_it() {
    let data = Directory::new();
    let (from, asked) = serve(vec![
        ("ENCProdCat.xml", catalogue(&three())),
        ("US4NEAR.zip", vec![1; 10]),
        ("US5NEAR.zip", vec![2; 30]),
    ]);
    let mut queue = queue(&data, &from);
    let job = run(&mut queue, JobRequest::ChartArea(AROUND));
    assert_eq!(job.state, JobState::Done, "{:?}", job.problem);
    assert_eq!((job.done, job.total), (2, 2));
    assert_eq!(data.compiled(), ["US4NEAR", "US5NEAR"]);
    assert_eq!(
        *asked.lock().expect("lock"),
        ["/ENCProdCat.xml", "/US4NEAR.zip", "/US5NEAR.zip"]
    );
    // The stand-in stores nothing, so both are still to fetch.
    assert_eq!(job.size, Some(40));
    assert_eq!(job.request, JobRequest::ChartArea(AROUND));
    assert!(!data.0.join("charts-incoming/US4NEAR.zip").exists());
}

// Criterion 5
#[test]
fn a_name_that_is_not_published_fails_after_the_others() {
    let data = Directory::new();
    let (from, _) = serve(vec![
        ("ENCProdCat.xml", catalogue(&three())),
        ("US5FAR.zip", vec![1; 20]),
    ]);
    let mut queue = queue(&data, &from);
    let job = run(&mut queue, names(&["US5FAR", "US5GONE"]));
    assert_eq!(job.state, JobState::Failed);
    assert!(job.problem.expect("why").contains("US5GONE"));
    assert_eq!(data.compiled(), ["US5FAR"]);
}

// Criteria 6 and 7
#[test]
fn cells_over_the_budget_are_not_fetched() {
    let data = Directory::new();
    let (from, asked) = serve(vec![(
        "ENCProdCat.xml",
        catalogue(&[cell("US5FAR", 30.0, -80.0, 13_000_000)]),
    )]);
    let mut queue = queue(&data, &from);
    let mut policy = queue.policy().expect("a policy");
    policy.connection = ConnectionClass::Metered;
    queue.set_policy(&policy).expect("set");
    queue.add(&job(names(&["US5FAR"]))).expect("added");
    assert!(queue.jobs().expect("jobs")[0].held.is_some(), "as charts");
    policy.metered.push(Category::Charts);
    policy.metered_budget = Some(12_000_000);
    queue.set_policy(&policy).expect("set");
    ran(&mut queue);
    let job = queue.jobs().expect("jobs").remove(0);
    assert_eq!(job.state, JobState::Waiting);
    assert!(job.problem.expect("why").contains("13 MB"));
    assert_eq!(*asked.lock().expect("lock"), ["/ENCProdCat.xml"]);
    // A job added to run regardless has no budget.
    let mut new = self::job(names(&["US5FAR"]));
    new.regardless = true;
    queue.add(&new).expect("added");
    ran(&mut queue);
    assert_eq!(asked.lock().expect("lock")[1..], ["/US5FAR.zip"]);
}

// Criterion 8
#[test]
fn a_refused_or_absent_cell_is_said_and_the_others_are_added() {
    let data = Directory::new();
    let cells = [
        cell("US5FAR", 30.0, -80.0, 20),
        cell("US5LOST", 30.0, -80.0, 20),
        cell("USBAD1", 30.0, -80.0, 20),
    ];
    let (from, _) = serve(vec![
        ("ENCProdCat.xml", catalogue(&cells)),
        ("US5FAR.zip", vec![1; 20]),
        ("USBAD1.zip", vec![1; 20]),
    ]);
    let mut queue = queue(&data, &from);
    let job = run(&mut queue, names(&["US5FAR", "US5LOST", "USBAD1"]));
    assert_eq!(job.state, JobState::Waiting);
    assert!(job.problem.expect("why").starts_with("US5LOST: "));
    assert_eq!(data.compiled(), ["US5FAR", "USBAD1"]);

    let data = Directory::new();
    let mut alone = self::queue(&data, "http://127.0.0.1:1");
    let job = run(&mut alone, names(&["US5FAR"]));
    assert_eq!(job.state, JobState::Waiting);
    assert!(job.problem.is_some());
}

// Criterion 7
#[test]
fn a_catalogue_job_is_kept_and_what_is_not_a_catalogue_is_not_held() {
    let data = Directory::new();
    let (from, _) = serve(vec![("ENCProdCat.xml", b"<html/>".to_vec())]);
    let mut queue = queue(&data, &from);
    let job = run(&mut queue, JobRequest::ChartCatalogue);
    assert_eq!(job.state, JobState::Waiting);
    assert!(job.problem.expect("why").contains("not a chart catalogue"));
    assert_eq!(held(&data.0), Ok(None));
    assert_eq!(job.request, JobRequest::ChartCatalogue);
}

// Criterion 9
#[test]
fn a_job_for_no_area_or_no_name_is_refused() {
    let data = Directory::new();
    let mut queue = Queue::open(&data.0).expect("a queue");
    let many: Vec<String> = (0..501).map(|n| format!("US{n}")).collect();
    for bad in [
        names(&[]),
        names(&["../up"]),
        names(&["us5near"]),
        JobRequest::Charts(many),
        JobRequest::ChartArea(Area {
            south: 48.0,
            ..AROUND
        }),
    ] {
        let added = queue.add(&self::job(bad));
        assert!(matches!(added, Err(JobError::BadRequest(_))), "{added:?}");
    }
    assert!(queue.jobs().expect("jobs").is_empty());
}

/// Makes the held catalogue two days old.
fn age(data: &Directory) {
    let file = std::fs::File::options()
        .write(true)
        .open(data.0.join("chart-catalogue.xml"))
        .expect("held");
    file.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000))
        .expect("aged");
}

// Criterion 8
#[test]
fn an_old_catalogue_is_kept_and_a_run_by_it_is_tried_again() {
    let data = Directory::new();
    std::fs::write(data.0.join("chart-catalogue.xml"), catalogue(&three())).expect("held");
    age(&data);
    let (from, _) = serve(vec![
        ("ENCProdCat.xml", b"<html>sign in</html>".to_vec()),
        ("US5FAR.zip", vec![1; 20]),
    ]);
    let mut queue = queue(&data, &from);
    let job = run(&mut queue, names(&["US5FAR"]));
    assert_eq!(data.compiled(), ["US5FAR"], "the old copy serves");
    assert_eq!(job.state, JobState::Waiting);
    assert!(job.problem.expect("why").contains("not a chart catalogue"));
    assert!(held(&data.0).expect("readable").is_some(), "kept");
}

// Criterion 7: progress is said at each mebibyte, and while nothing is there yet.
#[test]
fn progress_is_said_once_for_each_mebibyte() {
    let mut said = 0;
    {
        let mut told = super::throttled(|| {
            said += 1;
            false
        });
        let mib = 1 << 20;
        for (there, says) in [
            (0, true),
            (0, true),
            (1, true),
            (mib - 1, false),
            (mib, true),
            (mib + 1, false),
            (2 * mib, true),
        ] {
            // What is not said goes on; what is said answers as the caller does.
            assert_eq!(told(there, 0), !says, "{there}");
        }
    }
    assert_eq!(said, 5);
}

// Criterion 6
#[test]
fn a_chart_job_says_its_size_from_the_held_catalogue() {
    let data = Directory::new();
    let mut queue = Queue::open(&data.0).expect("a queue");
    queue.add(&job(JobRequest::ChartCatalogue)).expect("added");
    queue.add(&job(names(&["US5FAR"]))).expect("added");
    let sizes = |queue: &Queue| -> Vec<Option<u64>> {
        queue
            .jobs()
            .expect("jobs")
            .iter()
            .map(|job| job.size)
            .collect()
    };
    assert_eq!(sizes(&queue), [Some(super::CATALOGUE_BYTES), None]);
    std::fs::write(data.0.join("chart-catalogue.xml"), catalogue(&three())).expect("held");
    assert_eq!(sizes(&queue), [Some(super::CATALOGUE_BYTES), Some(20)]);
}

// Criteria 6 and 8: a budget of just the catalogue or just the cells is enough.
#[test]
fn a_budget_is_enough_when_what_is_asked_is_no_larger() {
    for (budget, fetched) in [
        (super::CATALOGUE_BYTES, true),
        (super::CATALOGUE_BYTES - 1, false),
    ] {
        let data = Directory::new();
        std::fs::write(data.0.join("chart-catalogue.xml"), catalogue(&three())).expect("held");
        age(&data);
        let cells = [cell("US5FAR", 30.0, -80.0, super::CATALOGUE_BYTES - 1)];
        let (from, asked) = serve(vec![
            ("ENCProdCat.xml", catalogue(&cells)),
            ("US5FAR.zip", vec![1; 20]),
        ]);
        let mut queue = queue(&data, &from);
        let mut policy = queue.policy().expect("a policy");
        policy.connection = ConnectionClass::Metered;
        policy.metered.push(Category::Charts);
        policy.metered_budget = Some(budget);
        queue.set_policy(&policy).expect("set");
        let job = run(&mut queue, names(&["US5FAR"]));
        let asked = asked.lock().expect("lock").clone();
        assert_eq!(data.compiled(), ["US5FAR"], "{:?}", job.problem);
        if fetched {
            assert_eq!(asked, ["/ENCProdCat.xml", "/US5FAR.zip"]);
            assert_eq!(job.state, JobState::Done);
        } else {
            assert_eq!(asked, ["/US5FAR.zip"]);
            assert!(job.problem.expect("why").contains("catalogue is over"));
        }
    }
}

// Criterion 8
#[test]
fn a_run_with_no_catalogue_says_why_none_came() {
    let data = Directory::new();
    let (from, _) = serve(Vec::new());
    let mut queue = queue(&data, &from);
    let job = run(&mut queue, names(&["US5FAR"]));
    assert_eq!(job.state, JobState::Waiting);
    assert!(job.problem.expect("why").contains("404"));
}

// Criterion 2
#[test]
fn the_catalogue_is_read_for_an_area_that_is_one() {
    use engine_api::{ChartQueryError, ChartRead as _};
    let data = Directory::new();
    std::fs::write(data.0.join("chart-catalogue.xml"), catalogue(&three())).expect("held");
    let charts = crate::charts::Charts::open(&data.0).expect("charts");
    let read = charts
        .catalogue(Some(&AROUND))
        .expect("read")
        .expect("held");
    assert_eq!(read.cells.len(), 2);
    let upside_down = Area {
        south: 48.0,
        ..AROUND
    };
    assert_eq!(
        charts.catalogue(Some(&upside_down)),
        Err(ChartQueryError::BadRequest)
    );
}

// SPEC-0269, criterion 10
#[cfg(unix)]
#[test]
fn a_compile_is_stopped_while_it_says_nothing() {
    let data = Directory::new();
    let (from, _) = serve(vec![
        ("ENCProdCat.xml", catalogue(&three())),
        ("US5FAR.zip", vec![1; 20]),
    ]);
    let mut queue = queue(&data, &from);
    queue.compiler = Some(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/stand-in-slow.sh"));
    queue.add(&job(names(&["US5FAR"]))).expect("added");
    let started = data.0.join("unpacking");
    let begun = std::time::Instant::now();
    while queue.run_due(&|| !started.exists()).expect("run").is_none() {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(started.exists(), "the compiler ran");
    assert!(begun.elapsed() < std::time::Duration::from_secs(30));
}
