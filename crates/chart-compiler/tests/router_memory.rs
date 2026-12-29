//! SPEC-0199, criterion 18: what a long route on the NOAA cells takes of memory. It is alone in
//! its file, so that nothing else runs in the process that is measured.

// The peak is printed for the nightly run, which is where it is read.
#![allow(clippy::unwrap_used, clippy::panic, clippy::print_stdout)]

use route::router::Solved;

mod routes;
use routes::{compiled, solved, standard};

/// The number after `key` on its line, the first that has it.
fn number(text: &str, key: &str) -> f64 {
    text.lines()
        .find_map(|line| line.strip_prefix(key))
        .and_then(|rest| rest.split_whitespace().find_map(|word| word.parse().ok()))
        .unwrap()
}

#[test]
#[ignore = "compiles the NOAA cells of Washington; run in release"]
fn a_long_route_stays_within_the_memory_budget() {
    let (_dir, store) = compiled("enc-wa");
    // Writing 5 there starts the peak again from what is held now.
    std::fs::write("/proc/self/clear_refs", "5").unwrap();
    let found = solved(&store, ((47.690, -122.430), (48.160, -122.740)), standard());
    assert!(matches!(found, Solved::Route { .. }), "{found:?}");
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    let peak = number(&status, "VmHWM:") / 1024.0;
    let budget = number(
        include_str!("../../../goals/budgets.toml"),
        "resident_mb_max =",
    );
    println!("peak {peak:.0} MB of {budget} MB");
    assert!(peak < budget, "{peak:.0} MB");
}
