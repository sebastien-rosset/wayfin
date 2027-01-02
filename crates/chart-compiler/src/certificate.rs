//! Installing and reading the certificate that signatures lead to (SPEC-0213).

use std::fs::File;
use std::io::{Read as _, Write as _};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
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
    if !signature::installed(&bytes).is_some_and(|certificate| certificate.checks_s100()) {
        return Err(CertificateError::NotACertificate(
            "its key is not one that checks S-100 signatures (P-384)".into(),
        ));
    }
    let store = |error: std::io::Error| CertificateError::Store(error.to_string());
    crate::private_directory(data).map_err(store)?;
    replace(data, &bytes).map_err(store)?;
    Ok(read)
}

/// Puts the bytes in place of the installed file, so that there is never half of one.
fn replace(data: &Path, bytes: &[u8]) -> std::io::Result<()> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    // A name of its own, so that no other installation writes into it.
    let new = data.join(format!("{INSTALLED}.{}-{n}.new", std::process::id()));
    let written = File::create_new(&new)
        .and_then(|mut file| file.write_all(bytes).and_then(|()| file.sync_all()))
        .and_then(|()| std::fs::rename(&new, data.join(INSTALLED)));
    if written.is_err() {
        // What could not be written or moved is not left behind.
        let _ = std::fs::remove_file(&new);
    }
    written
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
        expired: past(read.until(), now),
    })
}

/// Whether the day of `until` is past at `now`, both in seconds since 1970. By the day, as
/// `expires` says it: it is not past on its last day.
fn past(until: u64, now: u64) -> bool {
    now / 86_400 > until / 86_400
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_certificate_is_not_past_on_its_last_day() {
        // SPEC-0213, criterion 9.
        let day = 86_400;
        assert!(!past(10 * day, 10 * day + day - 1));
        assert!(past(10 * day, 11 * day));
    }
}
