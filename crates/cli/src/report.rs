//! The store's values as lines of text (SPEC-0051, criterion 12) and its AIS targets.

use std::io::{self, Write};

use engine_api::{
    AidCourse, AidLine, Alert, Arrivals, BeaconState, Call, CallCategory, CallFormat, Change,
    Condition, Context, DateSource, DistressBeacon, DistressNature, Expansion, Extent, Freshness,
    Kind, OtherDatum, Priority, Quality, SourceHealth, SteerTo, Subject, Transition, Value, View,
    offset_label, utc_text,
};

/// One line for each path of the own vessel that has a value: the selected one, or else the newest,
/// marked as not live.
///
/// # Errors
///
/// What `out` says when it cannot be written to.
pub fn write_values(out: &mut impl Write, view: &View) -> io::Result<()> {
    for key in view.keys() {
        if key.context != Context::SelfVessel {
            continue;
        }
        let path = key.path.as_str();
        let sources = view.sources(&key);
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
        let value = match &reading.value {
            // A litre an hour is under a millionth of a cubic metre a second.
            Value::Number(number) if path.ends_with(".fuel.rate") => {
                format!("{number:.9} {}", unit(path))
            }
            Value::Number(number) => format!("{number:.4} {}", unit(path)),
            Value::Code(code) => code.to_string(),
            Value::Time(time) => utc_text(*time),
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

/// One line for the engine's date, where it is from and how the computer's clock differs
/// (SPEC-0153).
///
/// # Errors
///
/// What `out` says when it cannot be written to.
pub fn write_date(out: &mut impl Write, view: &View) -> io::Result<()> {
    let date = view.date();
    let Some(millis) = date.millis else {
        writeln!(out, "date unknown")?;
        return out.flush();
    };
    write!(out, "date {}", utc_text(millis))?;
    match date.source {
        DateSource::Satellites => {
            write!(out, " from satellites")?;
            if let Some(ahead) = date.computer_ahead {
                let way = if ahead < 0 { "behind" } else { "ahead" };
                // Exact for any difference a person can read.
                #[allow(clippy::cast_precision_loss)]
                let seconds = ahead.unsigned_abs() as f64 / 1000.0;
                write!(out, ", computer clock {seconds:.1} s {way}")?;
            }
        }
        DateSource::ComputerChecked => {
            write!(out, " from the computer clock, which satellites agree with")?;
        }
        DateSource::ComputerUnchecked => write!(out, " from the computer clock, not checked")?,
        // It has no date to print.
        DateSource::Unknown => {}
    }
    writeln!(out)?;
    out.flush()
}

/// One line for the course that another device says it is steering, if one does (SPEC-0069).
///
/// # Errors
///
/// What `out` says when it cannot be written to.
pub fn write_received_course(out: &mut impl Write, view: &View) -> io::Result<()> {
    let Some(course) = view.received_course() else {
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
pub fn write_targets(out: &mut impl Write, view: &View) -> io::Result<()> {
    for target in view.targets() {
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
        let motion = view.motion(target);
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
                    view.age(received).as_secs_f64()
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
                view.age(target.last_heard()).as_secs_f64()
            )?,
        }
        writeln!(out)?;
        for part in view.extents(target) {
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
    for message in view.safety_messages() {
        let to = message
            .to
            .map_or_else(|| "all".to_owned(), |to| format!("{to:09}"));
        writeln!(
            out,
            "message {:09} to {to} age {:.1} s: {}",
            message.from,
            view.age(message.last_heard).as_secs_f64(),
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

/// The SI unit of a path of the mapping; empty for a count or a ratio without one.
fn unit(path: &str) -> &'static str {
    let name = path.rsplit('.').next().unwrap_or_default();
    match path {
        _ if path.starts_with("environment.depth.") => "m",
        "environment.current.drift" => "m/s",
        _ if path.starts_with("environment.current.") => "rad",
        _ if path.starts_with("navigation.attitude.") => "rad",
        "environment.heave" => "m",
        "performance.targetSpeed" | "performance.velocityMadeGood" => "m/s",
        "performance.tackMagnetic" | "performance.targetAngle" => "rad",
        "navigation.log" | "navigation.trip.log" => "m",
        "navigation.gnss.antennaAltitude"
        | "navigation.gnss.geoidalSeparation"
        | "navigation.gnss.positionError" => "m",
        "navigation.gnss.differentialAge" => "s",
        "navigation.rateOfTurn" => "rad/s",
        "environment.outside.pressure" => "Pa",
        "navigation.magneticDeviation" | "navigation.magneticVariation" => "rad",
        "steering.rudderAngle" => "rad",
        _ if name == "revolutions" => "Hz",
        _ if path.ends_with(".fuel.rate") => "m3/s",
        _ if name == "runTime" || name == "timeRemaining" => "s",
        _ if path.starts_with("tanks.") && name == "capacity" => "m3",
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

/// One line for each alert, with who took it (SPEC-0104). Nothing when there is none.
///
/// # Errors
///
/// What `out` says when it cannot be written to.
pub fn write_alerts(out: &mut impl Write, view: &View) -> io::Result<()> {
    for alert in view.alerts() {
        let condition = match alert.condition {
            Condition::Active => "active",
            Condition::Ended => "ended",
            Condition::Unknown => "unknown",
        };
        write!(
            out,
            "alert {}: {}, {condition}",
            alert.id.0,
            described(alert)
        )?;
        if let Some(acknowledged) = &alert.acknowledged {
            write!(out, ", acknowledged by {}", acknowledged.actor)?;
        }
        if let Some(silence) = &alert.silence {
            write!(out, ", silenced by {}", silence.actor)?;
        }
        writeln!(out)?;
    }
    out.flush()
}

/// The line that is printed when something happens to an alert.
pub fn transition_words(transition: &Transition) -> String {
    let change = match transition.change {
        Change::Raised => "raised",
        Change::Updated => "updated",
        Change::Silenced => "silenced",
        Change::SilenceEnded => "silence ended",
        Change::Escalated => "escalated",
        Change::Acknowledged => "acknowledged",
        Change::Unknown => "condition unknown",
        Change::Ended => "condition ended",
        Change::Returned => "returned",
        Change::Removed => "removed",
        Change::Worsened => "worsened",
    };
    let alert = &transition.alert;
    format!("alert {} {change}: {}", alert.id.0, described(alert))
}

/// The priority, kind and subject of an alert.
fn described(alert: &Alert) -> String {
    let priority = match alert.priority {
        Priority::Emergency => "emergency",
        Priority::Alarm => "alarm",
        Priority::Warning => "warning",
        Priority::Caution => "caution",
    };
    let subject = match &alert.identity.subject {
        Subject::OwnVessel => "own vessel".to_owned(),
        Subject::Source(name) => format!("source {name}"),
        Subject::Target(mmsi) => format!("target {mmsi:09}"),
        Subject::Instance(name) => format!("device {name}"),
        Subject::Output(name) => format!("output {name}"),
    };
    let line = format!("{priority} {} {subject}", alert.identity.kind);
    match (&alert.details.call, &alert.details.text) {
        (Some(call), _) => format!("{line} ({})", call_words(call)),
        // The sender's text: nothing in it may steer the terminal (SPEC-0126).
        (None, Some(datum)) if alert.identity.kind == "gnss.datum-not-wgs84" => {
            let datum: String = datum.chars().filter(|&c| !steers(c)).collect();
            format!("{line} (datum {datum})")
        }
        _ => line,
    }
}

/// Whether a character can move a terminal's cursor or change the direction of its text.
fn steers(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

/// What a received DSC call says (SPEC-0109).
fn call_words(call: &Call) -> String {
    let format = match call.format {
        CallFormat::Distress => "distress alert",
        CallFormat::AllShips => "all ships call",
        CallFormat::Individual => "individual call",
        CallFormat::Group => "group call",
        CallFormat::Area => "area call",
        CallFormat::Other => "call",
    };
    let mut words = vec![format.to_owned()];
    words.extend(call.category.map(|category| {
        match category {
            CallCategory::Routine => "routine",
            CallCategory::Safety => "safety",
            CallCategory::Urgency => "urgency",
            CallCategory::Distress => "distress",
            CallCategory::Other => "other category",
        }
        .to_owned()
    }));
    words.extend(call.nature.map(|nature| {
        match nature {
            DistressNature::FireOrExplosion => "fire or explosion",
            DistressNature::Flooding => "flooding",
            DistressNature::Collision => "collision",
            DistressNature::Grounding => "grounding",
            DistressNature::Listing => "listing",
            DistressNature::Sinking => "sinking",
            DistressNature::DisabledAdrift => "disabled and adrift",
            DistressNature::Undesignated => "undesignated distress",
            DistressNature::AbandoningShip => "abandoning ship",
            DistressNature::Piracy => "piracy",
            DistressNature::ManOverboard => "man overboard",
            DistressNature::Other => "other distress",
        }
        .to_owned()
    }));
    let flags = [
        (call.relay, "relay"),
        (call.acknowledgement, "acknowledgement"),
        (call.cancelled, "cancelled"),
    ];
    words.extend(flags.iter().filter(|f| f.0).map(|f| f.1.to_owned()));
    words.extend(call.caller.map(|mmsi| format!("from {mmsi:09}")));
    words.extend(
        call.in_distress
            .map(|mmsi| format!("in distress {mmsi:09}")),
    );
    words.push(match call.position {
        Some(position) => format!(
            "at {:.5} {:.5}",
            position.latitude_degrees(),
            position.longitude_degrees()
        ),
        None => "no position".to_owned(),
    });
    words.extend(call.datum.map(|datum| {
        match datum {
            OtherDatum::Wgs72 => "datum WGS 72, not WGS 84",
            OtherDatum::Other => "datum not WGS 84",
        }
        .to_owned()
    }));
    words.extend(
        call.time
            .map(|(hour, minute)| format!("{hour:02}:{minute:02} UTC")),
    );
    words.extend(match call.expansion {
        Expansion::None => None,
        Expansion::Waiting => Some("expansion waiting".to_owned()),
        Expansion::Added => Some("expansion added".to_owned()),
        Expansion::Missing => Some("expansion missing".to_owned()),
    });
    words.join(", ")
}

/// The course that is being navigated (SPEC-0143), if there is one.
///
/// # Errors
///
/// What `out` says when it cannot be written to.
pub fn write_course(out: &mut impl Write, view: &View) -> io::Result<()> {
    let Some(course) = view.course() else {
        return Ok(());
    };
    let to = &course.destination;
    write!(
        out,
        "course to {:.6} {:.6}",
        to.position.latitude_degrees(),
        to.position.longitude_degrees()
    )?;
    if !to.name.is_empty() {
        // A name is the user's or a file's: on one line, without control characters.
        let name: String = to.name.chars().filter(|c| !c.is_control()).collect();
        write!(out, " {name}")?;
    }
    if let Some(route) = &course.route {
        write!(out, " (point {} of {})", route.index + 1, route.points)?;
        if let Some(millis) = route.activated {
            write!(out, ", activated {}", utc_text(millis))?;
        }
        if route.differs {
            write!(out, ", the saved route differs")?;
        }
    }
    if course.arrived {
        write!(out, ", arrived")?;
    }
    if course.restored {
        write!(out, ", restored")?;
    }
    let Some(values) = course.values else {
        return writeln!(out, ", no position");
    };
    write!(
        out,
        ", {:.0} m on {:03.0}, off {:.0} m",
        values.distance,
        values.bearing.degrees(),
        values.cross_track
    )?;
    match values.steer {
        Some(SteerTo::Port) => write!(out, " steer port")?,
        Some(SteerTo::Starboard) => write!(out, " steer starboard")?,
        None => {}
    }
    match values.time_to_go {
        Some(seconds) => writeln!(out, ", {:.0} min to go", seconds / 60.0),
        None => writeln!(out),
    }
}

/// One line for each point ahead (SPEC-0173).
///
/// # Errors
///
/// What `out` says when it cannot be written to.
pub fn write_arrivals(out: &mut impl Write, arrivals: &Arrivals) -> io::Result<()> {
    for (number, point) in (1..).zip(&arrivals.points) {
        // A name is the user's or a file's: it must not forge or corrupt a line.
        let name: String = point.name.chars().filter(|c| !c.is_control()).collect();
        match name.as_str() {
            "" => write!(out, "eta point {number}: ")?,
            name => write!(out, "eta {name}: ")?,
        }
        let Some(distance) = point.distance else {
            writeln!(out, "no position")?;
            continue;
        };
        write!(out, "{distance:.0} m, ")?;
        match (point.at, point.seconds) {
            (Some(at), _) => {
                write!(out, "{}", utc_text(at))?;
                if let Some(there) = &point.local {
                    let time = crate::time::written(there.local_millis);
                    write!(out, ", {time} {}", offset_label(there.offset))?;
                }
                writeln!(out)?;
            }
            (None, Some(seconds)) => writeln!(out, "in {:.0} min", seconds / 60.0)?,
            (None, None) => writeln!(out, "no estimate")?,
        }
    }
    Ok(())
}

/// The anchor watch, if there is one (SPEC-0106).
///
/// # Errors
///
/// What `out` says when it cannot be written to.
pub fn write_anchor(out: &mut impl Write, view: &View) -> io::Result<()> {
    let Some(watch) = view.anchor() else {
        return Ok(());
    };
    write!(
        out,
        "anchor {:.6} {:.6} radius {:.0} m, ",
        watch.anchor.latitude_degrees(),
        watch.anchor.longitude_degrees(),
        watch.radius
    )?;
    if let Some(sector) = watch.sector {
        write!(
            out,
            "sector {:03.0} to {:03.0}, ",
            sector.from.to_degrees(),
            sector.to.to_degrees()
        )?;
    }
    match watch.distance {
        Some(distance) => writeln!(out, "distance {distance:.0} m"),
        None => writeln!(out, "no position"),
    }
}
