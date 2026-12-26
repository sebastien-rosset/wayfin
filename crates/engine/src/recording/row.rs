//! One row of a track recording (SPEC-0095, criterion 6): the live values of the own boat at one moment. Pure.

use std::time::Duration;

use engine_api::{Freshness, Key, Monotonic, Quality, SourceHealth, SourceId, Value};
use ingest::mapping::{Origin, source_prefixes};
use navcore::store::Snapshot;

use engine_api::{utc_millis, utc_text};

/// The path that is read from the received course, not from a path of the store.
const CROSS_TRACK: &str = "navigation.courseRhumbline.crossTrackError";
const POSITION: &str = "navigation.position";

/// The first line of a file with these columns. SI units; a position in degrees.
pub fn header(paths: &[String]) -> String {
    let mut columns = vec!["time".to_owned()];
    for path in paths {
        if path == POSITION {
            columns.push(format!("{path}.latitude"));
            columns.push(format!("{path}.longitude"));
        } else {
            columns.push(path.clone());
        }
    }
    columns.join(",")
}

/// The row at `now`, which is `wall` since 1970, with the values of the connections in `from`, or of
/// any. A value that is not live, or not good, is an empty cell; `None` when every cell is empty.
pub fn row(
    snapshot: &Snapshot,
    now: Monotonic,
    wall: Duration,
    paths: &[String],
    from: Option<&[String]>,
) -> Option<String> {
    let prefixes: Option<Vec<String>> = from.map(|names| {
        names
            .iter()
            .flat_map(|name| source_prefixes(&Origin::new(name)))
            .collect()
    });
    let chosen = |source: &SourceId| {
        prefixes
            .as_ref()
            .is_none_or(|all| all.iter().any(|p| source.as_str().starts_with(p.as_str())))
    };
    let millis = i64::try_from(wall.as_secs()).ok()?.checked_mul(1000)?;
    let mut cells = vec![time_text(millis)];
    let mut live = false;
    for path in paths {
        let width = if path == POSITION { 2 } else { 1 };
        let found = if path == CROSS_TRACK {
            // The preferred sender first: the first of a chosen connection that says one.
            snapshot
                .received_courses(now)
                .into_iter()
                .filter_map(|course| course.cross_track_error)
                .filter(|part| chosen(&part.source))
                .find_map(|part| part.value.signed())
                .map(|metres| vec![format!("{metres:.4}")])
        } else {
            value(snapshot, now, path, &chosen).and_then(written)
        };
        match found {
            Some(found) if found.len() == width => {
                live = true;
                cells.extend(found);
            }
            _ => cells.extend(std::iter::repeat_n(String::new(), width)),
        }
    }
    live.then(|| cells.join(","))
}

/// The live, good value of a path: the selected one if it is of a chosen connection, else the newest
/// of one that is.
fn value(
    snapshot: &Snapshot,
    now: Monotonic,
    path: &str,
    chosen: &impl Fn(&SourceId) -> bool,
) -> Option<Value> {
    let key = Key::own(path).ok()?;
    snapshot
        .sources(&key, now)
        .into_iter()
        .filter(|source| source.health == SourceHealth::Good && chosen(&source.source))
        .filter_map(|source| Some((source.selected, source.reading?)))
        .filter(|(_, reading)| {
            reading.freshness == Freshness::Fresh && reading.quality == Quality::Good
        })
        .max_by_key(|(selected, reading)| (*selected, reading.received))
        .map(|(_, reading)| reading.value)
}

fn written(value: Value) -> Option<Vec<String>> {
    Some(match value {
        Value::Number(number) => vec![format!("{number:.4}")],
        Value::Code(code) => vec![code.into_owned()],
        Value::Time(time) => vec![time_text(time)],
        Value::Position(position) => vec![
            format!("{:.6}", position.latitude_degrees()),
            format!("{:.6}", position.longitude_degrees()),
        ],
    })
}

/// A row with its time moved by `shift` milliseconds (SPEC-0156), to the whole second as rows are
/// written; `None` for a line that is not a row.
pub(crate) fn retimed(row: &str, shift: i64) -> Option<String> {
    let (time, rest) = row.split_once(',')?;
    let moved = utc_millis(time)?.saturating_add(shift);
    let whole = moved.saturating_sub(moved.rem_euclid(1000));
    Some(format!("{},{rest}", time_text(whole)))
}

/// UTC, without the milliseconds when there are none.
fn time_text(milliseconds: i64) -> String {
    utc_text(milliseconds).replace(".000Z", "Z")
}

#[cfg(test)]
mod tests;
