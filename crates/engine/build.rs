//! The time the app was built, before which no date is possible (SPEC-0153). It is taken from
//! `SOURCE_DATE_EPOCH` where that is set, so that builds stay reproducible.

use std::time::{SystemTime, UNIX_EPOCH};

#[allow(clippy::disallowed_methods)] // The build's own clock, not the engine's date.
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=SOURCE_DATE_EPOCH");
    let seconds = std::env::var("SOURCE_DATE_EPOCH")
        .ok()
        .and_then(|text| text.trim().parse::<u64>().ok())
        .or_else(|| {
            let since = SystemTime::now().duration_since(UNIX_EPOCH).ok()?;
            Some(since.as_secs())
        })
        .unwrap_or_default();
    println!("cargo:rustc-env=BUILT_AT_SECONDS={seconds}");
}
