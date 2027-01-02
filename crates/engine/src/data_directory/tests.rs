use std::ffi::OsString;
use std::path::PathBuf;

use super::{Platform, default_directory};

/// The directory of a platform with these variables set.
fn of(platform: Platform, set: &[(&str, &str)]) -> Option<PathBuf> {
    default_directory(platform, |name| {
        set.iter()
            .find(|(key, _)| *key == name)
            .map(|(_, value)| OsString::from(value))
    })
}

fn under(base: &str) -> Option<PathBuf> {
    let url = env!("CARGO_PKG_REPOSITORY");
    let name = url.rsplit('/').next().expect("a name");
    assert!(!name.is_empty());
    Some(PathBuf::from(base).join(name))
}

// SPEC-0076, criterion 9.
#[test]
fn linux_uses_the_data_home_and_else_the_home() {
    let both = [("XDG_DATA_HOME", "/data"), ("HOME", "/home/a")];
    assert_eq!(of(Platform::Linux, &both), under("/data"));
    let home = [("HOME", "/home/a")];
    assert_eq!(of(Platform::Linux, &home), under("/home/a/.local/share"));
    for unusable in ["", "relative/data"] {
        let set = [("XDG_DATA_HOME", unusable), ("HOME", "/home/a")];
        assert_eq!(of(Platform::Linux, &set), under("/home/a/.local/share"));
    }
}

// SPEC-0076, criterion 9.
#[test]
fn macos_uses_the_application_support_of_the_home() {
    let set = [("HOME", "/Users/a"), ("XDG_DATA_HOME", "/data")];
    assert_eq!(
        of(Platform::MacOs, &set),
        under("/Users/a/Library/Application Support")
    );
}

// SPEC-0076, criterion 9.
#[test]
fn windows_uses_the_application_data() {
    let set = [("APPDATA", r"C:\Users\a\AppData\Roaming"), ("HOME", "/h")];
    assert_eq!(
        of(Platform::Windows, &set),
        under(r"C:\Users\a\AppData\Roaming")
    );
}

// SPEC-0076, criterion 9.
#[test]
fn with_no_variable_to_use_there_is_no_directory() {
    for platform in [Platform::Linux, Platform::MacOs, Platform::Windows] {
        assert_eq!(of(platform, &[]), None);
    }
    for unusable in ["", "home/a"] {
        assert_eq!(of(Platform::Linux, &[("HOME", unusable)]), None);
        assert_eq!(of(Platform::MacOs, &[("HOME", unusable)]), None);
    }
    assert_eq!(of(Platform::Windows, &[("APPDATA", "")]), None);
}

// SPEC-0345, criterion 1
#[test]
fn a_phone_has_no_default_directory() {
    let set = [("HOME", "/home/a"), ("XDG_DATA_HOME", "/data")];
    for platform in [Platform::Android, Platform::Ios] {
        assert_eq!(of(platform, &set), None);
    }
}
