//! The commands on the download jobs of a data directory (SPEC-0263).

use crate::typed::METRES_A_SECOND_A_KNOT;
use std::ffi::OsString;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use engine_api::{
    Allowance, Area, Category, ConnectionClass, DownloadPolicy, EmailForecast, Held, Job,
    JobChange, JobError, JobId, JobRead, JobRequest, JobState, LocalRepeat, MailProgress,
    ModelKind, NewJob, Passage, PassageEnd, Period, Position, Received, Situation, TideSource,
    When, Zone,
};

const HOUR_MS: i64 = 60 * 60 * 1_000;

/// What is asked about jobs.
#[derive(Debug, Clone, PartialEq)]
pub enum Request {
    /// Every job.
    List,
    /// A job to add, in the place of another when one is named.
    Add(NewJob<When>, Option<JobId>),
    /// Keep a job from running.
    Pause(JobId),
    /// Make a job due at once.
    Resume(JobId),
    /// Remove a job.
    Cancel(JobId),
    /// Run the jobs that are due, then end.
    Run,
    /// The request of an email job was sent by hand.
    Sent(JobId),
    /// The file that came in reply to an email job.
    Reply(JobId, PathBuf),
    /// The download policy.
    Policy,
    /// Change the download policy.
    Set(Change),
}

/// A change of the download policy (SPEC-0264).
#[derive(Debug, Clone, PartialEq)]
pub enum Change {
    /// The connection in use.
    Connection(ConnectionClass),
    /// The categories a class of connection allows.
    Allow(ConnectionClass, Vec<Category>),
    /// The most a job may take on a metered or an expensive connection.
    Budget(ConnectionClass, Option<u64>),
    Allowance(ConnectionClass, Period, Option<u64>),
    /// Switch a situation on or off.
    Switch(String, bool),
    /// The categories a situation pauses; a new one is off.
    Pauses(String, Vec<Category>),
}

/// `job add [--at TIME] [--every HOURS] [--priority N] [--replace ID] [--regardless] forecast|timezones|magnetic|passage|chart-set|currents SOUTH WEST NORTH EAST ...` (as `forecast
/// download`), `job pause ID`, `job resume ID`, `job cancel ID` or `job run`.
pub fn request(arguments: &[OsString]) -> Option<Request> {
    let word = |at: usize| arguments.get(at).and_then(|a| a.to_str());
    let id = || (arguments.len() == 2).then(|| word(1)?.parse().ok().map(JobId))?;
    match word(0)? {
        "add" => added(arguments.get(1..)?).map(|(job, old)| Request::Add(job, old)),
        "pause" => id().map(Request::Pause),
        "resume" => id().map(Request::Resume),
        "cancel" => id().map(Request::Cancel),
        "run" => (arguments.len() == 1).then_some(Request::Run),
        "sent" => id().map(Request::Sent),
        "reply" => (arguments.len() == 3).then(|| {
            let id = word(1)?.parse().ok().map(JobId)?;
            Some(Request::Reply(id, arguments.get(2)?.into()))
        })?,
        _ => None,
    }
}

const CLASSES: [(ConnectionClass, &str); 4] = [
    (ConnectionClass::Unmarked, "unmarked"),
    (ConnectionClass::Free, "free"),
    (ConnectionClass::Metered, "metered"),
    (ConnectionClass::Expensive, "expensive"),
];

const CATEGORIES: [(Category, &str); 4] = [
    (Category::Charts, "charts"),
    (Category::Weather, "weather"),
    (Category::CurrentsAndTides, "currents"),
    (Category::Reference, "reference"),
];

fn class_word(class: ConnectionClass) -> &'static str {
    CLASSES
        .iter()
        .find(|(known, _)| *known == class)
        .map_or("", |(_, word)| word)
}

fn class(word: &str) -> Option<ConnectionClass> {
    let found = CLASSES.iter().find(|(_, known)| *known == word);
    found.map(|(class, _)| *class)
}

/// Categories as `charts,weather`, or `nothing`.
fn categories(words: &str) -> Option<Vec<Category>> {
    if words == "nothing" {
        return Some(Vec::new());
    }
    words
        .split(',')
        .map(|word| {
            let found = CATEGORIES.iter().find(|(_, known)| *known == word);
            found.map(|(category, _)| *category)
        })
        .collect()
}

fn listed(categories: &[Category]) -> String {
    let words: Vec<_> = categories
        .iter()
        .filter_map(|category| {
            let found = CATEGORIES.iter().find(|(known, _)| known == category);
            found.map(|(_, word)| *word)
        })
        .collect();
    if words.is_empty() {
        "nothing".to_owned()
    } else {
        words.join(", ")
    }
}

