//! Where the data directory is when none is given (SPEC-0076).

use std::ffi::OsString;
use std::path::PathBuf;

/// The last part of the repository URL names the directory, so that no source file does.
fn name() -> Option<&'static str> {
    let url = env!("CARGO_PKG_REPOSITORY");
    url.rsplit('/').next().filter(|name| !name.is_empty())
}

/// The platforms that keep a user's data in different places.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    /// Linux, and any other Unix.
    Linux,
    /// macOS.
    MacOs,
    /// Windows.
    Windows,
    /// Android: only the application knows where its files go (SPEC-0345).
    Android,
    /// iOS, as Android.
    Ios,
}

impl Platform {
    /// The platform this was built for; any other Unix is taken as Linux.
    pub const CURRENT: Self = if cfg!(target_os = "windows") {
        Self::Windows
    } else if cfg!(target_os = "macos") {
        Self::MacOs
    } else if cfg!(target_os = "android") {
        Self::Android
    } else if cfg!(target_os = "ios") {
        Self::Ios
    } else {
        Self::Linux
    };
}

/// The user's data directory on `platform`, from the environment that `variable` reads. `None` when
/// no variable says where it could be.
pub fn default_directory(
    platform: Platform,
    variable: impl Fn(&str) -> Option<OsString>,
) -> Option<PathBuf> {
    let set = |key: &str| variable(key).filter(|value| !value.is_empty());
    // A relative path would put the data wherever the engine happens to be started.
    let absolute = |key: &str| {
        set(key)
            .filter(|value| value.as_encoded_bytes().starts_with(b"/"))
            .map(PathBuf::from)
    };
    let base = match platform {
        Platform::Linux => {
            absolute("XDG_DATA_HOME").or_else(|| Some(absolute("HOME")?.join(".local/share")))?
        }
        Platform::MacOs => absolute("HOME")?.join("Library/Application Support"),
        Platform::Windows => PathBuf::from(set("APPDATA")?),
        Platform::Android | Platform::Ios => return None,
    };
    Some(base.join(name()?))
}

#[cfg(test)]
mod tests;
