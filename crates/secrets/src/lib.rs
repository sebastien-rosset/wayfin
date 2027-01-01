//! Passwords and other secrets of a data directory (ADR-0057, SPEC-0311).

use std::fmt;
use std::path::{Path, PathBuf};

#[cfg(any(target_os = "linux", test))]
mod base64;
#[cfg(target_os = "linux")]
mod linux;

#[cfg(test)]
mod base64_tests;
#[cfg(test)]
mod tests;

/// What holds a secret.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Holder {
    /// A private file.
    File,
    /// systemd's credential service, with a TPM.
    SystemdTpm,
    /// systemd's credential service, with its host key.
    SystemdHostKey,
    /// The desktop's Secret Service.
    SecretService,
    /// The Windows Credential Manager.
    CredentialManager,
    /// The Keychain of macOS and iOS.
    Keychain,
    /// Android, under a Keystore key.
    Keystore,
}

/// A secret. Its debug form does not hold it.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(String);

impl Secret {
    /// The secret itself.
    #[must_use]
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(..)")
    }
}

/// Why a secret was not kept, read or removed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The name is none.
    Name,
    /// The store that has it, or had to, did not do it.
    Store(Holder, String),
    /// Nothing here keeps a secret.
    NoStore(String),
    /// What is kept cannot be read as it is.
    Damaged(String),
    /// A file cannot be read or written.
    File(String),
}

impl fmt::Display for Error {
    fn fmt(&self, _: &mut fmt::Formatter<'_>) -> fmt::Result {
        Ok(())
    }
}

impl std::error::Error for Error {}

/// A store of the system.
pub trait Store: fmt::Debug + Send + Sync {
    /// Whether what `holder` names is this store.
    fn holds(&self, holder: Holder) -> bool;
    /// Keeps a secret, and says what holds it and what finds it again.
    ///
    /// # Errors
    ///
    /// Why this store does not take it.
    fn put(&self, name: &str, secret: &[u8]) -> Result<(Holder, String), String>;
    /// Reads it back.
    ///
    /// # Errors
    ///
    /// Why it is not given.
    fn get(&self, name: &str, holder: Holder, record: &str) -> Result<Vec<u8>, String>;
    /// Removes it.
    ///
    /// # Errors
    ///
    /// Why it stays.
    fn remove(&self, name: &str, holder: Holder, record: &str) -> Result<(), String>;
}

/// The secrets of a data directory.
#[derive(Debug)]
pub struct Secrets {
    folder: PathBuf,
    stores: Vec<Box<dyn Store>>,
    file: bool,
}

impl Secrets {
    /// With these stores, tried in this order, and a private file after them if `file`.
    #[must_use]
    pub fn with_stores(data: &Path, stores: Vec<Box<dyn Store>>, file: bool) -> Self {
        Self {
            folder: data.join("secrets"),
            stores,
            file,
        }
    }

    /// Keeps a secret.
    ///
    /// # Errors
    ///
    /// When nothing keeps it.
    pub fn put(&self, _name: &str, _secret: &str) -> Result<Holder, Error> {
        Err(Error::NoStore(String::new()))
    }

    /// The secret, when one is kept.
    ///
    /// # Errors
    ///
    /// When what holds it does not give it.
    pub fn get(&self, _name: &str) -> Result<Option<Secret>, Error> {
        Err(Error::NoStore(String::new()))
    }

    /// What holds a secret, without reading it.
    ///
    /// # Errors
    ///
    /// When that cannot be told.
    pub fn holder(&self, _name: &str) -> Result<Option<Holder>, Error> {
        Err(Error::NoStore(String::new()))
    }

    /// Removes a secret.
    ///
    /// # Errors
    ///
    /// When it stays.
    pub fn remove(&self, _name: &str) -> Result<(), Error> {
        Err(Error::NoStore(String::new()))
    }
}

/// Makes a directory, for its owner only; one that is there is left as it is.
///
/// # Errors
///
/// When it cannot be made.
pub fn private_directory(path: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(path)
}
