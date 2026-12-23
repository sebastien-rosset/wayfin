//! The settings of the app: every crate's definitions, the saved files and `--set` (SPEC-0076).

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use config::{DefinitionError, Registry, Settings, Value};

/// Every definition of the app.
pub fn registry() -> Result<Registry, DefinitionError> {
    Registry::new(navcore::settings::DEFINITIONS.iter().copied())
}

/// The JSON Schema of a connection document (SPEC-0077).
pub fn connection_schema() -> String {
    crate::inputs::documents::DOCUMENT.schema()
}

/// The settings arguments.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Arguments {
    /// `--data-dir PATH`.
    pub data_dir: Option<PathBuf>,
    /// Each `--set key=value`.
    pub overrides: Vec<(String, String)>,
    /// The other arguments.
    pub rest: Vec<String>,
}

/// Takes the settings arguments out.
pub fn split(arguments: &[String]) -> Result<Arguments, String> {
    let mut found = Arguments::default();
    let mut left = arguments.iter();
    while let Some(argument) = left.next() {
        match argument.as_str() {
            "--data-dir" => {
                let path = left.next().ok_or("--data-dir needs a directory")?;
                if found.data_dir.replace(path.into()).is_some() {
                    return Err("--data-dir is given twice".to_owned());
                }
            }
            "--set" => {
                let (key, value) = left
                    .next()
                    .and_then(|set| set.split_once('='))
                    .ok_or("--set needs key=value")?;
                found.overrides.push((key.to_owned(), value.to_owned()));
            }
            _ => found.rest.push(argument.clone()),
        }
    }
    Ok(found)
}

/// The values in force: the files of the data directory, if any, and the overrides.
pub fn load(registry: &Registry, arguments: &Arguments) -> Result<Settings, String> {
    let mut saved = Vec::new();
    let mut problems = Vec::new();
    if let Some(directory) = &arguments.data_dir {
        // A mistyped path would otherwise read as a directory with nothing saved.
        if !directory.is_dir() {
            return Err(format!(
                "--data-dir {}: not a directory",
                directory.display()
            ));
        }
        for section in registry.sections() {
            let path = directory.join(format!("{section}.toml"));
            read_section(&path, section, &mut saved, &mut problems);
        }
    }
    let mut settings = registry.resolve(saved, arguments.overrides.iter().cloned())?;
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
