//! The headless engine as a command-line tool: the connections saved in the data directory, and their
//! live values printed (SPEC-0051, SPEC-0077). A client of the engine like any other (SPEC-0086).

mod catalogue;
mod chart;
mod describe;
mod forecast;
mod job;
mod library;
mod mail;
mod report;
mod sun;
mod tide;
mod time;
mod typed;
mod values;
mod variation;
mod world;

use std::ffi::OsString;
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use engine_api::{Engine, Event, ReplayControl};

use library::Command;
use report::{
    transition_words, write_alerts, write_anchor, write_course, write_date, write_received_course,
    write_targets, write_values,
};

/// How often the values are printed.
const PRINT_EVERY: Duration = Duration::from_secs(1);

/// How often the engine is looked at.
const LOOK_EVERY: Duration = Duration::from_millis(50);

const USAGE: &str = "usage: engine [--data-dir PATH] [--interactive | COMMAND]
commands: waypoints | routes | tracks | import FILE | delete ID
          thin ID [--tolerance M] [--every S] [--before TIME]  (drops points; no undo)
          export [--deltas | --vtk | --rtz] [--from TIME] [--to TIME] [ID...]
          values [--from TIME] [--to TIME] [PATH...]
          variation LAT LON [TIME]
          TIME is now, 2027-06-01T21:00Z, or a local date and time with an offset or a zone:
          2027-06-01T14:00-07:00, ...T14:00[America/Los_Angeles], ...T14:00[@47.6,-122.3],
          ...T14:00[display]; --from, --to and variation also take a date alone, in UTC
          time [LAT LON] | timezones status | timezones update
          sun LAT LON [TIME] [--hours N]  (sunrise, sunset and the three twilights)
          magnetic status | magnetic update [high]
          forecasts | forecast import FILE | forecast delete ID
          forecast at LAT LON [TIME]
          forecast download SOUTH WEST NORTH EAST [--wind] [--waves] [--hours N] [--step H]
          [--model gfs|ifs|aifs|arome|hrrr|icon-eu]
          forecast request SOUTH WEST NORTH EAST [--wind] [--waves] [--hours N] [--step H]
          [--spacing D] [--model gfs|ifs]  (the email to send to Saildocs for a forecast)
          forecast currents SOUTH WEST NORTH EAST  (NOAA's current forecasts there)
          tide download SOUTH WEST NORTH EAST [--source noaa|openwaters]  (stations there)
          tide import FILE [SOUTH WEST NORTH EAST]  (an Open Waters database file)
          tide stations [SOUTH WEST NORTH EAST] | tide at ID [TIME] [--hours N] [--step MINUTES]
          tide events ID [TIME] [--hours N]  (high and low water, slack and maximum stream)
          jobs | job add [--every HOURS] [--priority N] [--replace ID] [--regardless] forecast ... (as forecast download)
          job add [...] chart-set all|STATE|cgdN
          catalogue [SOUTH WEST NORTH EAST]  (NOAA's charts, once the catalogue is held)
          world-map SOUTH WEST NORTH EAST [--level 0|1|2] | job add [...] world-map
          job add [...] chart-catalogue | chart-area SOUTH WEST NORTH EAST | charts NAME...
          job add [...] timezones | job add [...] magnetic [--high]
          job add [...] passage gfs|ifs|aifs (LATITUDE LONGITUDE|course) KNOTS [--wind] [--waves]
          job add [...] currents SOUTH WEST NORTH EAST
          job add [...] tides SOUTH WEST NORTH EAST [--source noaa|openwaters]
          job add [...] email SOUTH WEST NORTH EAST ... (as forecast request; by Saildocs)
          job pause ID | job resume ID | job cancel ID | job run  (run the due jobs, then end)
          job sent ID | job reply ID FILE  (for an email job sent and answered by hand)
          mail | mail test | mail remove
          mail set ADDRESS --smtp HOST:PORT[:tls|starttls|plain] --imap|--pop3 HOST:PORT[:...]
          [--user NAME] [--delete-collected] [--check MINUTES] [--give-up HOURS]
          (the password is the first line of the input)
          policy | connection unmarked|free|metered|expensive | allow CLASS CATEGORIES | budget metered|expensive MEGABYTES|none
          situation NAME on|off | situation NAME pause CATEGORIES  (charts,weather,currents,reference)
          replay FILE [--speed N]  (a recorded log beside the boat; nothing is saved, and only
          watches are sent to, marked as replayed, when the boat sends to them)
          describe [KIND [NAME]] | describe find WORD
          chart draw CELL CATALOGUE OUT.png [--area SOUTH WEST NORTH EAST] [--width N]
          [--palette day|dusk|night] [--safety-contour M] [--four-shades]
          [--shallow-contour M] [--deep-contour M] [--hide LAYER,LAYER] [--show LAYER,LAYER]
          [--category base|standard|all] [--boundaries plain|symbolized] [--symbols paper|simplified]
          [--full-light-lines] [--no-shallow-water-dangers] [--tiles [--frames N]]
          [--currents S111_CATALOGUE TIME] [--at TIME] [--until TIME]  (dated features as of then)
with no command, the engine runs and prints the live values
with --interactive, it also reads commands about alerts, the anchor watch and the course from the input";

/// What the tool is called as the one who took an alert. Whoever runs it grants it that.
const CLIENT: &str = "cli";

fn main() -> ExitCode {
    let (given, run) = match arguments(std::env::args_os().skip(1)) {
        Ok(arguments) => arguments,
        Err(error) => return fail(&error),
    };
    // Needs no data directory, so it works where there is none.
    if let Run::Command(Command::Describe(asked)) = &run {
        return match describe::run(asked) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => fail(&error),
        };
    }
    let data = match given.map_or_else(users_directory, Ok) {
        Ok(data) => data,
        Err(error) => return fail(&error),
    };
    let (interactive, log) = match run {
        Run::Command(command) => {
            let done = match &command {
                Command::Values(request) => values::print(&data, request),
                Command::Export(asked) => values::write(&data, asked),
                Command::Variation(position, date) => {
                    variation::run(&data, *position, date.as_ref())
                }
                Command::Time(request) => time::run(&data, request),
                Command::Sun(request) => sun::run(&data, request),
                Command::Chart(request) => chart::run(&data, request),
                Command::Catalogue(area) => catalogue::run(&data, area.as_ref()),
                Command::WorldMap(area, level) => world::run(&data, area, *level),
                Command::Magnetic(request) => variation::run_model(&data, request),
                Command::Forecast(request) => forecast::run(&data, request),
                Command::Tide(request) => tide::run(&data, request),
                Command::Job(request) => job::run(&data, request),
                Command::Mail(request) => mail::run(&data, request),
                command => library::run(&data, command),
            };
            return match done {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => fail(&error),
            };
        }
        Run::Engine { interactive } => (interactive, None),
        Run::Replay(log, speed) => (false, Some((log, speed))),
    };
    let started = match &log {
        Some((log, speed)) => engine::replay(&data, log).and_then(|replay| {
            replay
                .set_speed(*speed)
                .map_err(|refused| refused.to_string())?;
            Ok(replay)
        }),
        None => engine::start(&data),
    };
    let engine = match started {
        Ok(engine) => engine,
        Err(error) => return fail(&error),
    };
    // An output that cannot be served does not stop the app, which watches the boat.
    let mut served = engine.signal_k().and_then(|server| {
        signal_k(&server, &data)
            .map_err(|error| say(&format!("signalk.address {}: {error}", server.address)))
            .ok()
    });
    // Only when asked for: a program that reads its terminal is stopped when it is put in the
    // background, and this one watches the boat.
    let typed = interactive.then(|| (engine.safety(CLIENT), typed::lines()));
    let mut said = 0;
    let mut told = 0;
    let mut printed = Instant::now();
    loop {
        if engine.has_failed() {
            return fail("the engine stopped");
        }
        // Looked at before the notices: a finished engine has said all it will.
        let finished = engine.is_finished();
        for notice in engine.notices(said) {
            say(&words(&notice.event));
            said = notice.number;
        }
        if let Some((safety, lines)) = &typed {
            for line in lines.try_iter().take(typed::AT_ONCE) {
                match typed::eta(&engine, &line) {
                    Some(Ok(printed)) => {
                        // A closed output is noticed at the next print.
                        let _ = write!(io::stdout(), "{printed}");
                        continue;
                    }
                    Some(Err(why)) => {
                        say(&why);
                        continue;
                    }
                    None => {}
                }
                match typed::take(safety, &line) {
                    Ok(Some(note)) | Err(note) => say(&note),
                    Ok(None) => {}
                }
            }
        }
        if let Some((server, library)) = &mut served {
            server.poll(&engine, library);
        }
        if tell(&engine, &mut told).is_err() {
            return ExitCode::SUCCESS;
        }
        if finished {
            break;
        }
        if printed.elapsed() >= PRINT_EVERY {
            // Nobody reads the output any more: there is nothing left to do.
            if print(&engine).is_err() {
                return ExitCode::SUCCESS;
            }
            printed = Instant::now();
        }
        std::thread::sleep(LOOK_EVERY);
    }
    // A closed output at the very end is no failure either.
    let _ = print(&engine);
    ExitCode::SUCCESS
}

/// The Signal K server that the settings ask for, with the library that its resources are read
/// from.
fn signal_k(
    server: &engine_api::SignalKServer,
    data: &std::path::Path,
) -> Result<(signalk::Server, impl engine_api::LibraryRead + use<>), String> {
    let library = engine::library(data).map_err(|error| error.to_string())?;
    // The same data directory is the same boat to a client.
    let options = signalk::Options::new(server, data.display().to_string())?;
    let server = signalk::Server::bind(server.address, options).map_err(|why| why.to_string())?;
    if let Ok(address) = server.address() {
        say(&format!("Signal K on http://{address}/signalk"));
    }
    Ok((server, library))
}

/// Prints what happened to the alerts since the transition `told`.
fn tell(engine: &impl Engine, told: &mut u64) -> io::Result<()> {
    let mut out = io::stdout().lock();
    for transition in engine.alert_transitions(*told) {
        *told = transition.sequence;
        writeln!(out, "{}", transition_words(&transition))?;
    }
    out.flush()
}

/// A notice as the line that is printed for it.
fn words(event: &Event) -> String {
    match event {
        Event::Problem(text) => text.clone(),
        Event::NotRecording(why) => format!("nothing is recorded: {why}"),
        Event::Disconnected { connection, reason } => {
            format!("{connection}: disconnected: {reason:?}")
        }
        Event::OutputsChanged { connection, client } => {
            format!("{connection}: outputs changed by {client}")
        }
        Event::LimitsChanged { limit, client } => format!("limit {limit}: changed by {client}"),
        Event::WatchReporting { watch } => format!("watch {watch}: reporting"),
        Event::OverStandardLength { connection } => {
            format!("{connection}: sends sentences longer than the standard")
        }
    }
}

/// What the arguments ask for.
enum Run {
    /// Run the engine, taking typed commands about alerts or not.
    Engine { interactive: bool },
    /// Run a replay of this log beside the boat's directory, at a speed.
    Replay(PathBuf, f64),
    /// One command on the library.
    Command(Command),
}

/// The data directory, `None` when it is not given, and what to do.
fn arguments(
    mut arguments: impl Iterator<Item = OsString>,
) -> Result<(Option<PathBuf>, Run), String> {
    let mut data = None;
    let mut next = arguments.next();
    if next.as_ref().is_some_and(|name| name == "--data-dir") {
        let path = arguments.next().ok_or("--data-dir needs a directory")?;
        data = Some(path.into());
        next = arguments.next();
    }
    let run = match next {
        None => Run::Engine { interactive: false },
        Some(name) if name == "--interactive" && arguments.next().is_none() => {
            Run::Engine { interactive: true }
        }
        Some(name) if name == "replay" => {
            let log = arguments.next().ok_or("replay needs a log file")?;
            let speed = match (arguments.next(), arguments.next(), arguments.next()) {
                (None, ..) => 1.0,
                (Some(name), Some(speed), None) if name == "--speed" => speed
                    .to_str()
                    .and_then(|speed| speed.parse().ok())
                    .ok_or("--speed needs a number")?,
                _ => return Err("replay takes one log file and --speed N".to_owned()),
            };
            Run::Replay(log.into(), speed)
        }
        Some(name) => Run::Command(library::command(&name, arguments.collect())?),
    };
    Ok((data, run))
}

/// The platform's directory for this user, made if it is not there.
fn users_directory() -> Result<PathBuf, String> {
    let directory = engine::default_directory()
        .ok_or_else(|| format!("no directory for the data is known: give --data-dir\n{USAGE}"))?;
    engine::private_directory(&directory)
        .map_err(|error| format!("{}: {error}", directory.display()))?;
    say(&format!("data directory: {}", directory.display()));
    Ok(directory)
}

/// The values, the received course and the AIS targets as they are now.
fn print(engine: &impl Engine) -> io::Result<()> {
    let view = engine.read();
    let mut out = io::stdout().lock();
    write_date(&mut out, &view)?;
    write_values(&mut out, &view)?;
    write_received_course(&mut out, &view)?;
    write_targets(&mut out, &view)?;
    write_course(&mut out, &view)?;
    write_anchor(&mut out, &view)?;
    write_alerts(&mut out, &view)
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
