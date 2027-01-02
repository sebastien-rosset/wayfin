//! SPEC-0103, criterion 14: the library commands of the headless binary.

#![allow(clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const FILE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<gpx version="1.1" creator="other" xmlns="http://www.topografix.com/GPX/1/1">
  <wpt lat="48.1" lon="-4.5"><name>Buoy</name></wpt>
  <rte><name>Home</name>
    <rtept lat="0" lon="0"/>
    <rtept lat="0" lon="1"><name>East</name></rtept>
  </rte>
  <trk><name>Yesterday</name></trk>
</gpx>"#;

fn directory(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("cli-library-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).expect("directory");
    path
}

fn run(data: &Path, arguments: &[&str]) -> (Output, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_engine"))
        .arg("--data-dir")
        .arg(data)
        .args(arguments)
        .stdin(Stdio::null())
        .output()
        .expect("the binary runs");
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    let (out, errors) = (text(&output.stdout), text(&output.stderr));
    (output, out, errors)
}

fn done(data: &Path, arguments: &[&str]) -> String {
    let (output, out, errors) = run(data, arguments);
    assert!(output.status.success(), "{arguments:?}: {errors}");
    out
}

fn failed(data: &Path, arguments: &[&str]) -> String {
    let (output, out, errors) = run(data, arguments);
    assert!(!output.status.success(), "{arguments:?}: {out}");
    errors
}

/// A data directory that has imported [`FILE`].
fn imported(name: &str) -> (PathBuf, String) {
    let data = directory(name);
    let file = data.join("in.gpx");
    std::fs::write(&file, FILE).expect("write");
    let out = done(&data, &["import", file.to_str().expect("UTF-8")]);
    (data, out)
}

/// The id that starts the one line of a list.
fn id(list: &str) -> String {
    list.split_whitespace().next().expect("an id").to_owned()
}

#[test]
fn an_import_says_what_it_did() {
    let (_, out) = imported("import");
    assert!(out.contains("added: 1 waypoint, 1 route"), "{out}");
    assert!(out.contains("left out: track 1: no point"), "{out}");
}

#[test]
fn the_lists_name_each_thing_with_its_id() {
    let (data, _) = imported("lists");
    let waypoints = done(&data, &["waypoints"]);
    assert_eq!(waypoints.lines().count(), 1, "{waypoints}");
    assert!(
        waypoints.contains("48.100000 -4.500000 deg") && waypoints.contains("Buoy"),
        "{waypoints}"
    );
    let routes = done(&data, &["routes"]);
    assert_eq!(routes.lines().count(), 1, "{routes}");
    // One degree of the equator, in metres as the tool prints every value.
    assert!(
        routes.contains("2 points 111319 m") && routes.contains("Home"),
        "{routes}"
    );
    assert_eq!(id(&routes).len(), 32);
}

#[test]
fn an_export_holds_all_or_what_is_chosen() {
    let (data, _) = imported("export");
    let all = done(&data, &["export"]);
    assert!(all.contains("Buoy") && all.contains("Home"), "{all}");
    let route = id(&done(&data, &["routes"]));
    let one = done(&data, &["export", &route]);
    assert!(!one.contains("Buoy") && one.contains("Home"), "{one}");
    // What is written is what is read.
    let other = directory("export-other");
    let file = other.join("out.gpx");
    std::fs::write(&file, &all).expect("write");
    done(&other, &["import", file.to_str().expect("UTF-8")]);
    assert_eq!(done(&other, &["export"]), all);
}

#[test]
fn delete_removes_one_thing() {
    let (data, _) = imported("delete");
    let waypoint = id(&done(&data, &["waypoints"]));
    done(&data, &["delete", &waypoint]);
    assert_eq!(done(&data, &["waypoints"]), "");
    assert_eq!(done(&data, &["routes"]).lines().count(), 1);
    let errors = failed(&data, &["delete", &waypoint]);
    assert!(errors.contains("nothing has the id"), "{errors}");
}

#[test]
fn what_cannot_be_done_ends_with_a_failure() {
    let data = directory("failures");
    let missing = data.join("missing.gpx");
    let missing = missing.to_str().expect("UTF-8");
    assert!(failed(&data, &["import", missing]).contains("missing.gpx"));
    let bad = data.join("bad.gpx");
    std::fs::write(&bad, "<gpx").expect("write");
    assert!(failed(&data, &["import", bad.to_str().expect("UTF-8")]).contains("bad.gpx"));
    assert!(failed(&data, &["export", "nonsense"]).contains("not an id"));
    assert!(failed(&data, &["delete", "nonsense"]).contains("not an id"));
    for arguments in [
        &["import"][..],
        &["delete"],
        &["waypoints", "more"],
        &["routes", "more"],
        &["import", "a", "b"],
        &["delete", "a", "b"],
    ] {
        assert!(failed(&data, arguments).contains("usage:"), "{arguments:?}");
    }
}

#[test]
fn a_name_cannot_write_to_the_terminal() {
    let data = directory("control");
    let file = data.join("in.gpx");
    let text = FILE.replace("Buoy", "Bu&#x9b;2J&#10;o&#x2028;&#x200f;&#x202e;y");
    std::fs::write(&file, text).expect("write");
    done(&data, &["import", file.to_str().expect("UTF-8")]);
    let waypoints = done(&data, &["waypoints"]);
    assert_eq!(waypoints.lines().count(), 1, "{waypoints:?}");
    assert!(
        !waypoints.contains(['\u{9b}', '\u{2028}', '\u{200f}', '\u{202e}']),
        "{waypoints:?}"
    );
}

#[test]
fn an_import_says_only_what_there_is_to_say() {
    let data = directory("report");
    let file = data.join("in.gpx");
    let with_more = FILE.replace("<name>Buoy</name>", "<name>Buoy</name><src>chart</src>");
    std::fs::write(&file, with_more).expect("write");
    let file = file.to_str().expect("UTF-8");
    let first = done(&data, &["import", file]);
    assert!(first.contains("not kept: 1 other element"), "{first}");
    assert!(!first.contains("there already"), "{first}");
    let second = done(&data, &["import", file]);
    assert!(second.contains("added: 0 waypoints, 0 routes"), "{second}");
    assert!(second.contains("there already: 2"), "{second}");

    let (_, plain) = imported("report-plain");
    assert!(!plain.contains("other element"), "{plain}");
    let bare = data.join("bare.gpx");
    std::fs::write(&bare, "<gpx><wpt lat=\"1\" lon=\"2\"/></gpx>").expect("write");
    let bare = done(&data, &["import", bare.to_str().expect("UTF-8")]);
    assert_eq!(bare, "added: 1 waypoint, 0 routes\n");
    let tracked = data.join("track.gpx");
    let text = "<gpx><trk><trkseg><trkpt lat=\"1\" lon=\"2\"/></trkseg></trk></gpx>";
    std::fs::write(&tracked, text).expect("write");
    let tracked = done(&data, &["import", tracked.to_str().expect("UTF-8")]);
    assert_eq!(tracked, "added: 0 waypoints, 0 routes, 1 track\n");
}

#[test]
fn a_file_over_the_limit_is_refused_for_its_size() {
    let data = directory("large");
    let file = data.join("large.gpx");
    let large = std::fs::File::create(&file).expect("create");
    large.set_len(100_000_001).expect("length");
    let errors = failed(&data, &["import", file.to_str().expect("UTF-8")]);
    assert!(errors.contains("larger than 100 MB"), "{errors}");
}

/// A data directory whose export is larger than a pipe holds.
fn much(name: &str) -> PathBuf {
    let data = directory(name);
    let points: String = (0..2000)
        .map(|n| format!("<wpt lat=\"1\" lon=\"2\"><name>{n}</name></wpt>"))
        .collect();
    let file = data.join("in.gpx");
    std::fs::write(&file, format!("<gpx>{points}</gpx>")).expect("write");
    done(&data, &["import", file.to_str().expect("UTF-8")]);
    data
}

fn export_to(data: &Path, out: Stdio) -> std::process::Child {
    Command::new(env!("CARGO_BIN_EXE_engine"))
        .arg("--data-dir")
        .arg(data)
        .arg("export")
        .stdin(Stdio::null())
        .stdout(out)
        .stderr(Stdio::piped())
        .spawn()
        .expect("the binary runs")
}

#[test]
fn an_output_that_nobody_reads_is_no_failure() {
    let data = much("closed");
    let mut child = export_to(&data, Stdio::piped());
    drop(child.stdout.take());
    let output = child.wait_with_output().expect("ends");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[cfg(target_os = "linux")]
#[test]
fn an_output_that_cannot_be_written_is_a_failure() {
    let data = much("full");
    let full = std::fs::File::options()
        .write(true)
        .open("/dev/full")
        .expect("opens");
    let output = export_to(&data, full.into())
        .wait_with_output()
        .expect("ends");
    assert!(!output.status.success());
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(errors.contains("could not be written"), "{errors}");
}

// SPEC-0371, criterion 8.
#[test]
fn a_track_is_thinned_from_the_command_line() {
    let data = directory("thin");
    let points: String = (0..21)
        .map(|n| {
            format!(
                r#"<trkpt lat="{:.4}" lon="-4.5"><time>2027-01-01T00:{n:02}:00Z</time></trkpt>"#,
                48.0 + 0.0001 * f64::from(n)
            )
        })
        .collect();
    let file = data.join("track.gpx");
    let gpx = format!(
        r#"<gpx version="1.1" creator="t" xmlns="http://www.topografix.com/GPX/1/1"><trk><name>T</name><trkseg>{points}</trkseg></trk></gpx>"#
    );
    std::fs::write(&file, gpx).expect("written");
    done(&data, &["import", file.to_str().expect("a path")]);
    let track = id(&done(&data, &["tracks"]));
    let out = done(&data, &["thin", &track, "--before", "2027-01-01T00:11:00Z"]);
    assert_eq!(out, "removed 9 points\n");
    let out = done(&data, &["thin", &track, "--every", "1200"]);
    assert_eq!(out, "removed 10 points\n");
    failed(&data, &["thin", &track, "--tolerance", "0"]);
    failed(&data, &["thin"]);
}

// SPEC-0373, criteria 1 and 6 to 8.
#[test]
fn a_route_goes_out_and_comes_in_as_rtz() {
    let (data, _) = imported("rtz");
    let route = id(&done(&data, &["routes"]));
    let out = done(&data, &["export", "--rtz", &route]);
    assert!(out.contains("http://www.cirm.org/RTZ/1/1"), "{out}");
    failed(&data, &["export", "--rtz"]);
    let waypoint = id(&done(&data, &["waypoints"]));
    failed(&data, &["export", "--rtz", &waypoint]);
    done(&data, &["delete", &route]);
    let file = data.join("route.rtz");
    std::fs::write(&file, &out).expect("written");
    done(&data, &["import", file.to_str().expect("a path")]);
    let routes = done(&data, &["routes"]);
    assert!(
        routes.contains("2 points") && routes.trim().ends_with("Home"),
        "{routes}"
    );
}