/// A size in megabytes of a million bytes, or `none`.
fn megabytes(word: &str) -> Option<Option<u64>> {
    if word == "none" {
        return Some(None);
    }
    let megabytes: f64 = word.parse().ok()?;
    // Checked to be a size; the cast saturates.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    (megabytes >= 0.0 && megabytes.is_finite()).then(|| Some((megabytes * 1e6).round() as u64))
}

fn written_size(bytes: u64) -> String {
    // A tenth of a megabyte is fine enough to read.
    #[allow(clippy::cast_precision_loss)]
    let megabytes = (bytes as f64 / 1e5).round() / 10.0;
    format!("{megabytes} MB")
}

/// `connection CLASS`, `allow CLASS CATEGORIES`, `budget metered|expensive MEGABYTES|none`, `situation NAME on|off` or
/// `situation NAME pause CATEGORIES`.
pub fn change(command: &str, arguments: &[OsString]) -> Option<Request> {
    let words: Vec<_> = arguments
        .iter()
        .map(|a| a.to_str())
        .collect::<Option<_>>()?;
    let change = match (command, words.as_slice()) {
        ("connection", [word]) => Change::Connection(class(word)?),
        ("allow", [word, what]) => {
            let class = class(word).filter(|class| *class != ConnectionClass::Unmarked)?;
            Change::Allow(class, categories(what)?)
        }
        ("budget", [word, size]) => {
            let class = class(word).filter(|class| {
                matches!(class, ConnectionClass::Metered | ConnectionClass::Expensive)
            })?;
            Change::Budget(class, megabytes(size)?)
        }
        ("allowance", [word, period, size]) => {
            let class = class(word).filter(|class| {
                matches!(class, ConnectionClass::Metered | ConnectionClass::Expensive)
            })?;
            let period = match *period {
                "day" => Period::Day,
                "month" => Period::Month,
                _ => return None,
            };
            Change::Allowance(class, period, megabytes(size)?)
        }
        ("situation", [name, "on"]) => Change::Switch((*name).to_owned(), true),
        ("situation", [name, "off"]) => Change::Switch((*name).to_owned(), false),
        ("situation", [name, "pause", what]) => {
            Change::Pauses((*name).to_owned(), categories(what)?)
        }
        _ => return None,
    };
    Some(Request::Set(change))
}

fn changed(mut policy: DownloadPolicy, change: &Change) -> Result<DownloadPolicy, String> {
    match change {
        Change::Connection(class) => policy.connection = *class,
        Change::Allow(class, what) => match class {
            ConnectionClass::Free => policy.free.clone_from(what),
            ConnectionClass::Metered => policy.metered.clone_from(what),
            ConnectionClass::Expensive => policy.expensive.clone_from(what),
            ConnectionClass::Unmarked => return Err("an unmarked connection allows nothing".into()),
        },
        Change::Budget(class, most) => match class {
            ConnectionClass::Metered => policy.metered_budget = *most,
            ConnectionClass::Expensive => policy.expensive_budget = *most,
            ConnectionClass::Unmarked | ConnectionClass::Free => {
                return Err("only a metered or expensive connection has a budget".into());
            }
        },
        Change::Allowance(class, period, most) => {
            let allowance = match class {
                ConnectionClass::Metered => &mut policy.metered_allowance,
                ConnectionClass::Expensive => &mut policy.expensive_allowance,
                ConnectionClass::Unmarked | ConnectionClass::Free => {
                    return Err("only a metered or expensive connection has an allowance".into());
                }
            };
            match period {
                Period::Day => allowance.day = *most,
                Period::Month => allowance.month = *most,
            }
        }
        Change::Switch(name, active) => {
            policy
                .situations
                .iter_mut()
                .find(|situation| situation.name == *name)
                .ok_or_else(|| format!("no situation is named {name}"))?
                .active = *active;
        }
        Change::Pauses(name, what) => {
            match policy.situations.iter_mut().find(|s| s.name == *name) {
                Some(situation) => situation.paused.clone_from(what),
                None => policy.situations.push(Situation {
                    name: name.clone(),
                    active: false,
                    paused: what.clone(),
                }),
            }
        }
    }
    Ok(policy)
}

