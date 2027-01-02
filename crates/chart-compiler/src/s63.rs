//! S-63, the protection of S-57 exchange sets (SPEC-0218): the system's credentials, the permits
//! installed in the data directory, and the opening of protected cell files.

mod cell;
pub(crate) mod products;
mod signature;

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{ErrorKind, Read as _};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use database::chart::{Charts, Protection, day_after};
use engine_api::{ChartPermit, PermitError, PermitImported, PermitState};
use flate2::Crc;
use secrets::{Holder, Secrets};

/// The name of the credentials among the secrets of the data directory (SPEC-0311).
const CREDENTIALS: &str = "s63";
/// The most bytes of the credentials: three short values and what the crew notes beside them.
const LONGEST_CREDENTIALS: usize = 4096;
/// The certificate of the Scheme Administrator, in the data directory.
const INSTALLED: &str = "IHO.CRT";
/// The folder of the received permit files, in the data directory.
const PERMITS: &str = "s63";
/// The most bytes of a permit file: some 40,000 records.
const LONGEST_PERMITS: usize = 1 << 22;
/// The days before its end from which a permit is said to be expiring (S-63 10.5.5).
const WARN: u64 = 30;

/// What makes this system known to resellers. It is not `Debug`: nothing may print it.
struct Credentials {
    m_id: [u8; 2],
    m_key: [u8; 5],
    hw_id: [u8; 5],
}

impl Credentials {
    /// The key of the cell keys: the hardware ID with its first byte after it.
    fn six(&self) -> [u8; 6] {
        let [a, b, c, d, e] = self.hw_id;
        [a, b, c, d, e, a]
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02X}")).collect()
}

fn unhex<const N: usize>(text: &[u8]) -> Option<[u8; N]> {
    if text.len() != 2 * N {
        return None;
    }
    let digit = |b: u8| {
        char::from(b)
            .to_digit(16)
            .and_then(|d| u8::try_from(d).ok())
    };
    let mut out = [0; N];
    for (byte, two) in out.iter_mut().zip(text.as_chunks::<2>().0) {
        *byte = digit(two[0])? << 4 | digit(two[1])?;
    }
    Some(out)
}

fn crc(bytes: &[u8]) -> [u8; 4] {
    let mut crc = Crc::new();
    crc.update(bytes);
    crc.sum().to_be_bytes()
}

/// The first bytes of a file, one more than `most` of a larger one.
fn start(path: &Path, most: usize) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    let most = u64::try_from(most).unwrap_or(u64::MAX).saturating_add(1);
    File::open(path)?.take(most).read_to_end(&mut bytes)?;
    Ok(bytes)
}

fn unread(error: &secrets::Error) -> PermitError {
    PermitError::Credentials(error.to_string())
}

fn credentials(data: &Path) -> Result<Option<Credentials>, PermitError> {
    Secrets::new(data)
        .get(CREDENTIALS)
        .map_err(|error| unread(&error))?
        .map(|text| parse(text.expose()))
        .transpose()
}

fn parse(text: &str) -> Result<Credentials, PermitError> {
    // The reasons name the key and never quote what is there.
    let wrong = |why: &str| PermitError::Credentials(why.to_owned());
    if text.len() > LONGEST_CREDENTIALS {
        return Err(wrong("too long to be credentials"));
    }
    let table: toml::Table = toml::from_str(text).map_err(|_| wrong("not TOML"))?;
    let value = |key: &str, length: usize, allowed: fn(&u8) -> bool| {
        table
            .get(key)
            .and_then(toml::Value::as_str)
            .map(|text| text.to_ascii_uppercase().into_bytes())
            .filter(|text| text.len() == length && text.iter().all(allowed))
            .ok_or_else(|| wrong(&format!("{key} is not {length} characters as it has to be")))
    };
    let five = |key| {
        value(key, 5, u8::is_ascii_hexdigit)
            .map(|text| <[u8; 5]>::try_from(text).unwrap_or_default())
    };
    Ok(Credentials {
        m_id: value("m_id", 2, u8::is_ascii_alphanumeric)
            .map(|text| <[u8; 2]>::try_from(text).unwrap_or_default())?,
        m_key: five("m_key")?,
        hw_id: five("hw_id")?,
    })
}

