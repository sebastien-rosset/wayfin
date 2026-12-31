//! SPEC-0174 criterion 9: the `magnetic` commands. No test reaches the network.

#![allow(clippy::expect_used)]

use std::path::PathBuf;
use std::process::{Command, Output};

fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("magnetic-cli-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).expect("a folder");
    folder
}

fn run(data: &PathBuf, arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_engine"))
        .arg("--data-dir")
        .arg(data)
        .args(arguments)
        // A proxy that nothing listens on: the fetch fails without leaving this computer.
        .env("HTTPS_PROXY", "http://127.0.0.1:1")
        // These would be taken before `HTTPS_PROXY`.
        .env_remove("ALL_PROXY")
        .env_remove("all_proxy")
        .env_remove("NO_PROXY")
        .env_remove("no_proxy")
        .output()
        .expect("run")
}

#[test]
fn status_prints_the_model_of_today_and_a_file_that_is_not_used() {
    let data = folder("status");
    let good = run(&data, &["magnetic", "status"]);
    assert!(good.status.success(), "{good:?}");
    let out = String::from_utf8_lossy(&good.stdout);
    assert!(out.starts_with("magnetic model WMM"), "{out}");
    assert!(out.contains(" until 20"), "{out}");

    std::fs::write(data.join("WMM.COF"), "nonsense").expect("written");
    let bad = run(&data, &["magnetic", "status"]);
    assert!(bad.status.success(), "{bad:?}");
    assert!(String::from_utf8_lossy(&bad.stderr).contains("WMM.COF"));
}

#[test]
fn an_update_that_fails_says_why_and_fails() {
    let data = folder("fails");
    for arguments in [&["magnetic", "update"][..], &["magnetic", "update", "high"]] {
        let output = run(&data, arguments);
        assert!(!output.status.success());
        let said = String::from_utf8_lossy(&output.stderr);
        assert!(said.contains("could not be fetched"), "{said}");
    }
    // No model file. The update itself is kept as a job, to be tried again (SPEC-0268).
    assert!(!data.join("WMM.COF").exists() && !data.join("WMMHR.COF").exists());
}

#[test]
fn what_is_not_a_command_is_refused() {
    let data = folder("wrong");
    assert!(!run(&data, &["magnetic"]).status.success());
    assert!(!run(&data, &["magnetic", "update", "low"]).status.success());
}
