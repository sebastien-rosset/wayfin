//! The headless engine: the connections named on the command line, and their live values printed
//! (SPEC-0051).

#![allow(clippy::print_stdout, clippy::print_stderr)]

use std::process::ExitCode;
use std::time::{Duration, Instant};

use engine::inputs::{Inputs, settings};
use ingest::mapping::ROWS;
use navcore::store::{Freshness, Key, Monotonic, Snapshot, Value};
use transport::State;

/// How often the values are printed.
const PRINT_EVERY: Duration = Duration::from_secs(1);

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    if arguments.is_empty() {
        eprintln!("usage: engine name=kind:address ...");
        return ExitCode::FAILURE;
    }
    let connections = match settings::parse(&arguments) {
        Ok(connections) => connections,
        Err(error) => {
            eprintln!("{}", error.0);
            return ExitCode::FAILURE;
        }
    };
    let mut inputs = match Inputs::start(&connections) {
        Ok(inputs) => inputs,
        Err(error) => {
            eprintln!("{}", error.0);
            return ExitCode::FAILURE;
        }
    };
    let mut paths: Vec<&str> = ROWS.iter().map(|row| row.path).collect();
    paths.sort_unstable();
    paths.dedup();

    let mut states: Vec<Option<State>> = vec![None; inputs.names().len()];
    let mut printed = Instant::now();
    while !inputs.is_finished() {
        inputs.run_once();
        report_states(&inputs, &mut states);
        if printed.elapsed() >= PRINT_EVERY {
            print_values(&inputs.pipeline().cell().load(), inputs.now(), &paths);
            printed = Instant::now();
        }
    }
    print_values(&inputs.pipeline().cell().load(), inputs.now(), &paths);
    ExitCode::SUCCESS
}

/// Says on the error output when a connection goes down and why.
fn report_states(inputs: &Inputs, states: &mut [Option<State>]) {
    let statuses = inputs.pipeline().statuses();
    for ((name, status), last) in inputs.names().iter().zip(statuses).zip(states) {
        if status.state != *last {
            if let Some(State::Disconnected(reason)) = status.state {
                eprintln!("{name}: disconnected: {reason:?}");
            }
            *last = status.state;
        }
    }
}

/// One line for each path that has a value: the selected one, or else the newest, marked stale if it
/// is.
fn print_values(snapshot: &Snapshot, now: Monotonic, paths: &[&str]) {
    for &path in paths {
        let Ok(key) = Key::own(path) else {
            continue;
        };
        let sources = snapshot.sources(&key, now);
        let reading = sources
            .iter()
            .find(|s| s.selected)
            .and_then(|s| s.reading.as_ref())
            .or_else(|| {
                sources
                    .iter()
                    .filter_map(|s| s.reading.as_ref())
                    .max_by_key(|r| r.received)
            });
        let Some(reading) = reading else {
            continue;
        };
        let value = match reading.value {
            Value::Number(number) => format!("{number:.4} {}", unit(path)),
            Value::Position(position) => format!(
                "{:.6} {:.6} deg",
                position.latitude_degrees(),
                position.longitude_degrees()
            ),
        };
        let stale = match reading.freshness {
            Freshness::Fresh => "",
            Freshness::Stale => " stale",
        };
        println!(
            "{path} {value} from {} age {:.1} s{stale}",
            reading.source.as_str(),
            reading.age.as_secs_f64()
        );
    }
}

/// The SI unit of a path of the mapping; empty for a count or a ratio without one.
fn unit(path: &str) -> &'static str {
    let name = path.rsplit('.').next().unwrap_or_default();
    match path {
        _ if path.starts_with("environment.depth.") => "m",
        "navigation.log" | "navigation.trip.log" => "m",
        "navigation.gnss.antennaAltitude" | "navigation.gnss.geoidalSeparation" => "m",
        "navigation.gnss.differentialAge" => "s",
        "navigation.rateOfTurn" => "rad/s",
        "environment.outside.pressure" => "Pa",
        "navigation.magneticDeviation" | "navigation.magneticVariation" => "rad",
        "steering.rudderAngle" => "rad",
        _ if name.ends_with("emperature") => "K",
        _ if name.starts_with("speed") => "m/s",
        _ if name.starts_with("heading") || name.starts_with("courseOverGround") => "rad",
        _ if name.starts_with("angle") || name.starts_with("direction") => "rad",
        _ => "",
    }
}
