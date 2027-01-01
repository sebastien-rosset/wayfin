//! The Android entry point (SPEC-0291): it puts the bundled world map where the engine reads
//! files and starts the screens of `head`.

// `no_mangle` is how the system finds the entry point; there is no other unsafe here.
#![cfg_attr(target_os = "android", allow(unsafe_code))]

/// Runs the app.
// SAFETY: the only `android_main` of the library, which Android calls by this name.
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(app: slint::android::AndroidApp) {
    // Android shows nothing of a program that ends, so the reason goes to its log by a panic.
    #[allow(clippy::panic)]
    if let Err(error) = start(app) {
        panic!("the app cannot start: {error}");
    }
}

#[cfg(target_os = "android")]
fn start(app: slint::android::AndroidApp) -> Result<(), Box<dyn std::error::Error>> {
    use std::io::Read as _;

    const MAP: &std::ffi::CStr = c"world-map.bin";

    let data = app
        .internal_data_path()
        .ok_or("the system gives no data directory")?;
    // The engine reads files, and an asset of the package is not one. The app's own copy is
    // apart from a downloaded map, and the engine takes the later built of the two.
    let bundled = data.join("bundled-world-map.bin");
    if let Some(mut asset) = app.asset_manager().open(MAP) {
        let mut bytes = Vec::new();
        asset.read_to_end(&mut bytes)?;
        std::fs::write(&bundled, bytes)?;
    }
    slint::android::init(app)?;
    head::run(&data, Some(&bundled))
}