fn write_allowances(
    out: &mut impl Write,
    classes: &[(&str, Allowance, Received)],
) -> io::Result<()> {
    for (class, allowance, used) in classes {
        let part = |most: Option<u64>, used: u64, period: &str| {
            most.map(|most| {
                let (most, used) = (written_size(most), written_size(used));
                format!("{most} a {period} ({used} used)")
            })
        };
        let parts: Vec<_> = part(allowance.day, used.day, "day")
            .into_iter()
            .chain(part(allowance.month, used.month, "month"))
            .collect();
        if !parts.is_empty() {
            writeln!(out, "allowance: {class} {}", parts.join(", "))?;
        }
    }
    Ok(())
}

fn write_policy(out: &mut impl Write, policy: &DownloadPolicy) -> io::Result<()> {
    writeln!(out, "connection {}", class_word(policy.connection))?;
    writeln!(out, "free: {}", listed(&policy.free))?;
    writeln!(out, "metered: {}", listed(&policy.metered))?;
    writeln!(out, "expensive: {}", listed(&policy.expensive))?;
    let most = |bytes: Option<u64>| bytes.map_or_else(|| "none".to_owned(), written_size);
    writeln!(
        out,
        "budget: metered {}, expensive {}",
        most(policy.metered_budget),
        most(policy.expensive_budget)
    )?;
    policy.situations.iter().try_for_each(|situation| {
        writeln!(
            out,
            "situation {} {}: pauses {}",
            situation.name,
            if situation.active { "on" } else { "off" },
            listed(&situation.paused)
        )
    })
}

fn added(mut arguments: &[OsString]) -> Option<(NewJob<When>, Option<JobId>)> {
    let (mut every, mut priority, mut old, mut regardless) = (None, 0, None, false);
    let mut at = None;
    loop {
        let (option, rest) = arguments.split_first()?;
        match option.to_str()? {
            "--regardless" => {
                regardless = true;
                arguments = rest;
                continue;
            }
            "--every" => {
                let hours: i64 = rest.first()?.to_str()?.parse().ok()?;
                every = Some(hours.checked_mul(HOUR_MS)?);
            }
            "--at" => at = Some(rest.first()?.to_str()?.parse::<When>().ok()?),
            "--priority" => priority = rest.first()?.to_str()?.parse().ok()?,
            "--replace" => old = Some(JobId(rest.first()?.to_str()?.parse().ok()?)),
            "forecast" | "timezones" | "magnetic" | "passage" | "chart-set" | "tides"
            | "currents" | "chart-catalogue" | "chart-area" | "charts" | "world-map" | "email" => {
                break;
            }
            _ => return None,
        }
        arguments = rest.get(1..)?;
    }
    let words: Vec<_> = arguments.iter().skip(1).map(|a| a.to_str()).collect();
    let request = match (arguments.first()?.to_str()?, words.as_slice()) {
        ("timezones", []) => JobRequest::TimeZones,
        ("magnetic", []) => JobRequest::MagneticModel(ModelKind::Standard),
        ("magnetic", [Some("--high")]) => JobRequest::MagneticModel(ModelKind::High),
        ("passage", [Some(model), rest @ ..]) => {
            let (destination, knots, flags) = match rest {
                [Some("course"), Some(knots), flags @ ..] => {
                    (PassageEnd::ActiveCourse, knots, flags)
                }
                [Some(latitude), Some(longitude), Some(knots), flags @ ..] => {
                    let degrees = (latitude.parse().ok()?, longitude.parse().ok()?);
                    let to = Position::from_degrees(degrees.0, degrees.1).ok()?;
                    (PassageEnd::Point(to), knots, flags)
                }
                _ => return None,
            };
            let (mut wind, mut waves) = (false, false);
            for flag in flags {
                match (*flag)? {
                    "--wind" => wind = true,
                    "--waves" => waves = true,
                    _ => return None,
                }
            }
            if !(wind || waves) {
                (wind, waves) = (true, true);
            }
            JobRequest::Passage(Passage {
                model: crate::forecast::model_named(model)?,
                destination,
                speed: knots.parse::<f64>().ok()? * METRES_A_SECOND_A_KNOT,
                wind,
                waves,
            })
        }
        ("chart-set", [Some(set)]) => JobRequest::ChartSet(set.parse().ok()?),
        ("currents", _) => JobRequest::Currents {
            area: crate::forecast::area(arguments.get(1..)?)?,
        },
        ("chart-catalogue", []) => JobRequest::ChartCatalogue,
        ("world-map", []) => JobRequest::WorldMap,
        ("chart-area", edges) => JobRequest::ChartArea(area(edges)?),
        ("charts", names @ [_, ..]) => JobRequest::Charts(
            names
                .iter()
                .map(|name| name.map(str::to_owned))
                .collect::<Option<_>>()?,
        ),
        ("tides", _) => {
            let mut download = vec![OsString::from("download")];
            download.extend_from_slice(arguments.get(1..)?);
            let crate::tide::Request::Download(area, source) = crate::tide::request(&download)?
            else {
                return None;
            };
            JobRequest::Tides { area, source }
        }
        ("email", _) => {
            let mut words = vec![OsString::from("request")];
            words.extend_from_slice(arguments.get(1..)?);
            let crate::forecast::Request::Email(download, spacing) =
                crate::forecast::request(&words)?
            else {
                return None;
            };
            JobRequest::Email(EmailForecast { download, spacing })
        }
        ("forecast", _) => {
            let mut download = vec![OsString::from("download")];
            download.extend_from_slice(arguments.get(1..)?);
            let asked = crate::forecast::request(&download)?;
            let crate::forecast::Request::Download(wanted) = asked else {
                return None;
            };
            JobRequest::Forecast(wanted)
        }
        _ => return None,
    };
    let job = NewJob {
        request,
        priority,
        not_before: at,
        every,
        regardless,
    };
    Some((job, old))
}

