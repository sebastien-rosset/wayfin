//! S-63, the protection of S-57 exchange sets (SPEC-0218).

use std::path::Path;

use engine_api::{ChartPermit, PermitError, PermitImported};

/// The characters that a reseller knows this system by, or none without credentials.
///
/// # Errors
///
/// The credentials cannot be read.
pub fn user_permit(_data: &Path) -> Result<Option<String>, PermitError> {
    Ok(None)
}

/// Installs the records of a permit file.
///
/// # Errors
///
/// There are no credentials, the file is not a permit file, or it cannot be kept.
pub fn add_permits(_file: &Path, _data: &Path) -> Result<Vec<PermitImported>, PermitError> {
    Ok(Vec::new())
}

/// The installed permits.
///
/// # Errors
///
/// What is installed cannot be read.
pub fn permits(_data: &Path) -> Result<Vec<ChartPermit>, PermitError> {
    Ok(Vec::new())
}