/// Keeps the credentials, given as TOML with `m_id`, `m_key` and `hw_id`, and says what holds
/// them.
///
/// # Errors
///
/// They are no credentials, or nothing keeps them.
pub fn set_credentials(secrets: &Secrets, text: &str) -> Result<Holder, PermitError> {
    parse(text)?;
    secrets
        .put(CREDENTIALS, text)
        .map_err(|error| unread(&error))
}

/// Removes the credentials.
///
/// # Errors
///
/// They stay.
pub fn remove_credentials(secrets: &Secrets) -> Result<(), PermitError> {
    secrets.remove(CREDENTIALS).map_err(|error| unread(&error))
}

/// The characters that a reseller knows this system by (S-63 4.2), or none without credentials.
///
/// # Errors
///
/// The credentials cannot be read.
pub fn user_permit(data: &Path) -> Result<Option<String>, PermitError> {
    let Some(ours) = credentials(data)? else {
        return Ok(None);
    };
    let Some(sealed) = cell::encrypt(&ours.m_key, &ours.hw_id) else {
        return Err(PermitError::Credentials(
            "the key cannot be used".to_owned(),
        ));
    };
    let sealed = hex(&sealed);
    Ok(Some(format!(
        "{sealed}{}{}",
        hex(&crc(sealed.as_bytes())),
        hex(&ours.m_id)
    )))
}

/// A permit for one cell from one data server.
#[derive(Clone)]
struct Permit {
    expires: (u16, u8, u8),
    /// Its own two, and those of the permits before it: files that the store kept were
    /// encrypted under them.
    keys: Vec<[u8; 5]>,
}

/// Reads any bytes as a permit file, for the fuzz target, as the system with these credentials.
/// The target brings them, so that no key is written into the program.
#[doc(hidden)]
pub fn fuzz_permits(bytes: &[u8], m_id: [u8; 2], m_key: [u8; 5], hw_id: [u8; 5]) {
    let ours = Credentials { m_id, m_key, hw_id };
    let _ = records(bytes, &ours);
}

/// Reads any bytes as a product listing, for the fuzz target.
#[doc(hidden)]
pub fn fuzz_products(bytes: &[u8]) {
    let _ = products::read(bytes);
}

/// Reads any bytes as a certificate, a signature file and a cell file, for the fuzz target.
#[doc(hidden)]
pub fn fuzz_protected(bytes: &[u8], rest: &[u8], cell_key: &[u8]) {
    let certificate = signature::certificate(bytes, 0);
    let _ = signature::holds(rest, bytes, certificate.as_ref());
    let _ = signature::holds(bytes, rest, None);
    let _ = cell::open(cell_key, bytes);
}

/// The installed permits, by cell and data server.
type Permits = BTreeMap<(String, String), Permit>;

/// A date written as `YYYYMMDD`.
fn date(text: &str) -> Option<(u16, u8, u8)> {
    if text.len() != 8 || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let date = (
        text.get(..4)?.parse().ok()?,
        text.get(4..6)?.parse().ok()?,
        text.get(6..)?.parse().ok()?,
    );
    ((1..=12).contains(&date.1) && (1..=31).contains(&date.2)).then_some(date)
}

/// One record of a permit file (S-63 4.3), checked against this system.
fn record(line: &str, ours: &Credentials) -> Result<((String, String), Permit), &'static str> {
    const FORM: &str = "not the form of a permit";
    const SUM: &str = "its checksum is not this system's";
    let mut fields = line.split(',');
    let permit = fields.next().unwrap_or_default();
    // The service level, the edition and then the data server.
    let server = fields.nth(2).unwrap_or_default().trim();
    if permit.len() != 64
        || !permit.bytes().all(|b| b.is_ascii_alphanumeric())
        || server.len() > 2
        || !server.bytes().all(|b| b.is_ascii_alphanumeric())
    {
        return Err(FORM);
    }
    let part = |from: usize, to: usize| permit.get(from..to).ok_or(FORM);
    let expires = date(part(8, 16)?).ok_or(FORM)?;
    let sum: [u8; 8] = unhex(part(48, 64)?.as_bytes()).ok_or(FORM)?;
    let six = ours.six();
    let expected = cell::encrypt(&six, &crc(part(0, 48)?.as_bytes()));
    if expected.as_deref() != Some(sum.as_slice()) {
        return Err(SUM);
    }
    let key = |from: usize| {
        let sealed: [u8; 8] = unhex(part(from, from + 16)?.as_bytes()).ok_or(FORM)?;
        cell::decrypt(&six, &sealed)
            .and_then(|key| <[u8; 5]>::try_from(key).ok())
            .ok_or(SUM)
    };
    let keys = vec![key(16)?, key(32)?];
    let name = part(0, 8)?.to_owned();
    Ok(((name, server.to_owned()), Permit { expires, keys }))
}

