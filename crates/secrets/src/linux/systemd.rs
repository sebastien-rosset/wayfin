//! systemd's credential service (`io.systemd.Credentials`, systemd 256 and newer), asked over
//! Varlink for a credential of the engine's own user, which needs no privilege. The service
//! encrypts with the host key, and with a TPM too where there is one.

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::{Holder, Store, base64};

/// Where systemd listens.
pub(crate) const SOCKET: &str = "/run/systemd/io.systemd.Credentials";
/// A TPM can take some seconds.
const ANSWER_WITHIN: Duration = Duration::from_secs(30);
const LONGEST_REPLY: usize = 128 << 10;

/// The first 16 bytes of a blob say what sealed it (`src/shared/creds-util.h` of systemd). Only
/// those of a single user are taken, and each of them needs the host key.
const HOST_KEY: u128 = 0x55b9_ed1d_3859_4d43_a831_9d2e_bb33_2ac6;
const WITH_TPM: [u128; 2] = [
    0xef4a_c136_79a9_480e_a7db_6889_7f9f_165d,
    0xadbc_4ca3_efb6_4201_ba88_1b6f_2e40_95ea,
];

#[derive(Debug)]
pub(crate) struct Systemd {
    socket: PathBuf,
}

impl Systemd {
    pub(crate) fn at(socket: PathBuf) -> Self {
        Self { socket }
    }

    /// One call: the request and its answer each end with a zero byte.
    fn ask(&self, method: &str, parameters: &Value) -> Result<Vec<u8>, String> {
        let said = |error: std::io::Error| format!("the credential service: {error}");
        let mut stream = UnixStream::connect(&self.socket).map_err(said)?;
        stream
            .set_write_timeout(Some(ANSWER_WITHIN))
            .map_err(said)?;
        let mut request = json!({
            "method": format!("io.systemd.Credentials.{method}"),
            "parameters": parameters,
        })
        .to_string()
        .into_bytes();
        request.push(0);
        stream.write_all(&request).map_err(said)?;
        let until = Instant::now() + ANSWER_WITHIN;
        let mut reply = Vec::new();
        let mut part = [0; 4096];
        while reply.last() != Some(&0) {
            let left = until
                .checked_duration_since(Instant::now())
                .filter(|left| !left.is_zero())
                .ok_or("the credential service did not answer")?;
            stream.set_read_timeout(Some(left)).map_err(said)?;
            let read = stream.read(&mut part).map_err(said)?;
            if read == 0 || reply.len() + read > LONGEST_REPLY {
                return Err("the credential service cut its answer".to_owned());
            }
            reply.extend_from_slice(&part[..read]);
        }
        Ok(reply)
    }
}

/// The text of one parameter of an answer that is not an error.
fn parameter(reply: &[u8], name: &str) -> Result<String, String> {
    let nonsense = || "the credential service answered nonsense".to_owned();
    let reply = reply.strip_suffix(&[0]).ok_or_else(nonsense)?;
    let reply: Value = serde_json::from_slice(reply).map_err(|_| nonsense())?;
    if let Some(error) = reply.get("error") {
        return Err(format!("the credential service: {error}"));
    }
    reply
        .get("parameters")
        .and_then(|parameters| parameters.get(name))
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(nonsense)
}

/// What the answer to `Encrypt` holds: what holds the secret, and the blob to keep.
pub(crate) fn encrypted(reply: &[u8]) -> Result<(Holder, String), String> {
    let blob = parameter(reply, "blob")?;
    let bytes = base64::decode(&blob).ok_or("the blob is not base64")?;
    let sealed_by = bytes
        .first_chunk::<16>()
        .map(|id| u128::from_be_bytes(*id))
        .ok_or("the blob is cut short")?;
    let holder = match sealed_by {
        HOST_KEY => Holder::SystemdHostKey,
        id if WITH_TPM.contains(&id) => Holder::SystemdTpm,
        _ => return Err("the blob is not sealed by this computer for this user".to_owned()),
    };
    Ok((holder, blob))
}

/// What the answer to `Decrypt` holds.
pub(crate) fn decrypted(reply: &[u8]) -> Result<Vec<u8>, String> {
    base64::decode(&parameter(reply, "data")?).ok_or_else(|| "the data is not base64".to_owned())
}

impl Store for Systemd {
    fn holds(&self, holder: Holder) -> bool {
        matches!(holder, Holder::SystemdTpm | Holder::SystemdHostKey)
    }

    fn put(&self, name: &str, secret: &[u8]) -> Result<(Holder, String), String> {
        let parameters = json!({ "name": name, "data": base64::encode(secret), "scope": "user" });
        encrypted(&self.ask("Encrypt", &parameters)?)
    }

    fn get(&self, name: &str, _: Holder, record: &str) -> Result<Vec<u8>, String> {
        let parameters = json!({ "name": name, "blob": record, "scope": "user" });
        decrypted(&self.ask("Decrypt", &parameters)?)
    }

    /// The blob is all there is, and it goes with its record.
    fn remove(&self, _: &str, _: Holder, _: &str) -> Result<(), String> {
        Ok(())
    }
}
