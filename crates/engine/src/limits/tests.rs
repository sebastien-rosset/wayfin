//! Tests for SPEC-0110, criteria 7 and 10.

use super::*;

fn reading(files: &[(&str, &str)]) -> Reading {
    files
        .iter()
        .map(|(name, text)| ((*name).to_owned(), Ok((*text).to_owned())))
        .collect()
}

const GOOD: &str = "schema = 1\npath = \"environment.depth.belowKeel\"\nbelow = 3\n";

#[test]
fn a_limit_with_its_defaults() {
    let limit = read("shallow", GOOD).expect("good");
    assert_eq!(limit.bound, Bound::Below(3.0));
    assert_eq!(limit.priority, Priority::Alarm);
    assert_eq!(limit.delay, Duration::from_secs(5));
    assert_eq!((limit.margin, limit.magnitude), (0.3, false));
}

// Criterion 7.
#[test]
fn what_is_wrong_is_named() {
    for bad in [
        "schema = 1\npath = \"a.b\"\n",
        "schema = 1\npath = \"a.b\"\nbelow = 1\nabove = 2\n",
        "schema = 1\npath = \"a b\"\nbelow = 1\n",
        "schema = 1\npath = \"a.b\"\nbelow = nan\n",
        "schema = 1\npath = \"a.b\"\nabove = inf\n",
        "schema = 1\npath = \"a.b\"\nabove = 1\ndelay = 601\n",
    ] {
        let mut files = Files::default();
        let update = files.update(reading(&[("x", bad)]));
        assert_eq!(update.limits, [], "{bad}");
        assert!(update.problems[0].starts_with("limits/x.toml: "), "{bad}");
        assert_eq!(update.unread, ["x"], "{bad}");
    }
}

#[test]
fn a_document_that_can_no_longer_be_read_leaves_the_limit_running() {
    let mut files = Files::default();
    files.update(reading(&[("x", GOOD)]));
    let broken = reading(&[("x", "not toml [")]);
    files.update(broken.clone());
    let update = files.update(broken);
    assert_eq!(update.limits.len(), 1);
    assert_eq!(update.unread, [] as [&str; 0]);
    assert!(update.problems.len() <= 1);
}

// Criterion 10.
#[test]
fn the_first_64_by_name_run() {
    let names: Vec<String> = (0..65).map(|n| format!("l{n:02}")).collect();
    let files: Vec<(&str, &str)> = names.iter().map(|n| (n.as_str(), GOOD)).collect();
    let update = Files::default().update(reading(&files));
    assert_eq!(update.limits.len(), 64);
    assert!(update.problems[0].contains("l64"));
}

#[test]
fn a_limit_with_what_is_not_the_default() {
    for (word, priority) in [
        ("warning", Priority::Warning),
        ("caution", Priority::Caution),
    ] {
        let text = format!("schema = 1\npath = \"a.b\"\nabove = 9\npriority = \"{word}\"\n");
        let limit = read("hot", &text).expect("good");
        assert_eq!((limit.bound, limit.priority), (Bound::Above(9.0), priority));
    }
}

// Criterion 19.
#[test]
fn a_rate_and_a_sector_are_read() {
    let text = "schema = 1\npath = \"environment.outside.pressure\"\nfalls = 300\nover = 10800\n";
    let limit = read("glass", text).expect("good");
    let over = Duration::from_secs(10_800);
    assert_eq!(limit.bound, Bound::Falls { by: 300.0, over });
    let text = "schema = 1\npath = \"a.b\"\nrises = 2\nover = 60\n";
    let over = Duration::from_secs(60);
    assert_eq!(
        read("x", text).expect("good").bound,
        Bound::Rises { by: 2.0, over }
    );
    let text = "schema = 1\npath = \"a.b\"\nfrom = 6.1\nto = 0.3\n";
    assert_eq!(
        read("x", text).expect("good").bound,
        Bound::Outside { from: 6.1, to: 0.3 }
    );
}

// Criterion 19.
#[test]
fn a_rate_or_a_sector_that_cannot_be_watched_is_named() {
    for bad in [
        "falls = 300\n",
        "over = 60\nbelow = 1\n",
        "falls = 0\nover = 60\n",
        "falls = 1\nover = 59\n",
        "falls = 1\nover = 21601\n",
        "falls = 1\nrises = 1\nover = 60\n",
        "falls = 1\nover = 60\nmargin = 2\n",
        "falls = 1\nover = 60\nmagnitude = true\n",
        "from = 1\n",
        "to = 1\n",
        "from = 1\nto = 1\n",
        "from = 1\nto = 1.5\nmargin = 0.3\n",
        "from = 1\nto = 2\nabove = 1\n",
        "from = 1\nto = 7\n",
        "from = 1\nto = 2\nmagnitude = true\n",
    ] {
        let text = format!("schema = 1\npath = \"a.b\"\n{bad}");
        assert!(read("x", &text).is_err(), "{bad}");
    }
}

// SPEC-0110, criterion 17: the margin may be all of the fall.
#[test]
fn a_margin_as_large_as_the_fall_is_read() {
    let text = "schema = 1\npath = \"a.b\"\nfalls = 1\nover = 60\nmargin = 1\n";
    assert!(read("a", text).is_ok(), "{:?}", read("a", text));
}

// SPEC-0110, criterion 20.
#[test]
fn a_limit_without_a_margin_has_one_for_its_value() {
    let near = |fields: &str, want: f64| {
        let got = read("x", &format!("schema = 1\n{fields}"))
            .unwrap_or_else(|wrong| panic!("{fields}: {wrong:?}"))
            .margin;
        assert!((got - want).abs() < 1e-9, "{fields}: {got}");
    };
    near("path = \"environment.depth.belowKeel\"\nbelow = 3.7\n", 0.3);
    near(
        "path = \"environment.wind.speedApparent\"\nabove = 12\n",
        2.0 * 1852.0 / 3600.0,
    );
    near(
        "path = \"electrical.batteries.house.voltage\"\nbelow = 12\n",
        0.6,
    );
    near("path = \"a.b\"\nbelow = -20\n", 1.0);
    near(
        "path = \"environment.wind.angleApparent\"\nbelow = 0.5\n",
        5f64.to_radians(),
    );
    near(
        "path = \"navigation.headingTrue\"\nfrom = 1\nto = 2\n",
        5f64.to_radians(),
    );
    // At most a quarter of the arc, so that a value can be back inside by it.
    near(
        "path = \"navigation.headingTrue\"\nfrom = 1\nto = 1.1\n",
        0.025,
    );
    // Not a share of a number that is counted from far below it.
    near(
        "path = \"environment.outside.temperature\"\nbelow = 275\n",
        2.0,
    );
    near(
        "path = \"propulsion.main.coolantTemperature\"\nabove = 363\n",
        2.0,
    );
    near(
        "path = \"environment.outside.pressure\"\nbelow = 100000\n",
        100.0,
    );
    near("path = \"a.b\"\nfalls = 400\nover = 60\n", 20.0);
    near(
        "path = \"navigation.courseRhumbline.crossTrackError\"\nabove = 100\n",
        5.0,
    );
    near(
        "path = \"environment.depth.belowKeel\"\nbelow = 3\nmargin = 0\n",
        0.0,
    );
}
