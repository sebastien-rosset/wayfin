//! Installing and reading the certificate that signatures lead to (SPEC-0213).

use std::fs::File;
use std::io::Read as _;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use database::chart::civil;
use engine_api::{CertificateError, ChartCertificate};

use crate::s100::signature;

/// The certificate of the Scheme Administrator, in the data directory.
pub(crate) const INSTALLED: &str = "IHO.PEM";

/// More than a certificate file has, so that one that is longer is seen to be.
const LONGEST: u64 = 1 << 16;

/// The installed certificate, if one is.
///
/// # Errors
///
/// What is installed cannot be read or is not a certificate.
pub fn installed_certificate(data: &Path) -> Result<Option<ChartCertificate>, CertificateError> {
    match start(&data.join(INSTALLED)) {
        Ok(bytes) => told(&bytes).map(Some),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(CertificateError::Store(error.to_string())),
    }
}

/// Installs the certificate of the file, as the file is, in place of the one installed.
///
/// # Errors
///
/// The file is not a certificate, or the data directory cannot be written. The installed one is
/// then as it was.
pub fn install_certificate(file: &Path, data: &Path) -> Result<ChartCertificate, CertificateError> {
    let bytes =
        start(file).map_err(|error| CertificateError::NotACertificate(error.to_string()))?;
    let read = told(&bytes)?;
    let store = |error: std::io::Error| CertificateError::Store(error.to_string());
    std::fs::create_dir_all(data).map_err(store)?;
    // Written beside it and moved over it, so that there is never half of one.
    let new = data.join(format!("{INSTALLED}.new"));
    std::fs::write(&new, &bytes).map_err(store)?;
    std::fs::rename(&new, data.join(INSTALLED)).map_err(store)?;
    Ok(read)
}

fn start(file: &Path) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    File::open(file)?.take(LONGEST).read_to_end(&mut bytes)?;
    Ok(bytes)
}

fn told(bytes: &[u8]) -> Result<ChartCertificate, CertificateError> {
    let read = signature::installed(bytes).ok_or_else(|| {
        CertificateError::NotACertificate("it is not an X.509 certificate".into())
    })?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    Ok(ChartCertificate {
        subject: read.subject().to_owned(),
        expires: civil(read.until() / 86_400),
        expired: now > read.until(),
    })
}
