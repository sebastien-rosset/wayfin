//! SPEC-0311: keeping secrets, with stores that stand in for the system's.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use super::{Error, Holder, Secrets, Store, private_directory};

struct Dir(PathBuf);

impl Dir {
    fn new() -> Self {
        static MADE: AtomicU64 = AtomicU64::new(0);
        let n = MADE.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("secrets-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        Self(path)
    }

    fn file(&self, name: &str) -> PathBuf {
        self.0.join("secrets").join(name)
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// What a stand-in store does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Like {
    Works,
    Refuses,
    /// Takes a secret and does not give it back.
    Forgets,
}

#[derive(Debug, Clone)]
struct Fake {
    holder: Holder,
    like: Arc<Mutex<Like>>,
    items: Arc<Mutex<HashMap<String, Vec<u8>>>>,
}

impl Fake {
    fn new(holder: Holder, like: Like) -> Self {
        Self {
            holder,
            like: Arc::new(Mutex::new(like)),
            items: Arc::default(),
        }
    }

    fn now(&self, like: Like) {
        *self.like.lock().expect("unpoisoned") = like;
    }

    fn kept(&self) -> usize {
        self.items.lock().expect("unpoisoned").len()
    }

    fn working(&self) -> Result<(), String> {
        match *self.like.lock().expect("unpoisoned") {
            Like::Refuses => Err("not here".to_owned()),
            _ => Ok(()),
        }
    }
}

impl Store for Fake {
    fn holds(&self, holder: Holder) -> bool {
        holder == self.holder
    }

    fn put(&self, name: &str, secret: &[u8]) -> Result<(Holder, String), String> {
        self.working()?;
        let mut items = self.items.lock().expect("unpoisoned");
        let record = format!("{name}-{}", items.len());
        items.insert(record.clone(), secret.to_vec());
        Ok((self.holder, record))
    }

    fn get(&self, _: &str, _: Holder, record: &str) -> Result<Vec<u8>, String> {
        self.working()?;
        if *self.like.lock().expect("unpoisoned") == Like::Forgets {
            return Err("forgotten".to_owned());
        }
        let items = self.items.lock().expect("unpoisoned");
        items.get(record).cloned().ok_or_else(|| "gone".to_owned())
    }

    fn remove(&self, _: &str, _: Holder, record: &str) -> Result<(), String> {
        self.working()?;
        self.items.lock().expect("unpoisoned").remove(record);
        Ok(())
    }
}

fn with(data: &Dir, stores: &[&Fake], file: bool) -> Secrets {
    let stores = stores
        .iter()
        .map(|&s| Box::new(s.clone()) as Box<dyn Store>)
        .collect();
    Secrets::with_stores(&data.0, stores, file)
}

fn read(secrets: &Secrets, name: &str) -> Option<String> {
    secrets
        .get(name)
        .expect("read")
        .map(|secret| secret.expose().to_owned())
}

/// Criteria 1, 3 and 6: the first store that gives it back takes it, and it is not in the data
/// directory.
#[test]
fn the_first_store_that_works_keeps_the_secret() {
    let data = Dir::new();
    let refuses = Fake::new(Holder::SystemdTpm, Like::Refuses);
    let forgets = Fake::new(Holder::Keychain, Like::Forgets);
    let works = Fake::new(Holder::SecretService, Like::Works);
    let secrets = with(&data, &[&refuses, &forgets, &works], true);
    assert_eq!(secrets.holder("mail").expect("asked"), None);
    assert_eq!(secrets.put("mail", "hunter2"), Ok(Holder::SecretService));
    assert_eq!(secrets.holder("mail"), Ok(Some(Holder::SecretService)));
    assert_eq!(read(&secrets, "mail"), Some("hunter2".to_owned()));
    assert!(!data.file("mail").exists());
    let record = std::fs::read_to_string(data.file("mail.store")).expect("written");
    assert!(!record.contains("hunter2"), "{record}");
    assert_eq!(
        forgets.kept(),
        0,
        "what was not given back is not left behind"
    );
}

/// Criteria 1 and 2: with no store the file keeps it, as it is, for its owner.
#[test]
fn without_a_store_a_private_file_keeps_it() {
    let data = Dir::new();
    let refuses = Fake::new(Holder::SystemdHostKey, Like::Refuses);
    let secrets = with(&data, &[&refuses], true);
    assert_eq!(secrets.put("mail", "a secret"), Ok(Holder::File));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        // The data directory it made on the way is its owner's too (criterion 15).
        let made = std::fs::metadata(&data.0)
            .expect("there")
            .permissions()
            .mode();
        assert_eq!(made & 0o777, 0o700);
    }
    assert_eq!(secrets.holder("mail"), Ok(Some(Holder::File)));
    assert_eq!(read(&secrets, "mail"), Some("a secret".to_owned()));
    assert_eq!(
        std::fs::read_to_string(data.file("mail")).expect("there"),
        "a secret"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = |path: PathBuf| std::fs::metadata(path).expect("there").permissions().mode();
        assert_eq!(mode(data.file("mail")) & 0o777, 0o600);
        assert_eq!(mode(data.0.join("secrets")) & 0o777, 0o700);
    }
}

/// Criterion 1: a system without private files fails and says why.
#[test]
fn without_a_store_or_a_file_it_is_not_kept() {
    let data = Dir::new();
    let refuses = Fake::new(Holder::Keystore, Like::Refuses);
    let secrets = with(&data, &[&refuses], false);
    let error = secrets.put("mail", "hunter2").expect_err("not kept");
    assert!(error.to_string().contains("not here"), "{error}");
    assert!(!error.to_string().contains("hunter2"), "{error}");
    assert_eq!(secrets.holder("mail"), Ok(None));
}

/// Criterion 4: one copy, wherever it was before.
#[test]
fn keeping_anew_and_removing_leave_no_old_copy() {
    let data = Dir::new();
    let store = Fake::new(Holder::Keychain, Like::Refuses);
    let secrets = with(&data, &[&store], true);
    secrets.put("mail", "one").expect("kept");
    store.now(Like::Works);
    secrets.put("mail", "two").expect("kept");
    assert!(!data.file("mail").exists());
    secrets.put("mail", "three").expect("kept");
    assert_eq!(store.kept(), 1);
    assert_eq!(read(&secrets, "mail"), Some("three".to_owned()));
    secrets.remove("mail").expect("removed");
    assert_eq!(store.kept(), 0);
    assert_eq!(read(&secrets, "mail"), None);
    assert!(!data.file("mail.store").exists());
    secrets.remove("mail").expect("nothing to remove");
    // Back to the file when the store is gone.
    secrets.put("mail", "four").expect("kept");
    store.now(Like::Refuses);
    secrets.put("mail", "five").expect("kept");
    assert!(!data.file("mail.store").exists());
    assert_eq!(read(&secrets, "mail"), Some("five".to_owned()));
}

/// Criteria 4 and 5: a store that does not answer is an error that names it; nothing else is read.
#[test]
fn a_store_that_does_not_answer_is_an_error() {
    let data = Dir::new();
    let store = Fake::new(Holder::SecretService, Like::Works);
    let secrets = with(&data, &[&store], true);
    secrets.put("mail", "hunter2").expect("kept");
    store.now(Like::Refuses);
    std::fs::write(data.file("mail"), "an old one").expect("written");
    let error = secrets.get("mail").expect_err("not read");
    assert!(
        matches!(error, Error::Store(Holder::SecretService, _)),
        "{error:?}"
    );
    assert!(error.to_string().contains("key ring"), "{error}");
    assert!(secrets.remove("mail").is_err());
    assert_eq!(secrets.holder("mail"), Ok(Some(Holder::SecretService)));
}

/// Criterion 5: a record of a store that this computer does not have is not read.
#[test]
fn a_secret_of_another_system_is_an_error() {
    let data = Dir::new();
    let store = Fake::new(Holder::Keystore, Like::Works);
    with(&data, &[&store], false)
        .put("mail", "x")
        .expect("kept");
    let secrets = with(&data, &[], true);
    assert!(matches!(
        secrets.get("mail"),
        Err(Error::Store(Holder::Keystore, _))
    ));
}

/// Criterion 7.
#[test]
fn a_secret_is_not_in_its_debug_form() {
    let data = Dir::new();
    let secrets = with(&data, &[], true);
    secrets.put("mail", "hunter2").expect("kept");
    let secret = secrets.get("mail").expect("read").expect("there");
    assert!(!format!("{secret:?} {secrets:?}").contains("hunter2"));
}

/// Criterion 8, and names that are none.
#[test]
fn what_is_no_record_or_no_name_is_an_error() {
    let data = Dir::new();
    let secrets = with(&data, &[], true);
    std::fs::create_dir_all(data.0.join("secrets")).expect("made");
    for bytes in [
        &b""[..],
        b"keychain",
        b"nowhere\nx",
        b"\xff\xfe\n",
        b"file\nx",
    ] {
        std::fs::write(data.file("mail.store"), bytes).expect("written");
        assert!(
            matches!(secrets.get("mail"), Err(Error::Damaged(_))),
            "{bytes:?}"
        );
        assert!(secrets.holder("mail").is_err(), "{bytes:?}");
    }
    for name in ["", "../x", "a/b", "A", "x.store"] {
        assert!(matches!(secrets.put(name, "x"), Err(Error::Name)), "{name}");
        assert!(matches!(secrets.get(name), Err(Error::Name)), "{name}");
    }
}

/// Criterion 15.
#[cfg(unix)]
#[test]
fn a_directory_it_makes_is_the_owners() {
    use std::os::unix::fs::PermissionsExt;
    let data = Dir::new();
    let mode = |path: &PathBuf| std::fs::metadata(path).expect("there").permissions().mode();
    private_directory(&data.0.join("data")).expect("made");
    assert_eq!(mode(&data.0.join("data")) & 0o777, 0o700);
    // One that is there already is the crew's to set.
    std::fs::set_permissions(&data.0, std::fs::Permissions::from_mode(0o750)).expect("set");
    private_directory(&data.0).expect("there");
    assert_eq!(mode(&data.0) & 0o777, 0o750);
}

/// Criterion 4: a record of a store that is not here, as in a copied directory, can be removed.
#[test]
fn a_secret_of_another_system_can_be_removed() {
    let data = Dir::new();
    let store = Fake::new(Holder::Keychain, Like::Works);
    with(&data, &[&store], false)
        .put("mail", "x")
        .expect("kept");
    let secrets = with(&data, &[], true);
    secrets.remove("mail").expect("removed");
    assert_eq!(secrets.holder("mail"), Ok(None));
}

/// Criterion 4: a file that a crash left half written goes too.
#[test]
fn removing_takes_what_a_cut_write_left() {
    let data = Dir::new();
    let secrets = with(&data, &[], true);
    secrets.put("mail", "hunter2").expect("kept");
    std::fs::write(data.file("mail.part"), "hunter").expect("written");
    secrets.remove("mail").expect("removed");
    assert!(!data.file("mail.part").exists());
    let store = Fake::new(Holder::Keychain, Like::Works);
    let secrets = with(&data, &[&store], true);
    std::fs::write(data.file("mail.part"), "hunter").expect("written");
    secrets.put("mail", "hunter2").expect("kept");
    assert!(!data.file("mail.part").exists());
}

/// Criterion 4: a secret that stays is not said to be removed.
#[test]
fn a_file_that_cannot_be_removed_is_an_error() {
    let data = Dir::new();
    std::fs::create_dir_all(data.file("mail")).expect("made");
    assert!(with(&data, &[], true).remove("mail").is_err());
}

/// A name may have digits and hyphens.
#[test]
fn a_name_of_letters_digits_and_hyphens_is_taken() {
    let data = Dir::new();
    let secrets = with(&data, &[], true);
    secrets.put("mail-2", "x").expect("kept");
    assert_eq!(read(&secrets, "mail-2").as_deref(), Some("x"));
}

/// Criterion 15: a file where the directory would be is not a directory.
#[test]
fn a_file_in_the_way_of_a_directory_is_an_error() {
    let data = Dir::new();
    std::fs::create_dir_all(&data.0).expect("made");
    let path = data.0.join("data");
    std::fs::write(&path, "").expect("written");
    assert!(private_directory(&path).is_err());
}
