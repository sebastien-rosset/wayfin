//! A `values.db` of any bytes is read or refused, never a panic (SPEC-0167).

#![no_main]

use database::values::{FILE, ValuesStore};
use engine_api::ValuesRequest;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let folder = std::env::temp_dir().join(format!("values-fuzz-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    if std::fs::create_dir_all(&folder).is_err() || std::fs::write(folder.join(FILE), data).is_err()
    {
        return;
    }
    if let Ok(mut store) = ValuesStore::open(&folder) {
        let _ = store.page(&ValuesRequest::default());
        let _ = store.trim(10_000_000);
    }
});
