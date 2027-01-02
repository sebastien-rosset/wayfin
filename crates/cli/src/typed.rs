//! What is typed while the engine runs: taking an alert (SPEC-0104), the anchor watch
//! (SPEC-0106) and the active course (SPEC-0143).

use std::io::{self, BufRead, Read};
use std::sync::mpsc::{self, Receiver};

use engine_api::{
    AlertId, AnchorRefused, AnchorSector, ArrivalTimes, ArrivalsRefused, CoursePoint,
    CourseRefused, Id, NotAcknowledged, NotEnded, NotRaised, NotSilenced, Placed, Position, Safety,
};

/// Speeds are typed in knots; the engine takes metres a second.
pub(crate) const METRES_A_SECOND_A_KNOT: f64 = 1852.0 / 3600.0;

/// The longest line that is looked at; a command is a word and a number.
const MAX_LINE: u64 = 80;

/// The most lines that wait to be done, and that are done at one look, so that input that never
/// stops holds up neither the printing nor the memory.
pub const AT_ONCE: usize = 16;

/// The lines typed on the input, until it ends; then there are no more, and nothing else changes.
pub fn lines() -> Receiver<String> {
    let (sender, lines) = mpsc::sync_channel(AT_ONCE);
    std::thread::spawn(move || {
        let mut input = io::stdin().lock();
        while let Ok(Some(line)) = next_line(&mut input) {
            if sender.send(line).is_err() {
                break;
            }
        }
    });
    lines
}

/// The next line, whatever its bytes; `None` at the end. A line that is too long is cut, and marked
/// so that it is no command.
fn next_line(input: &mut impl BufRead) -> io::Result<Option<String>> {
    let mut line = Vec::new();
    if input.take(MAX_LINE + 1).read_until(b'\n', &mut line)? == 0 {
        return Ok(None);
    }
    let cut = line.len() as u64 > MAX_LINE && !line.ends_with(b"\n");
    if cut {
        input.skip_until(b'\n')?;
    }
    let mut line = String::from_utf8_lossy(&line)
        .trim_end_matches(['\r', '\n'])
        .to_owned();
    if cut {
        line.push_str("...");
    }
    Ok(Some(line))
}

const COMMANDS: &str = "ack N, silence N, mob, end N, anchor RADIUS [LATITUDE LONGITUDE], anchor radius METRES, anchor sector FROM TO, anchor sector off, anchor suggest RODE [DEPTH], anchor off, goto LATITUDE LONGITUDE, goto off, follow ROUTE, next, previous, apply and eta [KNOTS]";

/// What `eta` or `eta KNOTS` prints (SPEC-0173); `None` for any other line.
///
/// # Errors
///
/// The line to print: why nothing is answered.
pub fn eta(times: &impl ArrivalTimes, line: &str) -> Option<Result<String, String>> {
    let mut words = line.split_whitespace();
    if words.next() != Some("eta") {
        return None;
    }
    let unknown = || format!("not a command: {line}; the commands are {COMMANDS}");
    let speed = match (words.next(), words.next()) {
        (None, _) => Ok(None),
        (Some(knots), None) => knots
            .parse::<f64>()
            .map(|knots| Some(knots * METRES_A_SECOND_A_KNOT))
            .map_err(|_| unknown()),
        _ => Err(unknown()),
    };
    Some(speed.and_then(|speed| {
        let arrivals = times.course_arrivals(speed).map_err(|why| {
            let why = match why {
                ArrivalsRefused::Time(why) => why.to_string(),
                ArrivalsRefused::NoCourse => "there is no course".to_owned(),
                ArrivalsRefused::UnknownRoute => "there is no such route".to_owned(),
                ArrivalsRefused::Speed => "the speed is from 0.5 to 97 knots".to_owned(),
                ArrivalsRefused::TooMany => "more times than one question may name".to_owned(),
                ArrivalsRefused::Library(why) => format!("the library cannot be read: {why}"),
                ArrivalsRefused::EngineStopped => "the engine stopped".to_owned(),
            };
            format!("{line}: {why}")
        })?;
        let mut printed = Vec::new();
        crate::report::write_arrivals(&mut printed, &arrivals)
            .map_err(|error| error.to_string())?;
        Ok(String::from_utf8_lossy(&printed).into_owned())
    }))
}

