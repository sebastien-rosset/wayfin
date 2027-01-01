//! The desktop's Secret Service (GNOME Keyring, KWallet), over the session bus.

use std::collections::HashMap;
use std::ffi::OsString;
use std::path::Path;
use std::time::Duration;

use dbus_secret_service::{EncryptionType, SecretService};

use crate::{Holder, Store, identifier};

/// Who an item is of, in the key ring.
const APPLICATION: &str = "navigation engine secrets";
/// How long a person has to unlock the key ring when a secret is given.
const UNLOCK_WITHIN: u64 = 60;
/// How long the session bus has to answer.
const ANSWER_WITHIN: Duration = Duration::from_secs(10);

#[derive(Debug)]
pub(crate) struct SecretServiceStore;

/// Whether the environment that `variable` reads names a session bus.
pub(crate) fn session_bus(variable: impl Fn(&str) -> Option<OsString>) -> bool {
    variable("DBUS_SESSION_BUS_ADDRESS").is_some_and(|bus| !bus.is_empty())
        || variable("XDG_RUNTIME_DIR").is_some_and(|folder| Path::new(&folder).join("bus").exists())
}

/// Connects to the key ring, giving a person so long to answer what it asks. A bus that does not
/// answer is given up on first: libdbus would wait for it for ever.
fn connect(prompt_seconds: u64) -> Result<SecretService, String> {
    if !session_bus(|name| std::env::var_os(name)) {
        return Err("there is no desktop session".to_owned());
    }
    // The bus is this user's own, so what is said on it needs no cipher of its own.
    let answering =
        SecretService::connect_with_connection_timeout(EncryptionType::Plain, ANSWER_WITHIN)
            .map_err(said)?;
    if prompt_seconds == 0 {
        // Nothing that is then asked of it prompts: reading never unlocks.
        return Ok(answering);
    }
    drop(answering);
    SecretService::connect_with_max_prompt_timeout(EncryptionType::Plain, prompt_seconds)
        .map_err(said)
}

fn said(error: dbus_secret_service::Error) -> String {
    format!("the key ring: {error}")
}

fn attributes(record: &str) -> HashMap<&str, &str> {
    HashMap::from([("application", APPLICATION), ("account", record)])
}

impl Store for SecretServiceStore {
    fn holds(&self, holder: Holder) -> bool {
        holder == Holder::SecretService
    }

    fn put(&self, name: &str, secret: &[u8]) -> Result<(Holder, String), String> {
        let service = connect(UNLOCK_WITHIN)?;
        let collection = service.get_default_collection().map_err(said)?;
        collection.ensure_unlocked().map_err(said)?;
        let record = identifier(name);
        collection
            .create_item(APPLICATION, attributes(&record), secret, true, "text/plain")
            .map_err(said)?;
        Ok((Holder::SecretService, record))
    }

    /// Nobody is asked to unlock: the engine may be reading with nobody there.
    fn get(&self, _: &str, _: Holder, record: &str) -> Result<Vec<u8>, String> {
        let service = connect(0)?;
        let found = service.search_items(attributes(record)).map_err(said)?;
        match (found.unlocked.first(), found.locked.is_empty()) {
            (Some(item), _) => item.get_secret().map_err(said),
            (None, false) => Err("the key ring is locked".to_owned()),
            (None, true) => Err("the key ring does not have it".to_owned()),
        }
    }

    fn remove(&self, _: &str, _: Holder, record: &str) -> Result<(), String> {
        let service = connect(UNLOCK_WITHIN)?;
        let found = service.search_items(attributes(record)).map_err(said)?;
        for item in found.unlocked.iter().chain(&found.locked) {
            item.delete().map_err(said)?;
        }
        Ok(())
    }
}