/// The records of a permit file, each read or refused; none if it is not one.
type Records = Vec<(String, Result<((String, String), Permit), &'static str>)>;

fn records(bytes: &[u8], ours: &Credentials) -> Option<Records> {
    if bytes.len() > LONGEST_PERMITS {
        return None;
    }
    let text = String::from_utf8_lossy(bytes);
    let mut lines = text.split(['\r', '\n']).map(str::trim);
    lines.by_ref().find(|line| *line == ":ENC")?;
    Some(
        lines
            .filter(|line| !line.is_empty() && !line.starts_with(':'))
            .map(|line| {
                let name = line.chars().take(8).collect();
                (name, record(line, ours))
            })
            .collect(),
    )
}

/// The received permit files, in the order they came.
fn received(data: &Path) -> Result<Vec<PathBuf>, PermitError> {
    let store = |error: std::io::Error| PermitError::Store(error.to_string());
    let entries = match std::fs::read_dir(data.join(PERMITS)) {
        Ok(entries) => entries,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(store(error)),
    };
    let mut files = entries
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<Result<Vec<_>, _>>()
        .map_err(store)?;
    files.sort();
    Ok(files)
}

fn installed(data: &Path, ours: &Credentials) -> Result<Permits, PermitError> {
    let mut permits = Permits::new();
    for file in received(data)? {
        let bytes = start(&file, LONGEST_PERMITS).map_err(|e| PermitError::Store(e.to_string()))?;
        let read = records(&bytes, ours).unwrap_or_default();
        for (cell, mut permit) in read.into_iter().filter_map(|(_, record)| record.ok()) {
            if let Some(before) = permits.get(&cell) {
                let older = before.keys.iter().filter(|key| !permit.keys.contains(key));
                let older: Vec<[u8; 5]> = older.copied().collect();
                permit.keys.extend(older);
            }
            permits.insert(cell, permit);
        }
    }
    Ok(permits)
}

fn state(expires: (u16, u8, u8)) -> PermitState {
    if expires < day_after(0) {
        PermitState::Expired
    } else if expires <= day_after(WARN) {
        PermitState::Expiring
    } else {
        PermitState::Valid
    }
}

/// Installs the records of a permit file, keeps the file as it came if it has one for this
/// system, and takes up the new days for the stored cells.
///
/// # Errors
///
/// There are no credentials, the file is not a permit file, or it cannot be kept.
pub fn add_permits(file: &Path, data: &Path) -> Result<Vec<PermitImported>, PermitError> {
    let store = |error: std::io::Error| PermitError::Store(error.to_string());
    let ours = credentials(data)?
        .ok_or_else(|| PermitError::Credentials("there are no credentials".to_owned()))?;
    let not_one = |why: &str| PermitError::NotAPermitFile(why.to_owned());
    let bytes = start(file, LONGEST_PERMITS).map_err(|error| not_one(&error.to_string()))?;
    let read = records(&bytes, &ours).ok_or_else(|| not_one("it has no list of permits"))?;
    if read.iter().any(|(_, record)| record.is_ok()) {
        let folder = data.join(PERMITS);
        crate::private_directory(&folder).map_err(store)?;
        let number = received(data)?
            .iter()
            .filter_map(|file| file.file_stem()?.to_str()?.parse::<u32>().ok())
            .max()
            .unwrap_or(0);
        let next = folder.join(format!("{:06}.txt", number.saturating_add(1)));
        std::fs::write(next, &bytes).map_err(store)?;
        renew(data, &installed(data, &ours)?)?;
    }
    Ok(read
        .into_iter()
        .map(|(cell, record)| PermitImported {
            cell,
            refused: record.err().map(str::to_owned),
        })
        .collect())
}

/// Takes up, for each stored protected cell, the day of its data server's permit.
fn renew(data: &Path, permits: &Permits) -> Result<(), PermitError> {
    let failed = |error| PermitError::Store(format!("{error:?}"));
    let mut charts = Charts::open(data).map_err(failed)?;
    for ((cell, server), permit) in permits {
        if charts
            .protection(cell)
            .map_err(failed)?
            .is_some_and(|held| held.server == *server)
        {
            let protection = Protection {
                server: server.clone(),
                expires: permit.expires,
            };
            charts.set_permit(cell, &protection).map_err(failed)?;
        }
    }
    Ok(())
}

/// The installed permits.
///
/// # Errors
///
/// What is installed cannot be read.
pub fn permits(data: &Path) -> Result<Vec<ChartPermit>, PermitError> {
    let Some(ours) = credentials(data)? else {
        return Ok(Vec::new());
    };
    Ok(installed(data, &ours)?
        .into_iter()
        .map(|((cell, server), permit)| ChartPermit {
            cell,
            server,
            expires: permit.expires,
            state: state(permit.expires),
        })
        .collect())
}

/// What opening protected cells takes, read once for a set.
pub(crate) struct Keys {
    /// None without credentials, or with ones that cannot be read.
    permits: Option<Permits>,
    /// The certificate: none installed, or one that is read, or one that is not one.
    administrator: Option<Option<signature::Administrator>>,
}

/// The most bytes of a signature file.
pub(crate) const LONGEST_SIGNATURE: usize = signature::LONGEST;

/// Why a protected file was not opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Refused {
    NoCredentials,
    NoPermit,
    Signature,
    Decrypt,
}

