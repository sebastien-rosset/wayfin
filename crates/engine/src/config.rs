//! The settings of the app: every crate's definitions, and the saved files (SPEC-0076).

use std::io::ErrorKind;
use std::path::Path;

use config::{DefinitionError, Registry, Settings, Value};

/// Every definition of the app.
pub fn registry() -> Result<Registry, DefinitionError> {
    Registry::new(navcore::settings::DEFINITIONS.iter().copied())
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
