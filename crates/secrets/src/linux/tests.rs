//! SPEC-0311, criteria 9 to 11: the systemd credential service, with a stand-in on a socket.

use std::io::{Read, Write};
use std::os::unix::net::UnixListener;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{Value, json};

use super::systemd::{Systemd, encrypted};
use crate::{Holder, Store, base64};

/// The first bytes of a blob say how it was encrypted (systemd's `creds-util.h`).
const HOST: u128 = 0x55b9_ed1d_3859_4d43_a831_9d2e_bb33_2ac6;
const HOST_AND_TPM: u128 = 0xef4a_c136_79a9_480e_a7db_6889_7f9f_165d;
const HOST_AND_TPM_KEY: u128 = 0xadbc_4ca3_efb6_4201_ba88_1b6f_2e40_95ea;
const NULL: u128 = 0x0584_69da_f6f5_4324_8005_49da_0f8e_a2fb;
const HOST_UNSCOPED: u128 = 0x5a1c_6a86_df9d_4096_b1d5_a65e_0862_f19a;

fn blob(id: u128) -> String {
    let mut bytes = id.to_be_bytes().to_vec();
    bytes.extend_from_slice(b"sealed");
    base64::encode(&bytes)
}

/// A service that answers each connection with the next reply, and gives back what it was asked.
fn service(replies: Vec<Vec<u8>>) -> (PathBuf, std::thread::JoinHandle<Vec<Value>>) {
    static MADE: AtomicU64 = AtomicU64::new(0);
    let n = MADE.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!("creds-{}-{n}", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let listener = UnixListener::bind(&path).expect("bind");
    let asked = std::thread::spawn(move || {
        replies
            .into_iter()
            .map(|reply| {
                let (mut stream, _) = listener.accept().expect("accept");
                let mut request = Vec::new();
                let mut byte = [0];
                while stream.read(&mut byte).expect("read") == 1 && byte[0] != 0 {
                    request.push(byte[0]);
                }
                stream.write_all(&reply).expect("write");
                serde_json::from_slice(&request).expect("JSON")
            })
            .collect()
    });
    (path, asked)
}

fn reply(parameters: &Value) -> Vec<u8> {
    let mut bytes = json!({ "parameters": parameters }).to_string().into_bytes();
    bytes.push(0);
    bytes
}

/// Criterion 10: a credential of the engine's own user is asked for and read back.
#[test]
fn a_credential_of_our_own_user_is_kept_and_read() {
    let sealed = blob(HOST);
    let (path, asked) = service(vec![
        reply(&json!({ "blob": sealed })),
        reply(&json!({ "data": base64::encode(b"hunter2") })),
    ]);
    let store = Systemd::at(path);
    let (holder, record) = store.put("mail", b"hunter2").expect("kept");
    assert_eq!(
        (holder, record.as_str()),
        (Holder::SystemdHostKey, sealed.as_str())
    );
    assert_eq!(
        store.get("mail", holder, &record).expect("read"),
        b"hunter2"
    );
    let asked = asked.join().expect("served");
    assert_eq!(asked[0]["method"], "io.systemd.Credentials.Encrypt");
    assert_eq!(asked[0]["parameters"]["name"], "mail");
    assert_eq!(asked[0]["parameters"]["scope"], "user");
    assert_eq!(asked[0]["parameters"]["data"], base64::encode(b"hunter2"));
    assert_eq!(asked[1]["method"], "io.systemd.Credentials.Decrypt");
    assert_eq!(asked[1]["parameters"]["blob"], sealed);
    assert_eq!(asked[1]["parameters"]["scope"], "user");
}

/// Criterion 10: which key sealed it is what it is held by, and no other blob is taken.
#[test]
fn only_a_blob_of_the_host_key_or_a_tpm_is_taken() {
    for (id, holder) in [
        (HOST, Holder::SystemdHostKey),
        (HOST_AND_TPM, Holder::SystemdTpm),
        (HOST_AND_TPM_KEY, Holder::SystemdTpm),
    ] {
        assert_eq!(
            encrypted(&reply(&json!({ "blob": blob(id) })))
                .expect("taken")
                .0,
            holder
        );
    }
    for id in [NULL, HOST_UNSCOPED, 0] {
        assert!(
            encrypted(&reply(&json!({ "blob": blob(id) }))).is_err(),
            "{id:x}"
        );
    }
}

/// Criterion 10: an error, a cut answer, nonsense and no service pass the store over.
#[test]
fn an_answer_that_is_none_is_an_error() {
    let error = json!({ "error": "io.systemd.Credentials.BadScope", "parameters": {} });
    let mut error = error.to_string().into_bytes();
    error.push(0);
    let cut = reply(&json!({ "blob": blob(HOST) }))[..20].to_vec();
    for bytes in [
        error,
        cut,
        b"nonsense\0".to_vec(),
        reply(&json!({ "blob": "!!" })),
        vec![0],
    ] {
        let (path, asked) = service(vec![bytes.clone()]);
        assert!(Systemd::at(path).put("mail", b"x").is_err(), "{bytes:?}");
        asked.join().expect("served");
    }
    assert!(
        Systemd::at("/nonexistent/socket".into())
            .put("mail", b"x")
            .is_err()
    );
}

/// Criterion 10: an answer is read up to 128 KiB, and no further.
#[test]
fn an_answer_has_a_longest_length() {
    const LONGEST: usize = 128 << 10;
    let sized = |length: usize| {
        let mut bytes = reply(&json!({ "blob": blob(HOST), "more": "" }));
        let more = "x".repeat(length - bytes.len());
        bytes = reply(&json!({ "blob": blob(HOST), "more": more }));
        assert_eq!(bytes.len(), length);
        bytes
    };
    let (path, asked) = service(vec![sized(LONGEST)]);
    Systemd::at(path).put("mail", b"x").expect("taken");
    asked.join().expect("served");

    // The service may find the connection closed before it has written all of it.
    let (path, _) = service(vec![sized(LONGEST + 1)]);
    let why = Systemd::at(path).put("mail", b"x").expect_err("too long");
    assert!(why.contains("cut its answer"), "{why}");
}

/// Criterion 10: a service that closes before the end of its answer is not waited for.
#[test]
fn an_answer_that_stops_short_is_cut() {
    let cut = reply(&json!({ "blob": blob(HOST) }))[..20].to_vec();
    let (path, asked) = service(vec![cut]);
    let why = Systemd::at(path).put("mail", b"x").expect_err("cut");
    assert!(why.contains("cut its answer"), "{why}");
    asked.join().expect("served");
}

/// Criterion 9: systemd's service first, then the Secret Service.
#[test]
fn the_stores_are_systemd_then_the_key_ring() {
    let stores = super::stores();
    let holds = |holder| stores.iter().position(|store| store.holds(holder));
    assert_eq!(holds(Holder::SystemdTpm), Some(0));
    assert_eq!(holds(Holder::SystemdHostKey), Some(0));
    assert_eq!(holds(Holder::SecretService), Some(1));
    assert_eq!(stores.len(), 2);
}

/// Criterion 11: without a session bus the key ring is not asked for.
#[test]
fn a_computer_without_a_desktop_session_has_no_bus() {
    use super::secret_service::session_bus;
    assert!(!session_bus(|_| None));
    assert!(!session_bus(|_| Some("".into())));
    assert!(!session_bus(|name| {
        (name == "XDG_RUNTIME_DIR").then(|| "/nonexistent".into())
    }));
    assert!(session_bus(|name| {
        (name == "DBUS_SESSION_BUS_ADDRESS").then(|| "unix:path=/run/bus".into())
    }));
}
