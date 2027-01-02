//! The settings of the app: every crate's definitions, and the saved files (SPEC-0076).

use std::io::ErrorKind;
use std::path::Path;
use std::time::Duration;

use crate::local_time::{self, Display};

use config::Definition;
use config::{DefinitionError, Layer, Registry, Settings, Value};
use navcore::alerts::Times;
use navcore::collision::Limits;
use navcore::settings::{
    ALARM_CPA, ALARM_ESCALATION, ALARM_GUARD_RADIUS, ALARM_LOST_RANGE, ALARM_SILENCE, ALARM_TCPA,
    DISPLAY_TIME_OFFSET, DISPLAY_TIME_ZONE, DISPLAY_ZONE_NAME,
};

/// Every definition of the app, as declared.
pub(crate) fn definitions() -> Vec<Definition> {
    navcore::settings::DEFINITIONS
        .iter()
        .chain(crate::signal_k::DEFINITIONS)
        .chain(crate::watches::DEFINITIONS)
        .copied()
        .collect()
}

/// Every definition of the app.
pub fn registry() -> Result<Registry, DefinitionError> {
    Registry::new(definitions())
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
    let file = match AlarmFile::read(registry, directory) {
        Ok(Some(file)) => file,
        Ok(None) => return (in_force, Vec::new()),
        Err(why) => return (in_force, vec![why]),
    };
    let kept = |key, held: f64| file.number(key, Some(held)).unwrap_or(held);
    let limits = Limits {
        cpa: kept(ALARM_CPA, in_force.cpa),
        tcpa: kept(ALARM_TCPA, in_force.tcpa),
        lost_range: kept(ALARM_LOST_RANGE, in_force.lost_range),
        guard_radius: file.number(ALARM_GUARD_RADIUS, in_force.guard_radius),
    };
    (limits, file.problems)
}

/// The times of the alerts as `alarm.toml` says now (SPEC-0100). What is wrong with the file is
/// said by [`alarm_limits`].
pub fn alert_times(registry: &Registry, directory: &Path, in_force: Times) -> Times {
    let Ok(Some(file)) = AlarmFile::read(registry, directory) else {
        return in_force;
    };
    let kept = |key, held: Duration| {
        let seconds = file.number(key, Some(held.as_secs_f64()));
        seconds.map_or(held, Duration::from_secs_f64)
    };
    Times {
        silence: kept(ALARM_SILENCE, in_force.silence),
        escalate_after: kept(ALARM_ESCALATION, in_force.escalate_after),
    }
}

/// What `alarm.toml` holds.
struct AlarmFile {
    written: Vec<String>,
    settings: Settings,
    problems: Vec<String>,
}

impl AlarmFile {
    /// `None` for a file caught while it is being written, which says nothing yet.
    fn read(registry: &Registry, directory: &Path) -> Result<Option<Self>, String> {
        let path = directory.join("alarm.toml");
        let found = match std::fs::read_to_string(&path) {
            // A file caught while it is being written: it says nothing yet.
            Ok(text) if text.trim().is_empty() => return Ok(None),
            Ok(text) => config::parse_section("alarm", &text),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(config::Section::default()),
            Err(error) => Err(error.to_string()),
        };
        let found = found.map_err(|why| format!("{}: {why}", path.display()))?;
        let written: Vec<String> = found.values.iter().map(|(key, _)| key.clone()).collect();
        let settings = registry.resolve(found.values);
        let mut problems = found.problems;
        problems.extend(settings.problems.iter().cloned());
        Ok(Some(Self {
            written,
            settings,
            problems,
        }))
    }

    /// The number that counts for `key`: `held` when what is written cannot be taken.
    fn number(&self, key: &str, held: Option<f64>) -> Option<f64> {
        // Written and not taken: the default is not what the skipper meant.
        let refused = |problem: &String| problem.split(':').next() == Some(key);
        match self.settings.get(key) {
            Some((Value::Number(number), Layer::Saved)) => Some(*number),
            _ if self.written.iter().any(|k| k == key) || self.problems.iter().any(refused) => held,
            Some((Value::Number(number), _)) => Some(*number),
            _ => None,
        }
    }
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
    let zone_name = match kept(DISPLAY_ZONE_NAME) {
        Some(Value::Text(name)) => Some(name.clone()),
        // Taken out of the file: there is none.
        None if !written.iter().any(|k| k == DISPLAY_ZONE_NAME)
            && !problems
                .iter()
                .any(|p| p.split(':').next() == Some(DISPLAY_ZONE_NAME)) =>
        {
            None
        }
        _ => in_force.zone_name,
    };
    let display = Display {
        choice,
        offset_minutes,
        zone_name,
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
