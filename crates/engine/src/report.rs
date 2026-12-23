//! The store's values as lines of text (SPEC-0051, criterion 12).

use std::io::{self, Write};

use ingest::mapping::ROWS;
use navcore::store::{Freshness, Key, Monotonic, Snapshot, SourceHealth, Value};

/// One line for each path of the mapping that has a value: the selected one, or else the newest,
/// marked as not live.
///
/// # Errors
///
/// What `out` says when it cannot be written to.
pub fn write_values(out: &mut impl Write, snapshot: &Snapshot, now: Monotonic) -> io::Result<()> {
    let mut paths: Vec<&str> = ROWS.iter().map(|row| row.path).collect();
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

#[cfg(test)]
mod tests;
