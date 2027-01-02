//! SPEC-0311, criterion 14: how the compiler is given the S-63 credentials and keeps them.

#![allow(clippy::unwrap_used, clippy::panic)]

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use chart_compiler::s63::{remove_credentials, set_credentials, user_permit};
use secrets::{Holder, Secrets};

/// IHO's generic credentials for testing.
const CREDENTIALS: &str = "m_id = \"10\"\nm_key = \"10121\"\nhw_id = \"12345\"\n";
const USER_PERMIT: &str = "66B5CBFDF7E4139D5B6086C23130";

struct Dir(PathBuf);

impl Dir {
    fn new() -> Self {
        static MADE: AtomicU64 = AtomicU64::new(0);
        let n = MADE.fetch_add(1, Ordering::Relaxed);
        let name = format!("s63-credentials-{}-{n}", std::process::id());
        let path = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(path.join("secrets")).unwrap();
        std::fs::write(path.join("secrets/s63"), CREDENTIALS).unwrap();
        Self(path)
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Kept, used and removed.
#[test]
fn credentials_are_kept_as_a_secret_and_removed() {
    let dir = Dir::new();
    remove_credentials(&Secrets::private_files(&dir.0)).unwrap();
    assert_eq!(user_permit(&dir.0).unwrap(), None);
    let secrets = Secrets::private_files(&dir.0);
    assert_eq!(set_credentials(&secrets, CREDENTIALS), Ok(Holder::File));
    assert_eq!(user_permit(&dir.0).unwrap().as_deref(), Some(USER_PERMIT));
    remove_credentials(&secrets).unwrap();
    assert!(!dir.0.join("secrets/s63").exists());
}

/// what is no credential is not kept, nor quoted.
#[test]
fn what_is_no_credential_is_not_kept() {
    let dir = Dir::new();
    let secrets = Secrets::private_files(&dir.0);
    remove_credentials(&secrets).unwrap();
    let long = format!("{CREDENTIALS}#{}", "x".repeat(1 << 16));
    for text in ["", "m_id = \"10\"\nm_key = \"SECRT\"\n", long.as_str()] {
        let why = set_credentials(&secrets, text).unwrap_err().to_string();
        assert!(!why.contains("SECRT"), "{why}");
        assert!(!dir.0.join("secrets/s63").exists());
    }
}

/// The compiler takes them on its input, never as an argument. Linux
/// only: elsewhere this would write to the developer's own Keychain or Credential Manager.
#[cfg(target_os = "linux")]
mod on_its_input {
    use std::io::Write as _;
    use std::path::Path;
    use std::process::{Command, Stdio};

    use chart::report::{Line, read};

    use super::{CREDENTIALS, Dir, USER_PERMIT};

    fn run(args: &[&str], data: &Path) -> Vec<Line> {
        let output = Command::new(env!("CARGO_BIN_EXE_chart-compiler"))
            .args(args)
            .arg(data)
            .env_remove("DBUS_SESSION_BUS_ADDRESS")
            .env_remove("XDG_RUNTIME_DIR")
            .output()
            .unwrap();
        String::from_utf8(output.stdout)
            .unwrap()
            .lines()
            .map(|line| read(line).unwrap())
            .collect()
    }

    #[test]
    fn the_compiler_takes_the_credentials_on_its_input() {
        let dir = Dir::new();
        std::fs::remove_file(dir.0.join("secrets/s63")).unwrap();
        let mut child = Command::new(env!("CARGO_BIN_EXE_chart-compiler"))
            .arg("set-credentials")
            .arg(&dir.0)
            .env_remove("DBUS_SESSION_BUS_ADDRESS")
            .env_remove("XDG_RUNTIME_DIR")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(CREDENTIALS.as_bytes())
            .unwrap();
        let output = child.wait_with_output().unwrap();
        assert!(output.status.success());
        let said = String::from_utf8(output.stdout).unwrap();
        let said: Vec<_> = said.lines().map(|line| read(line).unwrap()).collect();
        assert_eq!(said, [Line::UserPermit(USER_PERMIT.into()), Line::Done]);
        assert_eq!(run(&["remove-credentials"], &dir.0), [Line::Done]);
        assert_eq!(run(&["user-permit"], &dir.0), [Line::Done]);
    }
}