/// A protected file, opened.
pub(crate) struct Opened {
    pub(crate) plain: Vec<u8>,
    /// The permit that opened it.
    pub(crate) permit: Protection,
}

impl Keys {
    /// What the data directory has.
    pub(crate) fn read(data: &Path) -> Self {
        let permits = credentials(data)
            .ok()
            .flatten()
            .and_then(|ours| installed(data, &ours).ok());
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_secs());
        let administrator = match start(&data.join(INSTALLED), signature::LONGEST) {
            Ok(bytes) => Some(signature::certificate(&bytes, now)),
            Err(error) if error.kind() == ErrorKind::NotFound => None,
            // One that cannot be read is not one that was never installed.
            Err(_) => Some(None),
        };
        Self {
            permits,
            administrator,
        }
    }

    /// Whether who signed cannot be told.
    pub(crate) fn unverified(&self) -> bool {
        self.administrator.is_none()
    }

    /// Whether the installed certificate is past its date.
    pub(crate) fn expired_certificate(&self) -> bool {
        matches!(&self.administrator, Some(Some(one)) if one.expired)
    }

    /// Whether `signature` is one of the file, as far as it can be told.
    pub(crate) fn signed(&self, file: &[u8], signature: &[u8]) -> bool {
        match &self.administrator {
            None => signature::holds(file, signature, None),
            Some(Some(one)) => signature::holds(file, signature, Some(one)),
            Some(None) => false,
        }
    }

    /// The file of the cell under a key of one of its permits, the latest first.
    fn open(&self, name: &str, file: &[u8]) -> Result<Opened, Refused> {
        let permits = self.permits.as_ref().ok_or(Refused::NoCredentials)?;
        let mut ours: Vec<(&str, &Permit)> = permits
            .iter()
            .filter(|((cell, _), _)| cell == name)
            .map(|((_, server), permit)| (server.as_str(), permit))
            .collect();
        if ours.is_empty() {
            return Err(Refused::NoPermit);
        }
        ours.sort_by_key(|(_, permit)| std::cmp::Reverse(permit.expires));
        ours.into_iter()
            .find_map(|(server, permit)| {
                let plain = permit.keys.iter().find_map(|key| cell::open(key, file))?;
                Some(Opened {
                    plain,
                    permit: Protection {
                        server: server.to_owned(),
                        expires: permit.expires,
                    },
                })
            })
            .ok_or(Refused::Decrypt)
    }

    /// Checks the signature and then opens the file.
    pub(crate) fn take(
        &self,
        name: &str,
        file: &[u8],
        signature: &[u8],
    ) -> Result<Opened, Refused> {
        if self.permits.is_none() {
            return Err(Refused::NoCredentials);
        }
        if !self.signed(file, signature) {
            return Err(Refused::Signature);
        }
        self.open(name, file)
    }

    /// Opens a file that the store kept, whose signature was checked when it was taken.
    pub(crate) fn kept(&self, name: &str, file: &[u8]) -> Option<Vec<u8>> {
        self.open(name, file).ok().map(|opened| opened.plain)
    }
}
