//! The headless engine: the connections named on the command line, and their live values printed
//! (SPEC-0051).

use std::io::{self, Write};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use engine::inputs::{Inputs, settings};
use ingest::mapping::ROWS;
use navcore::store::{Freshness, Key, Monotonic, Snapshot, SourceHealth, Value};
use transport::State;

/// How often the values are printed.
const PRINT_EVERY: Duration = Duration::from_secs(1);

fn main() -> ExitCode {
    let arguments: Result<Vec<String>, _> = std::env::args_os()
        .skip(1)
        .map(|argument| argument.into_string())
        .collect();
    let arguments = match arguments {
        Ok(arguments) if !arguments.is_empty() => arguments,
        Ok(_) => return fail("usage: engine name=kind:address ..."),
        Err(bad) => return fail(&format!("not text: {}", bad.to_string_lossy())),
    };
    let connections = match settings::parse(&arguments) {
        Ok(connections) => connections,
        Err(error) => return fail(&error.0),
    };
    let mut inputs = match Inputs::start(&connections) {
        Ok(inputs) => inputs,
        Err(error) => return fail(&error.0),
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
            // Nobody reads the output any more: there is nothing left to do.
            if print_values(&inputs.pipeline().cell().load(), inputs.now(), &paths).is_err() {
                return ExitCode::SUCCESS;
            }
            printed = Instant::now();
        }
    }
    // A closed output at the very end is no failure either.
    let _ = print_values(&inputs.pipeline().cell().load(), inputs.now(), &paths);
    ExitCode::SUCCESS
}

/// Says why on the error output.
fn fail(why: &str) -> ExitCode {
    say(why);
    ExitCode::FAILURE
}

/// One line on the error output; there is nowhere to report that it is closed.
fn say(text: &str) {
    let _ = writeln!(io::stderr(), "{text}");
}

/// Says on the error output when a connection goes down and why.
fn report_states(inputs: &Inputs, states: &mut [Option<State>]) {
    let statuses = inputs.pipeline().statuses();
    for ((name, status), last) in inputs.names().iter().zip(statuses).zip(states) {
        if status.state != *last {
            if let Some(State::Disconnected(reason)) = status.state {
                say(&format!("{name}: disconnected: {reason:?}"));
            }
            *last = status.state;
        }
    }
}

/// One line for each path that has a value: the selected one, or else the newest, marked as not live.
fn print_values(snapshot: &Snapshot, now: Monotonic, paths: &[&str]) -> io::Result<()> {
    let mut out = io::stdout().lock();
    for &path in paths {
        let Ok(key) = Key::own(path) else {
            continue;
        };
        let sources = snapshot.sources(&key, now);
        let found = sources
            .iter()
            .filter(|s| s.selected)
            .chain(
                sources
                    .iter()
                    .max_by_key(|s| s.reading.as_ref().map(|r| r.received)),
            )
            .find_map(|s| Some((s, s.reading.as_ref()?)));
        let Some((source, reading)) = found else {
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
        // Live only if the store selected it and it is still fresh.
        let mark = match (source.health, reading.freshness) {
            (SourceHealth::NoValidData, _) => " no valid data",
            (_, Freshness::Fresh) if source.selected => "",
            _ => " stale",
        };
        writeln!(
            out,
            "{path} {value} from {} age {:.1} s{mark}",
            reading.source.as_str(),
            reading.age.as_secs_f64()
        )?;
    }
    out.flush()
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
