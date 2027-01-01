//! Passwords and other secrets of a data directory (ADR-0057, SPEC-0311).

use std::fmt;
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};

#[cfg(any(target_os = "linux", test))]
mod base64;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(any(
    target_os = "windows",
    target_os = "macos",
    target_os = "ios",
    target_os = "android"
))]
mod system;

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

/// The word of each holder in a `.store` file.
const HOLDERS: [(Holder, &str); 7] = [
    (Holder::File, "file"),
    (Holder::SystemdTpm, "systemd-tpm"),
    (Holder::SystemdHostKey, "systemd-host-key"),
    (Holder::SecretService, "secret-service"),
    (Holder::CredentialManager, "credential-manager"),
    (Holder::Keychain, "keychain"),
    (Holder::Keystore, "keystore"),
];

impl Holder {
    fn word(self) -> &'static str {
        HOLDERS
            .iter()
            .find(|(holder, _)| *holder == self)
            .map_or("", |(_, word)| word)
    }
}

impl fmt::Display for Holder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::File => "a private file",
            Self::SystemdTpm => "systemd credentials with a TPM",
            Self::SystemdHostKey => "systemd credentials with the host key",
            Self::SecretService => "the desktop key ring",
            Self::CredentialManager => "the Windows Credential Manager",
            Self::Keychain => "the Keychain",
            Self::Keystore => "the Android Keystore",
        })
    }
}

/// The most bytes that are read of a secret or of its record.
const LONGEST: u64 = 64 << 10;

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
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Name => f.write_str("that is no name for a secret"),
            Self::Store(holder, why) => write!(f, "{holder} did not answer: {why}"),
            Self::NoStore(why) => write!(f, "nothing here keeps a secret: {why}"),
            Self::Damaged(file) => write!(f, "{file} is damaged"),
            Self::File(why) => write!(f, "the secret's file: {why}"),
        }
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
    data: PathBuf,
    folder: PathBuf,
    stores: Vec<Box<dyn Store>>,
    file: bool,
}

impl Secrets {
    /// With these stores, tried in this order, and a private file after them if `file`.
    #[must_use]
    pub fn with_stores(data: &Path, stores: Vec<Box<dyn Store>>, file: bool) -> Self {
        Self {
            data: data.to_owned(),
            folder: data.join("secrets"),
            stores,
            file,
        }
    }

    /// The secrets of a data directory, in this system's stores.
    #[must_use]
    pub fn new(data: &Path) -> Self {
        // A phone has its store, and a file of it would be copied to its backup.
        let file = !cfg!(any(target_os = "android", target_os = "ios"));
        Self::with_stores(data, system_stores(), file)
    }

    /// With no store of the system: every secret is a private file.
    #[must_use]
    pub fn private_files(data: &Path) -> Self {
        Self::with_stores(data, Vec::new(), true)
    }

    /// Keeps a secret, and says what holds it.
    ///
    /// # Errors
    ///
    /// When nothing keeps it.
    pub fn put(&self, name: &str, secret: &str) -> Result<Holder, Error> {
        let (file, record) = self.paths(name)?;
        // One that cannot be read is written over.
        let old = self.record(&record).unwrap_or_default();
        private_directory(&self.data)
            .and_then(|()| private_directory(&self.folder))
            .map_err(|error| failed(&error))?;
        let mut refused = Vec::new();
        for store in &self.stores {
            let (holder, found) = match store.put(name, secret.as_bytes()) {
                Ok(kept) => kept,
                Err(why) => {
                    refused.push(why);
                    continue;
                }
            };
            // A store is only relied on for what it gives back.
            match store.get(name, holder, &found) {
                Ok(given) if given == secret.as_bytes() => {}
                answer => {
                    let _ = store.remove(name, holder, &found);
                    refused.push(
                        answer
                            .err()
                            .unwrap_or_else(|| format!("{holder} gave back something else")),
                    );
                    continue;
                }
            }
            write_private(&record, &format!("{}\n{found}", holder.word()))
                .map_err(|error| failed(&error))?;
            remove_file(&file)?;
            remove_file(&part_of(&file))?;
            self.forget(name, old, Some(&found));
            return Ok(holder);
        }
        if !self.file {
            return Err(Error::NoStore(refused.join("; ")));
        }
        write_private(&file, secret).map_err(|error| failed(&error))?;
        remove_file(&record)?;
        self.forget(name, old, None);
        Ok(Holder::File)
    }

    /// The secret, when one is kept.
    ///
    /// # Errors
    ///
    /// When what holds it does not give it.
    pub fn get(&self, name: &str) -> Result<Option<Secret>, Error> {
        let (file, record) = self.paths(name)?;
        let bytes = match self.record(&record)? {
            Some((holder, found)) => self
                .store(holder)?
                .get(name, holder, &found)
                .map_err(|why| Error::Store(holder, why))?,
            None => match read(&file)? {
                Some(bytes) => bytes,
                None => return Ok(None),
            },
        };
        String::from_utf8(bytes)
            .map(|text| Some(Secret(text)))
            .map_err(|_| Error::Damaged(name.to_owned()))
    }

    /// What holds a secret, without reading it.
    ///
    /// # Errors
    ///
    /// When that cannot be told.
    pub fn holder(&self, name: &str) -> Result<Option<Holder>, Error> {
        let (file, record) = self.paths(name)?;
        if let Some((holder, _)) = self.record(&record)? {
            return Ok(Some(holder));
        }
        let there = file.try_exists().map_err(|error| failed(&error))?;
        Ok(there.then_some(Holder::File))
    }

