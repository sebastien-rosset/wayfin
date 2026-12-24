//! The store's values as lines of text (SPEC-0051, criterion 12) and its AIS targets.

use std::io::{self, Write};

use ingest::mapping::ROWS;
use navcore::received_course::SteerTo;
use navcore::store::{Freshness, Key, Monotonic, Quality, Snapshot, SourceHealth, Value};
use navcore::targets::{AidCourse, AidLine, BeaconState, DistressBeacon, Extent, Kind};

/// One line for each path of the mapping that has a value: the selected one, or else the newest,
/// marked as not live.
///
/// # Errors
///
/// What `out` says when it cannot be written to.
pub fn write_values(out: &mut impl Write, snapshot: &Snapshot, now: Monotonic) -> io::Result<()> {
    write_values_with(out, snapshot, now, &[])
}

/// [`write_values`], with the paths that the user gave to transducers (SPEC-0075).
///
/// # Errors
///
/// What `out` says when it cannot be written to.
pub fn write_values_with(
    out: &mut impl Write,
    snapshot: &Snapshot,
    now: Monotonic,
    assigned: &[String],
) -> io::Result<()> {
    let mut paths: Vec<&str> = ROWS.iter().map(|row| row.path).collect();
    paths.extend(assigned.iter().map(String::as_str));
    paths.sort_unstable();
    paths.dedup();
    for path in paths {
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
            Value::Code(code) => code.to_owned(),
            Value::Time(time) => date_and_time(time),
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
            // Recent, but the store does not use it: it is not of the receiver of the position, say.
            (_, Freshness::Fresh) => " not used",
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

/// One line for the course that another device says it is steering, if one does (SPEC-0069).
///
/// # Errors
///
/// What `out` says when it cannot be written to.
pub fn write_received_course(
    out: &mut impl Write,
    snapshot: &Snapshot,
    now: Monotonic,
) -> io::Result<()> {
    let Some(course) = snapshot.received_course(now) else {
        return Ok(());
    };
    write!(out, "received course from {}", course.sender.as_str())?;
    if let Some(destination) = course.destination {
        if let Some(name) = destination.value.name {
            write!(out, " to {name}")?;
        }
        if let Some(position) = destination.value.position {
            write!(
                out,
                " at {:.6} {:.6} deg",
                position.latitude_degrees(),
                position.longitude_degrees()
            )?;
        }
    }
    if let Some(range) = course.range {
        if let Some(distance) = range.value.distance {
            write!(out, " distance {distance:.1} m")?;
        }
        if let Some(bearing) = range.value.bearing_true {
            write!(out, " bearing {:.4} rad true", bearing.radians())?;
        }
        if let Some(bearing) = range.value.bearing_magnetic {
            write!(out, " bearing {:.4} rad magnetic", bearing.radians())?;
        }
    }
    if let Some(error) = course.cross_track_error {
        write!(out, " off track {:.1} m", error.value.distance)?;
        match error.value.steer {
            Some(SteerTo::Port) => write!(out, " steer to port")?,
            Some(SteerTo::Starboard) => write!(out, " steer to starboard")?,
            None => {}
        }
    }
    writeln!(out)?;
    out.flush()
}

/// One line for each AIS target (SPEC-0066): what it is, where it is and how it moves. Not everything
/// known is live: `last known` says that the position is not the present one, and `stale` that the
/// motion has aged.
///
/// # Errors
///
/// What `out` says when it cannot be written to.
pub fn write_targets(out: &mut impl Write, snapshot: &Snapshot, now: Monotonic) -> io::Result<()> {
    for target in snapshot.targets() {
        write!(
            out,
            "target {:09} {}",
            target.mmsi(),
            kind_name(target.kind())
        )?;
        if target.is_own() {
            write!(out, " (own vessel)")?;
        }
        if let Some(name) = target.name().and_then(|name| name.value.as_deref()) {
            write!(out, " {name}")?;
        }
        if let Some(state) = target.beacon() {
            write!(out, " {}", beacon_name(state.value))?;
        }
        let motion = target.motion(now);
        let current = motion.as_ref().and_then(|motion| {
            let position = motion.group.value.position?;
            Some((position, &motion.group.source, motion.group.received))
        });
        let last = target
            .last_position()
            .map(|last| (last.value.position, &last.source, last.received));
        match current.or(last) {
            Some((position, source, received)) => {
                write!(
                    out,
                    " position {:.6} {:.6} deg",
                    position.latitude_degrees(),
                    position.longitude_degrees()
                )?;
                if let Some(motion) = &motion {
                    if let Some(speed) = motion.group.value.speed {
                        write!(out, " speed {speed:.4} m/s")?;
                    }
                    if let Some(course) = motion.group.value.course {
                        write!(out, " course {:.4} rad", course.radians())?;
                    }
                }
                write!(
                    out,
                    " from {} age {:.1} s",
                    source.as_str(),
                    now.since(received).as_secs_f64()
                )?;
                if current.is_none() {
                    write!(out, " last known")?;
                }
                if let Some(motion) = motion {
                    if motion.group.quality == Quality::Suspect {
                        write!(out, " suspect")?;
                    }
                    if motion.freshness == Freshness::Stale {
                        write!(out, " stale")?;
                    }
                }
            }
            None => write!(
                out,
                " no position, heard {:.1} s ago",
                now.since(target.last_heard()).as_secs_f64()
            )?,
        }
        writeln!(out)?;
        for part in target.extents(now) {
            write!(
                out,
                "part {:09} {}",
                target.mmsi(),
                extent_text(part.value.extent)
            )?;
            if let Some(position) = part.value.position {
                write!(
                    out,
                    " at {:.6} {:.6} deg",
                    position.latitude_degrees(),
                    position.longitude_degrees()
                )?;
            }
            writeln!(out)?;
        }
    }
    for message in snapshot.safety_messages() {
        let to = message
            .to
            .map_or_else(|| "all".to_owned(), |to| format!("{to:09}"));
        writeln!(
            out,
            "message {:09} to {to} age {:.1} s: {}",
            message.from,
            now.since(message.last_heard).as_secs_f64(),
            message.text
        )?;
    }
    out.flush()
}

/// What a part of an extent says, without its position.
fn extent_text(extent: Extent) -> String {
    let metres = |name: &str, value: Option<f64>| {
        value.map_or_else(String::new, |value| format!(" {name} {value} m"))
    };
    match extent {
        Extent::Structure { radius, height } => {
            format!(
                "structure{}{}",
                metres("radius", radius),
                metres("height", height)
            )
        }
        Extent::SwingCircle { radius } => format!("swing circle{}", metres("radius", radius)),
        Extent::Movement { course, speed } => {
            let course = match course {
                AidCourse::Course(course) => format!("course {:.4} rad", course.radians()),
                AidCourse::Unreported => "course not reported".to_owned(),
                AidCourse::HeldOnStation => "held on station".to_owned(),
                AidCourse::Adrift => "adrift".to_owned(),
                AidCourse::Tethered => "tethered".to_owned(),
                AidCourse::Unknown => "course unknown".to_owned(),
            };
            let speed = speed.map_or_else(String::new, |speed| format!(" speed {speed:.4} m/s"));
            format!("movement {course}{speed}")
        }
        Extent::PolygonCorner { number, lines } => {
            format!("polygon corner {number} of {lines} lines")
        }
        Extent::Circle { radius } => format!("circle{}", metres("radius", radius)),
        Extent::Line {
            kind,
            bearing,
            length,
        } => {
            let kind = match kind {
                AidLine::FromPosition => "line from position",
                AidLine::SectorSide => "sector side",
                AidLine::ThroughPosition => "line through position",
                AidLine::QuadrilateralSide => "quadrilateral side",
            };
            format!(
                "{kind} bearing {:.4} rad{}",
                bearing.radians(),
                metres("length", length)
            )
        }
    }
}

fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::ClassA => "class A",
        Kind::ClassB => "class B",
        Kind::BaseStation => "base station",
        Kind::Aircraft => "aircraft",
        Kind::AidToNavigation => "aid to navigation",
        Kind::Distress(DistressBeacon::Sart) => "SART",
        Kind::Distress(DistressBeacon::ManOverboard) => "man overboard",
        Kind::Distress(DistressBeacon::Epirb) => "EPIRB",
        Kind::Unknown => "unknown",
    }
}

