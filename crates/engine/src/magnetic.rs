//! The magnetic model in force (SPEC-0148).

use std::io::{ErrorKind, Read};
use std::path::Path;

use geodesy::magnetic::Model;

/// The file of a newer model in the data directory.
pub const FILE: &str = "WMM.COF";
/// More than any file of a degree 12 model.
const MOST_BYTES: u64 = 65_536;

/// Whether the model comes before the instruments, by the value of the setting.
pub fn model_first(source: Option<&str>) -> bool {
    source != Some("instruments")
}

/// The model to use: the file of the data directory when it reads and is no older than
/// `built_in`, else `built_in`. With what is wrong with a file that is not used.
pub fn load(directory: &Path, built_in: Option<Model>) -> (Option<Model>, Option<String>) {
    let mut bytes = Vec::new();
    let read = std::fs::File::open(directory.join(FILE))
        .and_then(|file| file.take(MOST_BYTES + 1).read_to_end(&mut bytes));
    let why = match read {
        Err(error) if error.kind() == ErrorKind::NotFound => return (built_in, None),
        Err(error) => error.to_string(),
        Ok(_) if bytes.len() as u64 > MOST_BYTES => "too long for a model".to_owned(),
        Ok(_) => match Model::read(&bytes) {
            Ok(found) => match &built_in {
                Some(own) if found.epoch() < own.epoch() => {
                    "older than the built-in model".to_owned()
                }
                _ => return (Some(found), None),
            },
            Err(error) => error.to_string(),
        },
    };
    (built_in, Some(format!("{FILE}: {why}")))
}

#[cfg(test)]
mod tests;
