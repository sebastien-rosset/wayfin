//! The headless engine: the connections named on the command line, and their live values printed
//! (SPEC-0051).

use std::io::{self, Write};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use engine::config::{self, Arguments};
use engine::inputs::{Inputs, settings};
use engine::report::{write_received_course, write_targets, write_values_with};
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
        Ok(_) => {
            return fail(
                "usage: engine [--data-dir PATH] [--set key=value] name=kind[+format][+late=seconds]:address ... [xdr:name:type:transducer=path ...]",
            );
        }
        Err(bad) => return fail(&format!("not text: {}", bad.to_string_lossy())),
    };
    let Ok(registry) = config::registry() else {
        return fail("the settings of the app are badly defined");
    };
    let (arguments, saved): (Vec<String>, _) = match config::split(&arguments).and_then(|split| {
        let settings = config::load(&registry, &split)?;
        let Arguments { rest, .. } = split;
        Ok((rest, settings))
    }) {
        Ok(found) => found,
        Err(error) => return fail(&error),
    };
    for problem in &saved.problems {
        say(problem);
    }
    let connections = match settings::parse(&arguments) {
        Ok(connections) => connections,
        Err(error) => return fail(&error.0),
    };
    let mut inputs = match Inputs::start(&connections) {
        Ok(inputs) => inputs,
        Err(error) => return fail(&error.0),
    };
    inputs.set_own_mmsi(
        saved
            .text(navcore::settings::OWN_MMSI)
            .and_then(navcore::settings::mmsi),
    );
    let mut states: Vec<Option<State>> = vec![None; inputs.names().len()];
    let mut long_said = vec![false; inputs.names().len()];
    let mut printed = Instant::now();
    while !inputs.is_finished() {
        inputs.run_once();
        report_states(&inputs, &mut states);
        report_long_sentences(&inputs, &mut long_said);
        if printed.elapsed() >= PRINT_EVERY {
            // Nobody reads the output any more: there is nothing left to do.
            if print(&inputs).is_err() {
                return ExitCode::SUCCESS;
            }
            printed = Instant::now();
        }
    }
    // A closed output at the very end is no failure either.
    let _ = print(&inputs);
    ExitCode::SUCCESS
}

/// The values, the received course and the AIS targets as they are now.
fn print(inputs: &Inputs) -> io::Result<()> {
    let snapshot = inputs.pipeline().cell().load();
    let mut out = io::stdout().lock();
    write_values_with(&mut out, &snapshot, inputs.now(), inputs.assigned_paths())?;
    write_received_course(&mut out, &snapshot, inputs.now())?;
    write_targets(&mut out, &snapshot, inputs.now())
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

/// Says once for each connection that its sender breaks the standard's length (SPEC-0029).
fn report_long_sentences(inputs: &Inputs, said: &mut [bool]) {
    for (index, (name, said)) in inputs.names().iter().zip(said).enumerate() {
        if !*said && inputs.over_standard(index) > 0 {
            say(&format!("{name}: sends sentences longer than the standard"));
            *said = true;
        }
    }
}
