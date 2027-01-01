//! SPEC-0218: the permit commands of the compiler itself, and, on IHO's S-63 test data set, that
//! its permits and cells are taken and its erroneous ones refused.
//!
//! The data set is not committed (its terms allow testing only). `mise run data:s63` fetches it
//! into `target/s63-test-data` and runs these.

#![allow(clippy::unwrap_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

use chart::model::Staleness;
use chart::report::{Line, read};
use chart_compiler::compile::{Outcome, Why, compile};
use chart_compiler::s57::Warning;
use chart_compiler::s63::{add_permits, permits, remove_credentials, set_credentials, user_permit};
use database::chart::Charts;
use secrets::{Holder, Secrets};

/// IHO's generic credentials for testing.
const CREDENTIALS: &str = "m_id = \"10\"\nm_key = \"10121\"\nhw_id = \"12345\"\n";
const USER_PERMIT: &str = "66B5CBFDF7E4139D5B6086C23130";

struct Dir(PathBuf);

impl Dir {
    fn new() -> Self {
        static MADE: AtomicU64 = AtomicU64::new(0);
        let n = MADE.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("s63-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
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

fn run(args: &[&str], data: &Path) -> Vec<Line> {
    let output = Command::new(env!("CARGO_BIN_EXE_chart-compiler"))
        .args(args)
        .arg(data)
        .output()
        .unwrap();
    String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|line| read(line).unwrap())
        .collect()
}

#[test]
fn the_compiler_answers_about_permits() {
    // Criteria 1 and 2.
    let dir = Dir::new();
    assert_eq!(
        run(&["user-permit"], &dir.0),
        [Line::UserPermit(USER_PERMIT.into()), Line::Done]
    );
    assert_eq!(run(&["permits"], &dir.0), [Line::Done]);
    let notes = dir.0.join("notes.txt");
    std::fs::write(&notes, "hello").unwrap();
    let refused = run(&["add-permits", notes.to_str().unwrap()], &dir.0);
    assert!(
        matches!(refused[..], [Line::NotAPermitFile(_)]),
        "{refused:?}"
    );
}

/// SPEC-0311, criterion 14.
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

/// SPEC-0311, criterion 14: what is no credential is not kept, nor quoted.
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

/// SPEC-0311, criterion 14: the compiler takes them on its input, never as an argument. Linux
/// only: elsewhere this would write to the developer's own Keychain or Credential Manager.
#[cfg(target_os = "linux")]
#[test]
fn the_compiler_takes_the_credentials_on_its_input() {
    use std::io::Write as _;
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

/// The data set, where `mise run data:s63` puts it.
fn test_data(test: &str) -> PathBuf {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/s63-test-data");
    let folder = root.join(format!("S-63 Test {test}"));
    assert!(folder.is_dir(), "run `mise run data:s63` first");
    folder
}

/// The records of a permit file of the data set, as `add_permits` answers for each.
fn added(dir: &Dir, file: &Path) -> Vec<bool> {
    let done = add_permits(file, &dir.0).unwrap();
    done.into_iter().map(|one| one.refused.is_none()).collect()
}

#[test]
#[ignore = "needs IHO's test data: mise run data:s63"]
fn the_iho_user_permit_is_made() {
    // Criterion 10, its test 1.1.
    let dir = Dir::new();
    let expected = std::fs::read_to_string(test_data("1.1").join("User Permit.txt")).unwrap();
    assert_eq!(user_permit(&dir.0).unwrap().unwrap(), expected.trim());
}

#[test]
#[ignore = "needs IHO's test data: mise run data:s63"]
fn the_iho_cells_open_and_say_their_permits_expired() {
    // Criterion 10, its test 7.2: the permits ran out in 2005, after the cells were issued.
    let dir = Dir::new();
    let set = test_data("7.2");
    assert_eq!(
        added(&dir, &set.join("Cell Permit files/permit.txt")),
        [true, true]
    );
    assert_eq!(permits(&dir.0).unwrap().len(), 2);
    let report = compile(&set.join("Encrypted"), &dir.0).unwrap();
    let outcomes: Vec<_> = report.cells.iter().map(|c| c.outcome).collect();
    assert_eq!(outcomes, [Outcome::Added, Outcome::Added], "{report:?}");
    let cells = Charts::open(&dir.0).unwrap().cells().unwrap();
    let got: Vec<_> = cells
        .iter()
        .map(|c| (c.name.as_str(), c.update, c.behind.map(|b| b.why)))
        .collect();
    assert_eq!(
        got,
        [
            ("NO4H0711", 1, Some(Staleness::PermitExpired)),
            ("NO5E0811", 1, Some(Staleness::PermitExpired)),
        ]
    );
    // The same cells as the set that is not encrypted.
    let plain = Dir::new();
    compile(&set.join("Unencrypted"), &plain.0).unwrap();
    let plain = Charts::open(&plain.0).unwrap().cells().unwrap();
    let versions = |cells: &[chart::model::Header]| -> Vec<_> {
        cells
            .iter()
            .map(|c| (c.name.clone(), c.edition, c.update, c.issued))
            .collect()
    };
    assert_eq!(versions(&cells), versions(&plain));
}

#[test]
#[ignore = "needs IHO's test data: mise run data:s63"]
fn the_iho_erroneous_cell_permits_are_refused() {
    // Criterion 10, its test 2.3 (a permit that is wrong).
    let dir = Dir::new();
    assert_eq!(
        added(&dir, &test_data("2.3").join("permit.txt")),
        [false, true]
    );
}

/// The cells of test 7.2 added with the certificate installed as `IHO.CRT`.
fn with_certificate(certificate: &Path) -> (Dir, Vec<Outcome>, Vec<Warning>) {
    let dir = Dir::new();
    std::fs::copy(certificate, dir.0.join("IHO.CRT")).unwrap();
    let set = test_data("7.2");
    added(&dir, &set.join("Cell Permit files/permit.txt"));
    let report = compile(&set.join("Encrypted"), &dir.0).unwrap();
    let outcomes = report.cells.iter().map(|cell| cell.outcome).collect();
    let warnings = report.cells.into_iter().flat_map(|c| c.warnings).collect();
    (dir, outcomes, warnings)
}

fn refused_for_the_signature(outcome: &Outcome) -> bool {
    matches!(
        outcome,
        Outcome::Refused {
            why: Why::Signature,
            ..
        }
    )
}

#[test]
#[ignore = "needs IHO's test data: mise run data:s63"]
fn the_iho_certificate_is_the_one_that_signed_the_data_server() {
    // Criterion 10, its test 3.1: the certificate of the data set ran out in 2013.
    let (_dir, outcomes, warnings) = with_certificate(&test_data("3.1").join("IHO.CRT"));
    assert_eq!(outcomes, [Outcome::Added, Outcome::Added]);
    let expired = warnings
        .iter()
        .filter(|w| **w == Warning::CertificateExpired);
    assert_eq!(expired.count(), 2, "{warnings:?}");
    assert!(!warnings.contains(&Warning::Unverified), "{warnings:?}");
}

#[test]
#[ignore = "needs IHO's test data: mise run data:s63"]
fn the_iho_erroneous_certificates_refuse_every_cell() {
    // Criterion 10, its tests 3.2.1 and 3.5.
    for certificate in [
        test_data("3.2.1").join("Erroneous_IHO.CRT"),
        test_data("3.5").join("Erroneous IHO.CRT"),
    ] {
        let (_dir, outcomes, _) = with_certificate(&certificate);
        assert!(
            outcomes.iter().all(refused_for_the_signature),
            "{certificate:?}: {outcomes:?}"
        );
    }
}

#[test]
#[ignore = "needs IHO's test data: mise run data:s63"]
fn the_iho_erroneous_signatures_are_refused() {
    // Criterion 10, its test 3.6: each erroneous signature file beside the cell file it names.
    let dir = Dir::new();
    let set = test_data("4.3").join("ENC_ROOT");
    let signatures = test_data("3.6");
    let copy = dir.0.join("set");
    std::fs::create_dir_all(&copy).unwrap();
    for entry in std::fs::read_dir(&set).unwrap() {
        let path = entry.unwrap().path();
        std::fs::copy(&path, copy.join(path.file_name().unwrap())).unwrap();
    }
    for name in ["NOLD0512.000", "NOMF1615.000", "NOMF1615.001"] {
        let wrong = signatures.join(format!("Erroneous signature file {name}"));
        std::fs::copy(wrong, copy.join(name)).unwrap();
    }
    std::fs::copy(test_data("3.1").join("IHO.CRT"), dir.0.join("IHO.CRT")).unwrap();
    added(&dir, &test_data("2.1").join("permit.txt"));
    let report = compile(&copy, &dir.0).unwrap();
    let taken: Vec<_> = report
        .cells
        .iter()
        .filter(|cell| cell.outcome == Outcome::Added && cell.behind.is_none())
        .map(|cell| &cell.name)
        .collect();
    assert!(taken.is_empty(), "{report:?}");
    assert!(
        report
            .cells
            .iter()
            .any(|cell| refused_for_the_signature(&cell.outcome)),
        "{report:?}"
    );
}

#[test]
#[ignore = "needs IHO's test data: mise run data:s63"]
fn the_iho_corrupted_archives_do_not_unpack() {
    // Criterion 10, its test 6.2.
    let mut seen = 0;
    for entry in std::fs::read_dir(test_data("6.2")).unwrap() {
        let bytes = std::fs::read(entry.unwrap().path()).unwrap();
        assert_eq!(chart_compiler::s100::archive::unpack(&bytes, 1 << 25), None);
        seen += 1;
    }
    assert_eq!(seen, 3);
}

#[test]
#[ignore = "needs IHO's test data: mise run data:s63"]
fn the_iho_cell_without_a_permit_is_refused() {
    // Criterion 10, on the cells of test 7.2.
    let dir = Dir::new();
    let report = compile(&test_data("7.2").join("Encrypted"), &dir.0).unwrap();
    let refused = report.cells.iter().all(|cell| {
        matches!(
            cell.outcome,
            Outcome::Refused {
                why: Why::NoPermit,
                ..
            }
        )
    });
    assert!(refused, "{report:?}");
}

#[test]
fn the_compiler_answers_about_the_certificate() {
    // SPEC-0213, criteria 9 and 10.
    let dir = Dir::new();
    assert_eq!(run(&["certificate"], &dir.0), [Line::Done]);
    let notes = dir.0.join("notes.txt");
    std::fs::write(&notes, "hello").unwrap();
    let refused = run(&["install-certificate", notes.to_str().unwrap()], &dir.0);
    assert!(
        matches!(refused[..], [Line::NotACertificate(_)]),
        "{refused:?}"
    );
    std::fs::write(dir.0.join("IHO.PEM"), "not one").unwrap();
    let refused = run(&["certificate"], &dir.0);
    assert!(
        matches!(refused[..], [Line::NotACertificate(_)]),
        "{refused:?}"
    );
}
