use super::*;
use crate::watches::Asked;

// SPEC-0238, criterion 1: a log of any name can be replayed.
#[test]
fn a_path_is_written_as_a_toml_string() {
    assert_eq!(quoted("/a b/c.log"), "\"/a b/c.log\"");
    assert_eq!(quoted("C:\\x\"y\n"), "\"C:\\\\x\\\"y\\u000A\"");
}

// SPEC-0238, criteria 3 and 4: only what says how to understand and show the data is read.
#[test]
fn only_the_settings_the_zones_and_the_models_are_copied() {
    let boat = std::env::temp_dir().join(format!("replay-copy-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&boat);
    // A directory under a model's name is not a file to copy.
    std::fs::create_dir_all(boat.join("WMMold.COF")).unwrap();
    let copied = [
        "WMM2025.COF",
        "alarm.toml",
        "display.toml",
        "navigation.toml",
        "timezones.tzf",
        "vessel.toml",
    ];
    let left = [
        "WMM.txt",
        "library.db",
        "other.COF",
        "recording.toml",
        "signalk.toml",
    ];
    for name in copied.iter().chain(&left) {
        std::fs::write(boat.join(name), "").unwrap();
    }
    let scratch = Scratch::new().unwrap();
    copy(&boat, &scratch.0).unwrap();
    let mut found: Vec<String> = std::fs::read_dir(&scratch.0)
        .unwrap()
        .map(|entry| entry.unwrap())
        .filter(|entry| entry.path().is_file())
        .map(|entry| entry.file_name().into_string().unwrap())
        .collect();
    found.sort();
    assert_eq!(found, copied);
    let _ = std::fs::remove_dir_all(&boat);
}

// SPEC-0238, criterion 3: a replay leaves nothing behind.
#[test]
fn the_working_directory_is_removed_when_the_replay_is_dropped() {
    let scratch = Scratch::new().unwrap();
    let path = scratch.0.clone();
    assert!(path.is_dir());
    drop(scratch);
    assert!(!path.exists());
}

/// What a replay's settings ask of the watch link, for a boat with this `watch.toml`.
fn asked_in_a_replay_of(name: &str, watch: &str) -> Asked {
    let boat = std::env::temp_dir().join(format!("replay-watch-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&boat);
    std::fs::create_dir_all(&boat).unwrap();
    std::fs::write(boat.join("watch.toml"), watch).unwrap();
    let scratch = Scratch::new().unwrap();
    copy(&boat, &scratch.0).unwrap();
    send_to_watches(&boat, &scratch.0).unwrap();
    let registry = crate::config::registry().unwrap();
    let asked = crate::watches::asked(&crate::config::load(&registry, &scratch.0).unwrap());
    let _ = std::fs::remove_dir_all(&boat);
    asked
}

// SPEC-0238, criteria 4 and 9.
#[test]
fn a_replay_sends_to_watches_when_the_boat_does_and_never_listens_to_them() {
    assert_eq!(
        asked_in_a_replay_of("both", "schema = 1\nreceive = true\nsend = true\n"),
        Asked {
            receive: false,
            send: true
        }
    );
    assert_eq!(
        asked_in_a_replay_of("receiving", "schema = 1\nreceive = true\n"),
        Asked::default()
    );
    assert_eq!(
        asked_in_a_replay_of("neither", "schema = 1\n"),
        Asked::default()
    );
}
