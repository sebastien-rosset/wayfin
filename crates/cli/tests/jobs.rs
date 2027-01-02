//! SPEC-0263: the job commands of the headless binary.

#![allow(clippy::expect_used)]

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn run(data: &Path, arguments: &[&str]) -> (bool, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_engine"))
        .arg("--data-dir")
        .arg(data)
        .args(arguments)
        .stdin(Stdio::null())
        .output()
        .expect("the binary runs");
    let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&output.stderr));
    (output.status.success(), text)
}

fn done(data: &Path, arguments: &[&str]) -> String {
    let (success, text) = run(data, arguments);
    assert!(success, "{arguments:?}: {text}");
    text
}

// SPEC-0263, criteria 11 and 12
#[test]
fn jobs_are_added_listed_paused_resumed_and_cancelled() {
    let data = std::env::temp_dir().join(format!("cli-jobs-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    std::fs::create_dir_all(&data).expect("directory");
    let data: PathBuf = data;
    done(&data, &["connection", "free"]);
    let added = done(
        &data,
        &[
            "job",
            "add",
            "--every",
            "6",
            "--priority",
            "2",
            "forecast",
            "47",
            "-124",
            "49",
            "-122",
            "--model",
            "hrrr",
        ],
    );
    assert_eq!(added, "job 1 added\n");
    let listed = done(&data, &["jobs"]);
    assert_eq!(
        listed,
        "1 waiting, priority 2, every 6 h: hrrr forecast 47 -124 49 -122\n"
    );
    done(&data, &["job", "pause", "1"]);
    assert!(done(&data, &["jobs"]).starts_with("1 paused,"));
    assert_eq!(done(&data, &["job", "run"]), "0 jobs run\n");
    done(&data, &["job", "resume", "1"]);
    assert!(done(&data, &["jobs"]).starts_with("1 waiting,"));
    let newer = [
        "job",
        "add",
        "--replace",
        "1",
        "forecast",
        "47",
        "-124",
        "49",
        "-122",
        "--model",
        "gfs",
    ];
    assert_eq!(done(&data, &newer), "job 2 added\n");
    let listed = done(&data, &["jobs"]);
    assert_eq!(
        listed,
        "2 waiting, priority 0: gfs forecast 47 -124 49 -122\n"
    );
    done(&data, &["job", "cancel", "2"]);
    assert_eq!(done(&data, &["jobs"]), "");
    let (success, text) = run(&data, &["job", "cancel", "1"]);
    assert!(!success && text.contains("no job has the id 1"), "{text}");
    let (success, _) = run(&data, &["job", "add", "forecast", "47"]);
    assert!(!success);
    let _ = std::fs::remove_dir_all(&data);
}

// SPEC-0264, criterion 7
#[test]
fn the_policy_is_shown_and_changed() {
    let data = std::env::temp_dir().join(format!("cli-policy-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    std::fs::create_dir_all(&data).expect("directory");
    assert_eq!(
        done(&data, &["policy"]),
        "connection unmarked\n\
         free: charts, weather, currents, reference\n\
         metered: weather, currents, reference\n\
         expensive: nothing\n\
         budget: metered 50 MB, expensive 2 MB\n\
         situation ocean race off: pauses charts, reference\n"
    );
    done(
        &data,
        &["job", "add", "forecast", "47", "-124", "49", "-122"],
    );
    assert!(done(&data, &["jobs"]).contains("held by the unmarked connection"));
    done(&data, &["connection", "expensive"]);
    done(&data, &["allow", "expensive", "weather"]);
    done(&data, &["situation", "night", "pause", "weather,charts"]);
    done(&data, &["situation", "night", "on"]);
    assert!(done(&data, &["jobs"]).contains("held by the situation night"));
    let shown = done(&data, &["policy"]);
    assert!(shown.starts_with("connection expensive\n"), "{shown}");
    assert!(shown.contains("expensive: weather\n"), "{shown}");
    assert!(
        shown.contains("situation night on: pauses weather, charts\n"),
        "{shown}"
    );
    done(
        &data,
        &[
            "job",
            "add",
            "--regardless",
            "--replace",
            "1",
            "forecast",
            "47",
            "-124",
            "49",
            "-122",
        ],
    );
    assert!(!done(&data, &["jobs"]).contains("held"));
    for wrong in [
        ["connection", "cheap", ""],
        ["situation", "night", "maybe"],
        ["allow", "unmarked", "weather"],
    ] {
        let arguments: Vec<_> = wrong.into_iter().filter(|w| !w.is_empty()).collect();
        assert!(!run(&data, &arguments).0, "{arguments:?}");
    }
    let _ = std::fs::remove_dir_all(&data);
}

// SPEC-0266, criterion 5
#[test]
fn reference_updates_are_added_and_listed() {
    let data = std::env::temp_dir().join(format!("cli-reference-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    std::fs::create_dir_all(&data).expect("directory");
    done(&data, &["connection", "free"]);
    done(&data, &["job", "add", "timezones"]);
    done(&data, &["job", "add", "--every", "720", "magnetic"]);
    done(&data, &["job", "add", "magnetic", "--high"]);
    assert_eq!(
        done(&data, &["jobs"]),
        "1 waiting, priority 0: time zones\n\
         2 waiting, priority 0, every 720 h: magnetic model\n\
         3 waiting, priority 0: high resolution magnetic model\n"
    );
    assert!(!run(&data, &["job", "add", "timezones", "now"]).0);
    let _ = std::fs::remove_dir_all(&data);
}

// SPEC-0267, criterion 6
#[test]
fn a_passage_job_is_added_and_listed() {
    let data = std::env::temp_dir().join(format!("cli-passage-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    std::fs::create_dir_all(&data).expect("directory");
    done(&data, &["connection", "free"]);
    done(
        &data,
        &[
            "job", "add", "--every", "6", "passage", "gfs", "21.3", "-157.9", "6",
        ],
    );
    assert_eq!(
        done(&data, &["jobs"]),
        "1 waiting, priority 0, every 6 h: gfs passage to 21.3 -157.9 at 6.0 kn\n"
    );
    assert!(!run(&data, &["job", "add", "passage", "gfs", "21.3", "-157.9"]).0);
    let _ = std::fs::remove_dir_all(&data);
}

// SPEC-0267, criterion 6
#[test]
fn a_passage_takes_wind_or_waves() {
    let data = std::env::temp_dir().join(format!("cli-passage-flags-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    std::fs::create_dir_all(&data).expect("directory");
    let add = ["job", "add", "passage", "ifs", "21.3", "-157.9", "6"];
    for flags in [&["--wind"][..], &["--waves"], &["--wind", "--waves"]] {
        done(&data, &[&add[..], flags].concat());
    }
    assert!(!run(&data, &[&add[..], &["--rain"]].concat()).0);
    done(&data, &["situation", "ocean race", "on"]);
    done(&data, &["situation", "ocean race", "off"]);
    assert!(!done(&data, &["policy"]).contains("ocean race (on)"));
    let _ = std::fs::remove_dir_all(&data);
}

// SPEC-0269, criterion 5
#[test]
fn a_chart_set_job_is_added_and_listed() {
    let data = std::env::temp_dir().join(format!("cli-chart-set-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    std::fs::create_dir_all(&data).expect("directory");
    done(&data, &["connection", "free"]);
    done(&data, &["job", "add", "--every", "168", "chart-set", "WA"]);
    assert_eq!(
        done(&data, &["jobs"]),
        "1 waiting, priority 0, every 168 h: WA chart set\n"
    );
    assert!(!run(&data, &["job", "add", "chart-set", "wa"]).0);
    let _ = std::fs::remove_dir_all(&data);
}

// SPEC-0271, criterion 5
#[test]
fn a_tide_job_is_added_and_listed() {
    let data = std::env::temp_dir().join(format!("cli-tide-job-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    std::fs::create_dir_all(&data).expect("directory");
    done(&data, &["connection", "free"]);
    let add = ["job", "add", "tides", "47", "-123", "48", "-122"];
    done(&data, &add);
    done(&data, &[&add[..], &["--source", "openwaters"]].concat());
    assert_eq!(
        done(&data, &["jobs"]),
        "1 waiting, priority 0: automatic tides 47 -123 48 -122\n\
         2 waiting, priority 0: openwaters tides 47 -123 48 -122\n"
    );
    assert!(!run(&data, &["job", "add", "tides", "47", "-123"]).0);
    let _ = std::fs::remove_dir_all(&data);
}

// SPEC-0280, criterion 9
#[test]
fn a_passage_along_the_course_is_added_and_the_budget_changed() {
    let data = std::env::temp_dir().join(format!("cli-budget-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    std::fs::create_dir_all(&data).expect("directory");
    done(&data, &["job", "add", "passage", "gfs", "course", "6"]);
    assert_eq!(
        done(&data, &["jobs"]),
        "1 waiting, priority 0: gfs passage along the course at 6.0 kn, \
         held by the unmarked connection\n"
    );
    done(&data, &["budget", "metered", "0.5"]);
    done(&data, &["budget", "expensive", "none"]);
    assert!(
        done(&data, &["policy"]).contains("budget: metered 0.5 MB, expensive none\n"),
        "the budgets"
    );
    done(&data, &["connection", "metered"]);
    done(
        &data,
        &[
            "job",
            "add",
            "--replace",
            "1",
            "forecast",
            "0",
            "0",
            "10",
            "10",
        ],
    );
    assert_eq!(
        done(&data, &["jobs"]),
        "2 waiting, priority 0: gfs forecast 0 0 10 10, about 1.9 MB, \
         held by the budget\n"
    );
    for wrong in [
        ["budget", "free", "1"],
        ["budget", "metered", "-1"],
        ["budget", "metered", "much"],
    ] {
        assert!(!run(&data, &wrong).0, "{wrong:?}");
    }
    let _ = std::fs::remove_dir_all(&data);
}

/// SPEC-0281, criterion 8.
#[test]
fn a_current_job_is_added_and_listed() {
    let data = std::env::temp_dir().join(format!("cli-jobs-currents-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    std::fs::create_dir_all(&data).expect("directory");
    done(
        &data,
        &["job", "add", "currents", "37.7", "-122.6", "37.9", "-122.3"],
    );
    let list = done(&data, &["jobs"]);
    assert!(list.contains("currents 37.7 -122.6 37.9 -122.3"), "{list}");
}

// SPEC-0285, criteria 7 and 9
#[test]
fn chart_selection_jobs_are_added_and_listed() {
    let data = std::env::temp_dir().join(format!("cli-selection-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    std::fs::create_dir_all(&data).expect("directory");
    done(&data, &["connection", "free"]);
    done(&data, &["job", "add", "chart-catalogue"]);
    done(
        &data,
        &["job", "add", "chart-area", "47", "-123", "48", "-122"],
    );
    done(&data, &["job", "add", "charts", "US5SEALN", "US4WA14M"]);
    assert_eq!(
        done(&data, &["jobs"]),
        "1 waiting, priority 0: chart catalogue\n\
         2 waiting, priority 0: charts of 47 -123 48 -122\n\
         3 waiting, priority 0: charts US5SEALN US4WA14M\n"
    );
    assert!(!run(&data, &["job", "add", "charts"]).0);
    assert!(!run(&data, &["job", "add", "charts", "../x"]).0);
    assert!(
        !run(
            &data,
            &["job", "add", "chart-area", "48", "-123", "47", "-122"]
        )
        .0
    );
    assert!(!run(&data, &["catalogue", "47"]).0);
    assert!(!run(&data, &["catalogue"]).0, "no catalogue is held yet");
    let cells = "<EncProductCatalog><cell><name>US5SEALN</name><lname>Seattle</lname>\
        <cscale>12000</cscale><status>Active</status><zipfile_size>178960</zipfile_size>\
        <edtn>4</edtn><updn>2</updn><isdt>2026-08-04</isdt><cov><panel><type>E</type>\
        <vertex><lat>47.5</lat><long>-122.5</long></vertex>\
        <vertex><lat>47.7</lat><long>-122.5</long></vertex>\
        <vertex><lat>47.7</lat><long>-122.3</long></vertex></panel></cov></cell></EncProductCatalog>";
    std::fs::write(data.join("chart-catalogue.xml"), cells).expect("a catalogue");
    assert_eq!(
        done(&data, &["catalogue", "47", "-123", "48", "-122"]),
        "US5SEALN 1:12000 179 kB, edition 4.2 of 2026-08-04: Seattle\n"
    );
    assert_eq!(done(&data, &["catalogue", "10", "0", "11", "1"]), "");
    let _ = std::fs::remove_dir_all(&data);
}

/// A world map with one name and no tiles.
fn named_map() -> Vec<u8> {
    let mut out = b"WORLDMAP1\n".to_vec();
    for text in ["2027-01-01", "credit"] {
        out.extend(u16::try_from(text.len()).expect("short").to_le_bytes());
        out.extend(text.as_bytes());
    }
    out.push(3);
    for (side, rank) in [(90_u16, 1_u8), (30, 5), (5, 99)] {
        out.extend(side.to_le_bytes());
        out.push(rank);
    }
    // A zlib stream of one stored block.
    let name = b"0\t-122.3000\t47.6000\tSeattle\n";
    let length = u16::try_from(name.len()).expect("short");
    let mut packed = vec![0x78, 0x01, 0x01];
    packed.extend(length.to_le_bytes());
    packed.extend((!length).to_le_bytes());
    packed.extend(name);
    let (mut low, mut high) = (1_u32, 0_u32);
    for &byte in name {
        low = (low + u32::from(byte)) % 65521;
        high = (high + low) % 65521;
    }
    packed.extend((high << 16 | low).to_be_bytes());
    out.extend(u32::try_from(packed.len()).expect("short").to_le_bytes());
    out.extend(0_u32.to_le_bytes());
    out.extend(packed);
    out
}

// SPEC-0286, criterion 6
#[test]
fn the_world_map_is_read_and_its_job_added() {
    let data = std::env::temp_dir().join(format!("cli-world-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    std::fs::create_dir_all(&data).expect("directory");
    assert!(
        !run(&data, &["world-map", "0", "0", "1", "1"]).0,
        "none yet"
    );
    assert!(!run(&data, &["world-map", "0", "0", "1"]).0);
    std::fs::write(data.join("world-map.bin"), named_map()).expect("a map");
    assert_eq!(
        done(&data, &["world-map", "47", "-123", "48", "-122"]),
        "made 2027-01-01, level 0: 0 land rings, 0 lake rings, 1 names\n\
         credit\n47.6000 -122.3000 Seattle\n"
    );
    done(&data, &["connection", "free"]);
    done(&data, &["job", "add", "--every", "720", "world-map"]);
    assert_eq!(
        done(&data, &["jobs"]),
        "1 waiting, priority 0, every 720 h: world map\n"
    );
    let _ = std::fs::remove_dir_all(&data);
}

// SPEC-0344, criterion 5
#[test]
fn a_job_is_added_with_a_start_and_keeps_its_local_time() {
    let data = std::env::temp_dir().join(format!("cli-job-at-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    std::fs::create_dir_all(&data).expect("directory");
    done(&data, &["connection", "free"]);
    let at = "2099-03-13T06:00[America/Los_Angeles]";
    done(
        &data,
        &["job", "add", "--at", at, "--every", "24", "timezones"],
    );
    assert_eq!(
        done(&data, &["jobs"]),
        "1 waiting, priority 0, every 24 h at 06:00 America/Los_Angeles: time zones\n"
    );
    assert!(!run(&data, &["job", "add", "--at", "06:00", "timezones"]).0);
    let _ = std::fs::remove_dir_all(&data);
}

// SPEC-0343, criterion 7
#[test]
fn an_allowance_is_set_and_listed() {
    let data = std::env::temp_dir().join(format!("cli-allowance-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    std::fs::create_dir_all(&data).expect("directory");
    done(&data, &["connection", "metered"]);
    assert!(!done(&data, &["policy"]).contains("allowance"));
    done(&data, &["allowance", "metered", "day", "50"]);
    done(&data, &["allowance", "metered", "month", "500"]);
    let said = done(&data, &["policy"]);
    assert!(
        said.contains("allowance: metered 50 MB a day (0 MB used), 500 MB a month (0 MB used)\n"),
        "{said}"
    );
    done(&data, &["allowance", "metered", "day", "none"]);
    assert!(done(&data, &["policy"]).contains("allowance: metered 500 MB a month (0 MB used)\n"));
    assert!(!run(&data, &["allowance", "free", "day", "1"]).0);
    let _ = std::fs::remove_dir_all(&data);
}
