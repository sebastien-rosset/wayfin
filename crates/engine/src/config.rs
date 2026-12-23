//! The settings of the app: every crate's definitions, the saved files and `--set` (SPEC-0076).

use std::path::PathBuf;

use config::{DefinitionError, Registry, Settings};

/// Every definition of the app.
pub fn registry() -> Result<Registry, DefinitionError> {
    Registry::new([])
}

/// The settings arguments.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Arguments {
    /// `--data-dir PATH`.
    pub data_dir: Option<PathBuf>,
    /// Each `--set key=value`.
    pub overrides: Vec<(String, String)>,
    /// The other arguments: the connections.
    pub rest: Vec<String>,
}

/// Takes the settings arguments out.
pub fn split(arguments: &[String]) -> Result<Arguments, String> {
    Ok(Arguments {
        rest: arguments.to_vec(),
        ..Arguments::default()
    })
}

/// The values in force: the files of the data directory, if any, and the overrides.
pub fn load(_registry: &Registry, _arguments: &Arguments) -> Result<Settings, String> {
    Ok(Settings::default())
}

#[cfg(test)]
mod tests;