/// `SOUTH WEST NORTH EAST`, in degrees.
pub fn area(edges: &[Option<&str>]) -> Option<Area> {
    let [south, west, north, east] = edges else {
        return None;
    };
    let degrees = |edge: &Option<&str>| edge.and_then(|edge| edge.parse::<f64>().ok());
    Some(Area {
        south: degrees(south)?,
        west: degrees(west)?,
        north: degrees(north)?,
        east: degrees(east)?,
    })
}

pub fn run(data: &Path, request: &Request) -> Result<(), String> {
    let mut jobs = engine::jobs(data).map_err(|error| error.to_string())?;
    let failed = |error: JobError| error.to_string();
    let mut out = io::stdout().lock();
    let written = match request {
        Request::List => jobs
            .jobs()
            .map_err(failed)?
            .iter()
            .try_for_each(|job| write_job(&mut out, job)),
        Request::Add(new, old) => {
            let id = match old {
                Some(old) => jobs.replace(*old, new),
                None => jobs.add(new),
            }
            .map_err(failed)?;
            writeln!(out, "job {id} added")
        }
        Request::Pause(id) => {
            jobs.pause(*id).map_err(failed)?;
            Ok(())
        }
        Request::Resume(id) => {
            jobs.resume(*id).map_err(failed)?;
            Ok(())
        }
        Request::Cancel(id) => {
            jobs.cancel(*id).map_err(failed)?;
            Ok(())
        }
        Request::Sent(id) => {
            jobs.sent(*id).map_err(failed)?;
            Ok(())
        }
        Request::Reply(id, path) => {
            let file = crate::forecast::read(path)?;
            let done = jobs.reply(*id, &file).map_err(failed)?;
            writeln!(
                out,
                "{} added, {} replaced, {} unchanged, {} not read",
                done.added, done.replaced, done.unchanged, done.skipped
            )
        }
        Request::Policy => {
            let policy = jobs.policy().map_err(failed)?;
            let used = |class| jobs.received(class).map_err(failed);
            let metered = used(ConnectionClass::Metered)?;
            let expensive = used(ConnectionClass::Expensive)?;
            write_policy(&mut out, &policy).and_then(|()| {
                let metered = ("metered", policy.metered_allowance, metered);
                let expensive = ("expensive", policy.expensive_allowance, expensive);
                write_allowances(&mut out, &[metered, expensive])
            })
        }
        Request::Set(change) => {
            let policy = changed(jobs.policy().map_err(failed)?, change)?;
            jobs.set_policy(&policy).map_err(failed)?;
            Ok(())
        }
        Request::Run => match jobs.run_due(&|| true).map_err(failed)? {
            Some(ran) => writeln!(out, "{ran} jobs run"),
            None => writeln!(out, "another process runs the jobs of this directory"),
        },
    };
    written.map_err(|error| format!("cannot write: {error}"))
}

/// ` at 06:00 Europe/Paris`.
fn write_clock(out: &mut impl Write, kept: &LocalRepeat) -> io::Result<()> {
    let minutes = kept.time_of_day / 60_000;
    write!(out, " at {:02}:{:02}", minutes / 60, minutes % 60)?;
    match &kept.zone {
        Zone::Named(name) | Zone::NamedOffset { name, .. } => write!(out, " {name}"),
        Zone::Offset(offset) => write!(out, " {}", engine_api::offset_label(*offset)),
        Zone::At(position) => write!(
            out,
            " at {} {}",
            position.latitude_degrees(),
            position.longitude_degrees()
        ),
        Zone::Display => write!(out, " display"),
    }
}

