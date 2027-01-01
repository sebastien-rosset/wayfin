//! The store of Windows, macOS, iOS and Android, each through its `keyring-core` crate
//! (SPEC-0311, criterion 12). CI has none of them, so each is tried by hand on a device.

use std::collections::HashMap;
use std::sync::Arc;

use keyring_core::api::CredentialStoreApi;
use keyring_core::{Entry, Error};

use crate::{Holder, Store, identifier};

/// Who an item is of, in the system's store.
const SERVICE: &str = "navigation engine secrets";

#[cfg(target_os = "windows")]
mod platform {
    use super::{Arc, CredentialStoreApi, HashMap, Holder};

    pub(super) const HOLDER: Holder = Holder::CredentialManager;

    pub(super) fn open() -> keyring_core::Result<Arc<impl CredentialStoreApi>> {
        windows_native_keyring_store::Store::new()
    }

    /// Not carried to other computers of a domain profile.
    pub(super) fn modifiers() -> Option<HashMap<&'static str, &'static str>> {
        Some(HashMap::from([("persistence", "Local")]))
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use super::{Arc, CredentialStoreApi, HashMap, Holder};

    pub(super) const HOLDER: Holder = Holder::Keychain;

    pub(super) fn open() -> keyring_core::Result<Arc<impl CredentialStoreApi>> {
        apple_native_keyring_store::keychain::Store::new()
    }

    pub(super) fn modifiers() -> Option<HashMap<&'static str, &'static str>> {
        None
    }
}

#[cfg(target_os = "ios")]
mod platform {
    use super::{Arc, CredentialStoreApi, HashMap, Holder};

    pub(super) const HOLDER: Holder = Holder::Keychain;

    pub(super) fn open() -> keyring_core::Result<Arc<impl CredentialStoreApi>> {
        apple_native_keyring_store::protected::Store::new()
    }

    /// Read with the screen locked, and never in a backup that another device restores.
    pub(super) fn modifiers() -> Option<HashMap<&'static str, &'static str>> {
        Some(HashMap::from([(
            "access-policy",
            "AfterFirstUnlockThisDeviceOnly",
        )]))
    }
}

#[cfg(target_os = "android")]
mod platform {
    use super::{Arc, CredentialStoreApi, HashMap, Holder};

    pub(super) const HOLDER: Holder = Holder::Keystore;

    /// The app's context is the one that `android-activity` hands to `ndk-context`.
    /// The crate panics in a program that handed no context to `ndk-context`.
    pub(super) fn open() -> keyring_core::Result<Arc<impl CredentialStoreApi>> {
        std::panic::catch_unwind(android_native_keyring_store::Store::new).unwrap_or_else(|_| {
            Err(keyring_core::Error::NoStorageAccess(
                "the program gave no Android context".into(),
            ))
        })
    }

    pub(super) fn modifiers() -> Option<HashMap<&'static str, &'static str>> {
        None
    }
}

#[derive(Debug)]
struct SystemStore;

pub(crate) fn stores() -> Vec<Box<dyn Store>> {
    vec![Box::new(SystemStore)]
}

fn said(error: Error) -> String {
    // An encoding error carries what was read.
    match error {
        Error::BadEncoding(_) => "what is there is not text".to_owned(),
        Error::BadDataFormat(..) => "what is there is damaged".to_owned(),
        other => other.to_string(),
    }
}

fn entry(record: &str) -> Result<Entry, String> {
    let store = platform::open().map_err(said)?;
    let modifiers = platform::modifiers();
    store
        .build(SERVICE, record, modifiers.as_ref())
        .map_err(said)
}

impl Store for SystemStore {
    fn holds(&self, holder: Holder) -> bool {
        holder == platform::HOLDER
    }

    fn put(&self, name: &str, secret: &[u8]) -> Result<(Holder, String), String> {
        let record = identifier(name);
        entry(&record)?.set_secret(secret).map_err(said)?;
        Ok((platform::HOLDER, record))
    }

    fn get(&self, _: &str, _: Holder, record: &str) -> Result<Vec<u8>, String> {
        entry(record)?.get_secret().map_err(said)
    }

    fn remove(&self, _: &str, _: Holder, record: &str) -> Result<(), String> {
        match entry(record)?.delete_credential() {
            Ok(()) | Err(Error::NoEntry) => Ok(()),
            Err(error) => Err(said(error)),
        }
    }
}
