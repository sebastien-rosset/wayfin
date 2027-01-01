//! SPEC-0287: the mail and email job commands of the headless binary.

#![allow(clippy::expect_used)]

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn directory(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("cli-mail-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).expect("directory");
    path
}

fn run(data: &Path, arguments: &[&str], input: &str) -> (bool, String, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_engine"))
        .arg("--data-dir")
        .arg(data)
        .args(arguments)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the binary runs");
    // A command that reads nothing may have ended already.
    let _ = child
        .stdin
        .take()
        .expect("piped")
        .write_all(input.as_bytes());
    let output = child.wait_with_output().expect("it ends");
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    (
        output.status.success(),
        text(&output.stdout),
        text(&output.stderr),
    )
}

fn done(data: &Path, arguments: &[&str], input: &str) -> String {
    let (success, out, errors) = run(data, arguments, input);
    assert!(success, "{arguments:?}: {errors}");
    out
}

/// Criterion 25: the account is set, read without its password, and forgotten.
#[test]
fn the_account_is_set_shown_and_removed() {
    let data = directory("account");
    assert_eq!(done(&data, &["mail"], ""), "no mail account is set\n");
    let set = [
        "mail",
        "set",
        "boat@example.com",
        "--smtp",
        "smtp.example.com:465",
        "--imap",
        "imap.example.com:143",
        "--check",
        "10",
    ];
    done(&data, &set, "a secret\n");
    let shown = done(&data, &["mail"], "");
    assert_eq!(
        shown,
        "address boat@example.com\nsmtp smtp.example.com:465 tls\n\
         imap imap.example.com:143 starttls\nlooks every 10 min, gives up after 24 h\n"
    );
    done(&data, &["mail", "remove"], "");
    assert_eq!(done(&data, &["mail"], ""), "no mail account is set\n");
    let (success, _, errors) = run(&data, &["mail", "set", "boat@example.com"], "");
    assert!(!success && errors.contains("mail set"), "{errors}");
    let _ = std::fs::remove_dir_all(data);
}

/// Criterion 24: an email job shows what to send, and takes the reply from a file.
#[test]
fn an_email_job_is_sent_and_answered_by_hand() {
    let data = directory("job");
    let add = [
        "job", "add", "email", "34", "-122", "36", "-119", "--wind", "--hours", "48", "--step", "3",
    ];
    done(&data, &add, "");
    done(&data, &["job", "run"], "");
    let jobs = done(&data, &["jobs"], "");
    assert!(jobs.contains("no mail account"), "{jobs}");
    assert!(
        jobs.contains("to send to query@saildocs.com: send GFS:34N,36N,122W,119W|"),
        "{jobs}"
    );
    let id = jobs.split_whitespace().next().expect("an id").to_owned();
    done(&data, &["job", "sent", &id], "");
    let jobs = done(&data, &["jobs"], "");
    assert!(jobs.contains("sent to query@saildocs.com at "), "{jobs}");
    let file = format!(
        "{}/../ingest/tests/grib1/saildocs-gfs.grb",
        env!("CARGO_MANIFEST_DIR")
    );
    let imported = done(&data, &["job", "reply", &id, &file], "");
    assert!(imported.starts_with("51 added"), "{imported}");
    assert!(done(&data, &["jobs"], "").contains("done"));
    assert_eq!(done(&data, &["forecasts"], "").lines().count(), 1);
    let _ = std::fs::remove_dir_all(data);
}

/// Criterion 25: a POP3 account is set and shown.
#[test]
fn a_pop3_account_is_set() {
    let data = directory("pop3");
    let set = [
        "mail",
        "set",
        "boat@example.com",
        "--smtp",
        "smtp.example.com:587",
        "--pop3",
        "pop.example.com:995",
        "--delete-collected",
        "--user",
        "boat",
        "--give-up",
        "48",
    ];
    assert_eq!(done(&data, &set, "a secret\n"), "mail account set\n");
    assert_eq!(
        done(&data, &["mail"], ""),
        "address boat@example.com\nuser boat\nsmtp smtp.example.com:587 starttls\n\
         pop3 pop.example.com:995 tls\ncollected replies are deleted from the server\n\
         looks every 5 min, gives up after 48 h\n"
    );
    let _ = std::fs::remove_dir_all(data);
}