fn write_job(out: &mut impl Write, job: &Job) -> io::Result<()> {
    let state = match job.state {
        JobState::Waiting => "waiting",
        JobState::Running => "running",
        JobState::Paused => "paused",
        JobState::Done => "done",
        JobState::Failed => "failed",
    };
    write!(out, "{} {state}, priority {}", job.id, job.priority)?;
    if let Some(every) = job.every {
        write!(out, ", every {} h", every / HOUR_MS)?;
    }
    if let Some(kept) = &job.repeats_at {
        write_clock(out, kept)?;
    }
    if job.state == JobState::Running {
        write!(out, ", {} of {}", job.done, job.total)?;
    }
    match &job.request {
        JobRequest::Forecast(wanted) => {
            let area = wanted.area;
            write!(
                out,
                ": {} forecast {} {} {} {}",
                crate::forecast::model_word(wanted.model),
                area.south,
                area.west,
                area.north,
                area.east
            )?;
        }
        JobRequest::Currents { area } => write!(
            out,
            ": currents {} {} {} {}",
            area.south, area.west, area.north, area.east
        )?,
        JobRequest::TimeZones => write!(out, ": time zones")?,
        JobRequest::Email(wanted) => {
            let area = wanted.download.area;
            write!(
                out,
                ": {} forecast by email {} {} {} {}",
                crate::forecast::model_word(wanted.download.model),
                area.south,
                area.west,
                area.north,
                area.east
            )?;
        }
        JobRequest::ChartSet(set) => write!(out, ": {set} chart set")?,
        JobRequest::ChartCatalogue => write!(out, ": chart catalogue")?,
        JobRequest::WorldMap => write!(out, ": world map")?,
        JobRequest::ChartArea(area) => write!(
            out,
            ": charts of {} {} {} {}",
            area.south, area.west, area.north, area.east
        )?,
        JobRequest::Charts(names) => write!(out, ": charts {}", names.join(" "))?,
        JobRequest::Tides { area, source } => write!(
            out,
            ": {} tides {} {} {} {}",
            match source {
                TideSource::Automatic => "automatic",
                TideSource::Noaa => "noaa",
                TideSource::OpenWaters => "openwaters",
            },
            area.south,
            area.west,
            area.north,
            area.east
        )?,
        JobRequest::Passage(of) => {
            let model = crate::forecast::model_word(of.model);
            write!(out, ": {model} passage ")?;
            match of.destination {
                PassageEnd::Point(to) => {
                    write!(
                        out,
                        "to {} {}",
                        to.latitude_degrees(),
                        to.longitude_degrees()
                    )?;
                }
                PassageEnd::ActiveCourse => write!(out, "along the course")?,
            }
            write!(out, " at {:.1} kn", of.speed / METRES_A_SECOND_A_KNOT)?;
        }
        JobRequest::MagneticModel(ModelKind::Standard) => write!(out, ": magnetic model")?,
        JobRequest::MagneticModel(ModelKind::High) => {
            write!(out, ": high resolution magnetic model")?;
        }
    }
    if let (Some(Held::Budget(_)), Some(size)) = (&job.held, job.size) {
        write!(out, ", about {}", written_size(size))?;
    }
    match &job.held {
        Some(Held::Connection(class)) => {
            write!(out, ", held by the {} connection", class_word(*class))?;
        }
        Some(Held::Situation(name)) => write!(out, ", held by the situation {name}")?,
        Some(Held::Budget(_)) => write!(out, ", held by the budget")?,
        Some(Held::Allowance(Period::Day)) => write!(out, ", held by the day's allowance")?,
        Some(Held::Allowance(Period::Month)) => {
            write!(out, ", held by the month's allowance")?;
        }
        Some(Held::NoMailAccount) => write!(out, ", no mail account")?,
        None => {}
    }
    if let Some(problem) = &job.problem {
        write!(out, " ({problem})")?;
    }
    writeln!(out)?;
    match &job.mail {
        Some(MailProgress::ToSend(request)) => {
            writeln!(out, "  to send to {}: {}", request.to, request.body)
        }
        Some(MailProgress::Awaiting { request, sent_at }) => writeln!(
            out,
            "  sent to {} at {}, no reply yet",
            request.to,
            engine_api::utc_text(*sent_at)
        ),
        None => Ok(()),
    }
}