fn beacon_name(state: BeaconState) -> &'static str {
    match state {
        BeaconState::Active => "ACTIVE",
        BeaconState::Test => "test",
        BeaconState::Off => "off",
        BeaconState::Cancelled => "cancelled",
        BeaconState::Unknown => "state unknown",
    }
}

/// Milliseconds since 1970 as `2024-02-29T23:59:59.250Z`.
pub(crate) fn date_and_time(milliseconds: i64) -> String {
    const DAY: i64 = 24 * 60 * 60 * 1000;
    let (days, rest) = (milliseconds.div_euclid(DAY), milliseconds.rem_euclid(DAY));
    // Days since 1 March of year 0, in eras of 400 years: a leap day is the last of its year.
    let shifted = days + 719_468;
    let (era, day) = (shifted.div_euclid(146_097), shifted.rem_euclid(146_097));
    let year = (day - day / 1460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let month = (5 * day + 2) / 153;
    let day = day - (153 * month + 2) / 5 + 1;
    let month = if month < 10 { month + 3 } else { month - 9 };
    let year = era * 400 + year + i64::from(month <= 2);
    let (minutes, milliseconds) = (rest / 60_000, rest % 60_000);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:03}Z",
        minutes / 60,
        minutes % 60,
        milliseconds / 1000,
        milliseconds % 1000
    )
}

/// The SI unit of a path of the mapping; empty for a count or a ratio without one.
fn unit(path: &str) -> &'static str {
    let name = path.rsplit('.').next().unwrap_or_default();
    match path {
        _ if path.starts_with("environment.depth.") => "m",
        "environment.current.drift" => "m/s",
        _ if path.starts_with("environment.current.") => "rad",
        _ if path.starts_with("navigation.attitude.") => "rad",
        "navigation.log" | "navigation.trip.log" => "m",
        "navigation.gnss.antennaAltitude" | "navigation.gnss.geoidalSeparation" => "m",
        "navigation.gnss.differentialAge" => "s",
        "navigation.rateOfTurn" => "rad/s",
        "environment.outside.pressure" => "Pa",
        "navigation.magneticDeviation" | "navigation.magneticVariation" => "rad",
        "steering.rudderAngle" => "rad",
        _ if name == "revolutions" => "Hz",
        _ if name.ends_with("oltage") => "V",
        _ if name.ends_with("ressure") => "Pa",
        _ if path.starts_with("electrical.") && name == "current" => "A",
        _ if name == "currentVolume" => "m3",
        _ if name.ends_with("emperature") => "K",
        _ if name.starts_with("speed") => "m/s",
        _ if name.starts_with("heading") || name.starts_with("courseOverGround") => "rad",
        _ if name.starts_with("angle") || name.starts_with("direction") => "rad",
        _ => "",
    }
}

#[cfg(test)]
mod tests;
