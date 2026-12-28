//! The settings of the app: every crate's definitions, and the saved files (SPEC-0076).

use std::io::ErrorKind;
use std::path::Path;

use crate::local_time::{self, Display};

use config::{DefinitionError, Layer, Registry, Settings, Value};
use navcore::collision::Limits;
use navcore::settings::{
    ALARM_CPA, ALARM_GUARD_RADIUS, ALARM_LOST_RANGE, ALARM_TCPA, DISPLAY_TIME_OFFSET,
    DISPLAY_TIME_ZONE,
};

/// Every definition of the app.
pub fn registry() -> Result<Registry, DefinitionError> {
    Registry::new(
        navcore::settings::DEFINITIONS
            .iter()
            .chain(crate::signal_k::DEFINITIONS)
            .copied(),
    )
}

#[cfg(test)]
/// The JSON Schema of a connection document (SPEC-0077).
pub fn connection_schema() -> String {
    crate::inputs::documents::DOCUMENT.schema()
}

#[cfg(test)]
/// The JSON Schema of a recording document (SPEC-0095).
pub fn recording_schema() -> String {
    crate::recording::documents::DOCUMENT.schema()
}

#[cfg(test)]
/// The JSON Schema of an action document (SPEC-0101).
pub fn action_schema() -> String {
    crate::actions::documents::DOCUMENT.schema()
}

#[cfg(test)]
/// The JSON Schema of a limit document (SPEC-0110).
pub fn limit_schema() -> String {
    crate::limits::DOCUMENT.schema()
}

#[cfg(test)]
/// The JSON Schema of a routing profile document (SPEC-0194).
pub fn routing_profile_schema() -> String {
    route::profile::DOCUMENT.schema()
}

#[cfg(test)]
/// The JSON Schema of the document of the anchor watch (SPEC-0106).
pub fn anchor_schema() -> String {
    crate::anchor::DOCUMENT.schema()
}

/// The values in force: the files of the data directory over the defaults.
pub fn load(registry: &Registry, directory: &Path) -> Result<Settings, String> {
    // A mistyped path would otherwise read as a directory with nothing saved.
    if !directory.is_dir() {
        return Err(format!(
            "--data-dir {}: not a directory",
            directory.display()
        ));
    }
    let mut saved = Vec::new();
    let mut problems = Vec::new();
    for section in registry.sections() {
        let path = directory.join(format!("{section}.toml"));
        read_section(&path, section, &mut saved, &mut problems);
    }
    let mut settings = registry.resolve(saved);
    settings.problems.splice(0..0, problems);
    Ok(settings)
}

/// The limits of the alarms as `alarm.toml` says now (SPEC-0108), and what is wrong with it. A
/// value that cannot be taken, or a file that cannot be read, leaves the one in force.
pub fn alarm_limits(
    registry: &Registry,
    directory: &Path,
    in_force: Limits,
) -> (Limits, Vec<String>) {
    let path = directory.join("alarm.toml");
    let found = match std::fs::read_to_string(&path) {
        // A file caught while it is being written: it says nothing yet.
        Ok(text) if text.trim().is_empty() => return (in_force, Vec::new()),
        Ok(text) => config::parse_section("alarm", &text),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(config::Section::default()),
        Err(error) => Err(error.to_string()),
    };
    let found = match found {
        Ok(found) => found,
        Err(why) => return (in_force, vec![format!("{}: {why}", path.display())]),
    };
    let written: Vec<String> = found.values.iter().map(|(key, _)| key.clone()).collect();
    let settings = registry.resolve(found.values);
    let mut problems = found.problems;
    problems.extend(settings.problems.iter().cloned());
    let number = |key: &str, held: Option<f64>| {
        // Written and not taken: the default is not what the skipper meant.
        let refused = |problem: &String| problem.split(':').next() == Some(key);
        match settings.get(key) {
            Some((Value::Number(number), Layer::Saved)) => Some(*number),
            _ if written.iter().any(|k| k == key) || problems.iter().any(refused) => held,
            Some((Value::Number(number), _)) => Some(*number),
            _ => None,
        }
    };
    let kept = |key, held: f64| number(key, Some(held)).unwrap_or(held);
    let limits = Limits {
        cpa: kept(ALARM_CPA, in_force.cpa),
        tcpa: kept(ALARM_TCPA, in_force.tcpa),
        lost_range: kept(ALARM_LOST_RANGE, in_force.lost_range),
        guard_radius: number(ALARM_GUARD_RADIUS, in_force.guard_radius),
    };
    (limits, problems)
}

/// The display zone as `display.toml` says now (SPEC-0155), and what is wrong with it. A value
/// that cannot be taken, or a file that cannot be read, leaves the one in force.
pub fn display_zone(
    registry: &Registry,
    directory: &Path,
    in_force: Display,
) -> (Display, Vec<String>) {
    let path = directory.join("display.toml");
    let found = match std::fs::read_to_string(&path) {
        // A file caught while it is being written: it says nothing yet.
        Ok(text) if text.trim().is_empty() => return (in_force, Vec::new()),
        Ok(text) => config::parse_section("display", &text),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(config::Section::default()),
        Err(error) => Err(error.to_string()),
    };
    let found = match found {
        Ok(found) => found,
        Err(why) => return (in_force, vec![format!("{}: {why}", path.display())]),
    };
    let written: Vec<String> = found.values.iter().map(|(key, _)| key.clone()).collect();
    let settings = registry.resolve(found.values);
    let mut problems = found.problems;
    problems.extend(settings.problems.iter().cloned());
    // Written and not taken: the default is not what the skipper meant.
    let kept = |key: &str| match settings.get(key) {
        Some((value, Layer::Saved)) => Some(value),
        Some((value, _))
            if !written.iter().any(|k| k == key)
                && !problems.iter().any(|p| p.split(':').next() == Some(key)) =>
        {
            Some(value)
        }
        _ => None,
    };
    let choice = match kept(DISPLAY_TIME_ZONE) {
        Some(Value::Text(text)) => local_time::choice(text),
        _ => in_force.choice,
    };
    let offset_minutes = match kept(DISPLAY_TIME_OFFSET) {
        Some(Value::Integer(minutes)) => *minutes,
        _ => in_force.offset_minutes,
    };
    let display = Display {
        choice,
        offset_minutes,
    };
    (display, problems)
}

/// The values of one file. A file that is not there has none.
fn read_section(
    path: &Path,
    section: &str,
    saved: &mut Vec<(String, Value)>,
    problems: &mut Vec<String>,
) {
    let read = match std::fs::read_to_string(path) {
        Ok(text) => config::parse_section(section, &text),
        Err(error) if error.kind() == ErrorKind::NotFound => return,
        Err(error) => Err(error.to_string()),
    };
    match read {
        Ok(found) => {
            saved.extend(found.values);
            problems.extend(found.problems);
        }
        Err(why) => problems.push(format!("{}: {why}", path.display())),
    }
}

#[cfg(test)]
mod tests;