/// Does what a typed line says, or says why not. What is to be said of what was done is returned.
///
/// # Errors
///
/// The line to print: why nothing was done.
pub fn take(safety: &impl Safety, line: &str) -> Result<Option<String>, String> {
    let words: Vec<&str> = line.split_whitespace().collect();
    let unknown = || format!("not a command: {line}; the commands are {COMMANDS}");
    let refused = |why: &str| format!("{line}: {why}");
    let number = |word: &str| word.parse::<f64>().map_err(|_| unknown());
    let alert = |word: &str| word.parse().map(AlertId).map_err(|_| unknown());
    match words.as_slice() {
        ["ack", id] => safety.acknowledge(alert(id)?).map_err(|why| {
            refused(match why {
                NotAcknowledged::NoSuchAlert => "no such alert",
                NotAcknowledged::Already => "already acknowledged",
                NotAcknowledged::EngineStopped => "the engine stopped",
            })
        }),
        ["silence", id] => safety.silence(alert(id)?).map_err(|why| {
            refused(match why {
                NotSilenced::NoSuchAlert => "no such alert",
                NotSilenced::Acknowledged => "already acknowledged",
                NotSilenced::Ended => "it has ended",
                NotSilenced::EngineStopped => "the engine stopped",
            })
        }),
        ["mob"] => safety.raise_mob().map_err(|why| {
            refused(match why {
                NotRaised::Already => "the man overboard alarm is already on",
                NotRaised::NoRoom => "there is no room for another alert",
                NotRaised::EngineStopped => "the engine stopped",
            })
        }),
        ["end", id] => safety.end_alert(alert(id)?).map_err(|why| {
            refused(match why {
                NotEnded::NoSuchAlert => "no such alert",
                NotEnded::NotByHand => "it ends by itself",
                NotEnded::Already => "it has ended",
                NotEnded::EngineStopped => "the engine stopped",
            })
        }),
        ["goto", "off"] => safety
            .stop_course()
            .map_err(|why| refused(&course_words(&why))),
        ["goto", latitude, longitude] => {
            let position = Position::from_degrees(number(latitude)?, number(longitude)?)
                .map_err(|_| refused("not a position"))?;
            let to = CoursePoint {
                position,
                name: String::new(),
            };
            safety.go_to(to).map_err(|why| refused(&course_words(&why)))
        }
        ["follow", route] => {
            let route = Id::parse(route).ok_or_else(|| refused("not the id of a route"))?;
            safety
                .follow(&route, false, 0)
                .map_err(|why| refused(&course_words(&why)))
        }
        ["next"] => safety
            .next_point()
            .map_err(|why| refused(&course_words(&why))),
        ["previous"] => safety
            .previous_point()
            .map_err(|why| refused(&course_words(&why))),
        ["apply"] => safety
            .apply_route_changes()
            .map_err(|why| refused(&course_words(&why))),
        ["anchor", "off"] => safety
            .stop_anchor()
            .map_err(|why| refused(&anchor_words(&why))),
        ["anchor", "radius", radius] => safety
            .set_anchor_radius(number(radius)?)
            .map_err(|why| refused(&anchor_words(&why))),
        ["anchor", "sector", "off"] => safety
            .set_anchor_sector(None)
            .map_err(|why| refused(&anchor_words(&why))),
        ["anchor", "sector", from, to] => safety
            .set_anchor_sector(Some(AnchorSector {
                from: number(from)?.to_radians(),
                to: number(to)?.to_radians(),
            }))
            .map_err(|why| refused(&anchor_words(&why))),
        ["anchor", "suggest", rode, rest @ ..] => {
            let depth = match rest {
                [] => None,
                [depth] => Some(number(depth)?),
                _ => return Err(unknown()),
            };
            let found = safety
                .suggest_anchor_radius(number(rode)?, depth)
                .map_err(|why| refused(&anchor_words(&why)))?;
            let bow = found.from_bow.map_or_else(
                || "the distance to the bow is not set".to_owned(),
                |metres| format!("{metres:.0} m from the bow"),
            );
            return Ok(Some(format!(
                "suggested radius {:.0} m, for {:.1} m of depth less a fall of {:.1} m, {bow}",
                found.radius, found.depth, found.fall
            )));
        }
        ["anchor", radius, rest @ ..] => {
            let radius = number(radius)?;
            let position = match rest {
                [] => None,
                [latitude, longitude] => Some(
                    Position::from_degrees(number(latitude)?, number(longitude)?)
                        .map_err(|_| refused("not a position"))?,
                ),
                _ => return Err(unknown()),
            };
            let placed = safety
                .set_anchor(position, radius)
                .map_err(|why| refused(&anchor_words(&why)))?;
            return Ok((placed == Placed::AtAntenna).then(|| {
                "the anchor is at the antenna: the distance to the bow or the heading is not known"
                    .to_owned()
            }));
        }
        _ => Err(unknown()),
    }
    .map(|()| None)
}

fn course_words(why: &CourseRefused) -> String {
    match why {
        CourseRefused::NoPosition => "there is no position".to_owned(),
        CourseRefused::UnknownRoute => "there is no such route".to_owned(),
        CourseRefused::NoSuchPoint => "the route has no such point".to_owned(),
        CourseRefused::NotFollowing => "no route is being followed".to_owned(),
        CourseRefused::NotSaved(why) => format!("the course could not be saved: {why}"),
        CourseRefused::EngineStopped => "the engine stopped".to_owned(),
    }
}

fn anchor_words(why: &AnchorRefused) -> String {
    match why {
        AnchorRefused::Radius => "the radius is from 10 to 500 m".to_owned(),
        AnchorRefused::NoPosition => "there is no position to drop the anchor at".to_owned(),
        AnchorRefused::NotWatching => "there is no anchor watch".to_owned(),
        AnchorRefused::NotSaved(why) => format!("the watch could not be saved: {why}"),
        AnchorRefused::Sector => "a sector is from 10 to 350 degrees wide".to_owned(),
        AnchorRefused::NoDepth => "there is no depth: give one".to_owned(),
        AnchorRefused::Rode => "the rode is not longer than the depth".to_owned(),
        AnchorRefused::EngineStopped => "the engine stopped".to_owned(),
    }
}

#[cfg(test)]
mod tests;