    /// Removes a secret; one that is not there is removed already.
    ///
    /// # Errors
    ///
    /// When it stays.
    pub fn remove(&self, name: &str) -> Result<(), Error> {
        let (file, record) = self.paths(name)?;
        match self.record(&record) {
            // One of another computer, in a copied directory, has nothing here but its record.
            Ok(Some((holder, found))) => {
                if let Ok(store) = self.store(holder) {
                    store
                        .remove(name, holder, &found)
                        .map_err(|why| Error::Store(holder, why))?;
                }
            }
            // A record that says nothing leads nowhere, so it only has to go.
            Ok(None) | Err(Error::Damaged(_)) => {}
            Err(error) => return Err(error),
        }
        remove_file(&record)?;
        // What a write that a crash cut short left behind holds the secret too.
        remove_file(&part_of(&file))?;
        remove_file(&file)
    }

    fn paths(&self, name: &str) -> Result<(PathBuf, PathBuf), Error> {
        let named = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-';
        if name.is_empty() || !name.bytes().all(named) {
            return Err(Error::Name);
        }
        Ok((
            self.folder.join(name),
            self.folder.join(format!("{name}.store")),
        ))
    }

    fn record(&self, path: &Path) -> Result<Option<(Holder, String)>, Error> {
        let Some(bytes) = read(path)? else {
            return Ok(None);
        };
        stored(&bytes)
            .map(Some)
            .ok_or_else(|| Error::Damaged(path.display().to_string()))
    }

    fn store(&self, holder: Holder) -> Result<&dyn Store, Error> {
        self.stores
            .iter()
            .find(|store| store.holds(holder))
            .map(AsRef::as_ref)
            .ok_or_else(|| Error::Store(holder, "this computer does not have it".to_owned()))
    }

    /// Removes the item that held the old secret, if the new one is not in its place. It is
    /// replaced either way, so a store that does not answer now is left with it.
    fn forget(&self, name: &str, old: Option<(Holder, String)>, new: Option<&str>) {
        if let Some((holder, found)) = old
            && new != Some(found.as_str())
            && let Ok(store) = self.store(holder)
        {
            let _ = store.remove(name, holder, &found);
        }
    }
}

/// What a `.store` file says: the holder's word, and on the lines after it what finds the secret.
#[doc(hidden)]
#[must_use]
pub fn stored(bytes: &[u8]) -> Option<(Holder, String)> {
    let (word, found) = std::str::from_utf8(bytes).ok()?.split_once('\n')?;
    let (holder, _) = HOLDERS
        .iter()
        .find(|(holder, known)| *known == word && *holder != Holder::File)?;
    Some((*holder, found.to_owned()))
}

/// Reads any bytes as an answer of the credential service, for the fuzz target.
#[cfg(target_os = "linux")]
#[doc(hidden)]
pub fn fuzz_reply(bytes: &[u8]) {
    let _ = linux::systemd::encrypted(bytes);
    let _ = linux::systemd::decrypted(bytes);
}

#[cfg(target_os = "linux")]
fn system_stores() -> Vec<Box<dyn Store>> {
    linux::stores()
}

#[cfg(any(
    target_os = "windows",
    target_os = "macos",
    target_os = "ios",
    target_os = "android"
))]
fn system_stores() -> Vec<Box<dyn Store>> {
    system::stores()
}

#[cfg(not(any(
    target_os = "linux",
    target_os = "windows",
    target_os = "macos",
    target_os = "ios",
    target_os = "android"
)))]
fn system_stores() -> Vec<Box<dyn Store>> {
    Vec::new()
}

/// A name for a new item of a store, apart from the items of other data directories. It is no
/// secret and need not be hard to guess.
#[cfg(any(
    target_os = "linux",
    target_os = "windows",
    target_os = "macos",
    target_os = "ios",
    target_os = "android"
))]
fn identifier(name: &str) -> String {
    use std::hash::{BuildHasher as _, RandomState};
    let random = || RandomState::new().hash_one(std::process::id());
    format!("{name}-{:016x}{:016x}", random(), random())
}

fn failed(error: &std::io::Error) -> Error {
    Error::File(error.to_string())
}

fn read(path: &Path) -> Result<Option<Vec<u8>>, Error> {
    let file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(failed(&error)),
    };
    let mut bytes = Vec::new();
    file.take(LONGEST)
        .read_to_end(&mut bytes)
        .map_err(|error| failed(&error))?;
    Ok(Some(bytes))
}

/// Writes a file that only its owner reads, so that a crash leaves the old one or the new one.
fn write_private(path: &Path, text: &str) -> std::io::Result<()> {
    let mut options = std::fs::File::options();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let part = part_of(path);
    // One left behind keeps its old permissions, so it is made anew.
    match std::fs::remove_file(&part) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    let mut file = options.open(&part)?;
    let written = file
        .write_all(text.as_bytes())
        .and_then(|()| file.sync_all())
        .and_then(|()| std::fs::rename(&part, path));
    if written.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    written
}

/// Where a file is written before it takes its place.
fn part_of(path: &Path) -> PathBuf {
    let mut part = path.as_os_str().to_owned();
    part.push(".part");
    PathBuf::from(part)
}

fn remove_file(path: &Path) -> Result<(), Error> {
    match std::fs::remove_file(path) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(failed(&error)),
        _ => Ok(()),
    }
}

/// Makes a directory, for its owner only; one that is there is left as it is.
///
/// # Errors
///
/// When it cannot be made.
pub fn private_directory(path: &Path) -> std::io::Result<()> {
    if path.is_dir() {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    #[cfg(unix)]
    let make = {
        use std::os::unix::fs::DirBuilderExt;
        let mut make = std::fs::DirBuilder::new();
        make.mode(0o700);
        make
    };
    #[cfg(not(unix))]
    let make = std::fs::DirBuilder::new();
    match make.create(path) {
        Err(error) if !path.is_dir() => Err(error),
        _ => Ok(()),
    }
}
