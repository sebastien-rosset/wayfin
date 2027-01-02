//! SPEC-0287: the mail account and its connections.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::Arc;

use engine_api::{
    MailChange, MailError, MailProtocol, MailRead, MailSecurity, MailServer, SecretHolder,
};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use rustls::{RootCertStore, ServerConfig, ServerConnection, StreamOwned};

use super::testing::{Directory, PASSWORD, Server};
use super::{Mail, Session};

/// Criterion 10: the account is kept and read back, its password apart and private.
#[test]
fn an_account_is_kept_and_its_password_apart_and_private() {
    let (data, server) = (Directory::new("account"), Server::start());
    let mut mail = Mail::new(&data.0);
    assert_eq!(mail.account(), Ok(None));
    assert_eq!(mail.test_account(), Err(MailError::NotSet));
    let account = server.account(MailProtocol::Imap);
    mail.set_account(&account, Some(PASSWORD)).expect("set");
    assert_eq!(mail.account(), Ok(Some(account.clone())));
    let written = std::fs::read_to_string(data.0.join("mail.toml")).expect("written");
    assert!(!written.contains(PASSWORD), "{written}");
    let secret = data.0.join("secrets/mail-password");
    assert_eq!(std::fs::read_to_string(&secret).expect("kept"), PASSWORD);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&secret)
            .expect("there")
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
    }
    // No password given keeps the one that is there; an empty one removes it.
    mail.set_account(&account, None).expect("set");
    assert_eq!(std::fs::read_to_string(&secret).expect("kept"), PASSWORD);
    // A kept password is not sent to another server.
    let mut moved = account.clone();
    moved.outgoing.host = "192.168.9.9".to_owned();
    let set = mail.set_account(&moved, None);
    assert!(matches!(set, Err(MailError::BadRequest(_))), "{set:?}");
    assert_eq!(mail.account(), Ok(Some(account.clone())));
    mail.set_account(&account, Some("")).expect("set");
    assert!(!secret.exists());
    mail.set_account(&account, Some(PASSWORD)).expect("set");
    mail.remove_account().expect("removed");
    assert_eq!(mail.account(), Ok(None));
    assert!(!secret.exists());
}

/// Criterion 10: what is no account is not taken.
#[test]
fn what_is_no_account_is_refused() {
    let (data, server) = (Directory::new("refused"), Server::start());
    let good = server.account(MailProtocol::Imap);
    let mut bad = vec![good.clone(); 5];
    bad[0].address = "nobody".to_owned();
    bad[1].outgoing.host = String::new();
    bad[2].incoming.port = 0;
    bad[3].check_every = 59_999;
    bad[4].give_up_after = good.check_every - 1;
    for account in bad {
        let set = Mail::new(&data.0).set_account(&account, Some("x"));
        assert!(matches!(set, Err(MailError::BadRequest(_))), "{account:?}");
    }
    let set = Mail::new(&data.0).set_account(&good, Some("a\nb"));
    assert!(matches!(set, Err(MailError::BadRequest(_))));
    assert_eq!(Mail::new(&data.0).account(), Ok(None));
}

/// Criterion 11: without TLS only a server on the boat's network is spoken to.
#[test]
fn a_server_far_away_is_not_spoken_to_without_tls() {
    for address in [
        "127.0.0.1",
        "10.1.1.1",
        "192.168.0.2",
        "169.254.1.1",
        "::1",
        "fd00::1",
    ] {
        assert!(
            super::near(address.parse().expect("an address")),
            "{address}"
        );
    }
    for address in ["8.8.8.8", "100.64.0.1", "2001:db8::1", "::ffff:8.8.8.8"] {
        assert!(
            !super::near(address.parse().expect("an address")),
            "{address}"
        );
    }
    let (data, server) = (Directory::new("far"), Server::start());
    let mut account = server.account(MailProtocol::Imap);
    account.outgoing.host = "8.8.8.8".to_owned();
    let mut mail = Mail::new(&data.0);
    mail.set_account(&account, Some(PASSWORD)).expect("set");
    assert!(matches!(mail.test_account(), Err(MailError::BadRequest(_))));
}

/// Criterion 12: both servers are signed in to, over either protocol, and a wrong password and a
/// server that is not there are told apart.
#[test]
fn an_account_is_tested_against_both_servers() {
    let (data, server) = (Directory::new("test"), Server::start());
    let mut mail = Mail::new(&data.0);
    for protocol in [MailProtocol::Imap, MailProtocol::Pop3] {
        mail.set_account(&server.account(protocol), Some(PASSWORD))
            .expect("set");
        assert_eq!(mail.test_account(), Ok(()), "{protocol:?}");
        mail.set_account(&server.account(protocol), Some("wrong"))
            .expect("set");
        assert!(matches!(mail.test_account(), Err(MailError::SignIn(_))));
    }
    assert!(server.mailbox.lock().expect("the mailbox").sent.is_empty());
    let mut account = server.account(MailProtocol::Imap);
    // A port that was just closed.
    account.outgoing.port = TcpListener::bind("127.0.0.1:0")
        .and_then(|listener| listener.local_addr())
        .expect("a port")
        .port();
    mail.set_account(&account, Some(PASSWORD)).expect("set");
    assert!(matches!(
        mail.test_account(),
        Err(MailError::Unreachable(_))
    ));
}

/// A server that speaks SMTP over TLS, from the start or after `STARTTLS`.
fn tls_server(starttls: bool) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
    let port = listener.local_addr().expect("an address").port();
    let certificate = CertificateDer::from(include_bytes!("testdata/localhost.der").to_vec());
    let key = PrivateKeyDer::from(PrivatePkcs8KeyDer::from(
        include_bytes!("testdata/localhost-key.der").to_vec(),
    ));
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let config = ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .expect("versions")
        .with_no_client_auth()
        .with_single_cert(vec![certificate], key)
        .expect("a certificate");
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("a caller");
        if starttls {
            let mut lines = BufReader::new(stream.try_clone().expect("the stream"));
            let mut line = String::new();
            stream.write_all(b"220 ready\r\n").expect("said");
            lines.read_line(&mut line).expect("EHLO");
            stream.write_all(b"250 STARTTLS\r\n").expect("said");
            lines.read_line(&mut line).expect("STARTTLS");
            stream.write_all(b"220 go\r\n").expect("said");
        }
        let connection = ServerConnection::new(Arc::new(config)).expect("TLS");
        let mut secured = BufReader::new(StreamOwned::new(connection, stream));
        let mut answer = |text: &str| {
            secured.get_mut().write_all(text.as_bytes()).ok()?;
            let mut line = String::new();
            secured.read_line(&mut line).ok()?;
            Some(line)
        };
        let greeting = if starttls { "" } else { "220 ready\r\n" };
        // The client speaks first after STARTTLS.
        answer(greeting);
        answer("250 ok\r\n");
        answer("235 in\r\n");
        answer("221 bye\r\n");
    });
    port
}

/// Criterion 13: a server whose certificate is trusted is spoken to over TLS, asked for from the
/// start or after, and one that is not trusted is not.
#[test]
fn tls_is_used_from_the_start_or_after_starttls() {
    let data = Directory::new("tls");
    let mut mail = Mail::new(&data.0);
    let mut roots = RootCertStore::empty();
    roots
        .add(CertificateDer::from(
            include_bytes!("testdata/ca.der").to_vec(),
        ))
        .expect("a root");
    let roots = Arc::new(roots);
    for security in [MailSecurity::Tls, MailSecurity::StartTls] {
        for trusted in [true, false] {
            let mut account = Server::start().account(MailProtocol::Imap);
            account.outgoing = MailServer {
                host: "localhost".to_owned(),
                port: tls_server(security == MailSecurity::StartTls),
                security,
            };
            mail.set_account(&account, Some(PASSWORD)).expect("set");
            let session = mail.session().expect("read").expect("set");
            let session = Session {
                roots: trusted.then(|| Arc::clone(&roots)),
                ..session
            };
            let connected = session.smtp().map(mail::smtp::Smtp::quit);
            if trusted {
                assert_eq!(connected, Ok(()), "{security:?}");
            } else {
                assert!(connected.is_err(), "{security:?}");
            }
        }
    }
}

/// SPEC-0311, criterion 13: what holds the password is told, and it is in no debug form.
#[test]
fn what_holds_the_password_is_told() {
    let (data, server) = (Directory::new("holder"), Server::start());
    let mut mail = Mail::new(&data.0);
    let account = server.account(MailProtocol::Imap);
    assert_eq!(mail.password_holder(), Ok(None));
    mail.set_account(&account, Some(PASSWORD)).expect("set");
    assert_eq!(mail.password_holder(), Ok(Some(SecretHolder::PrivateFile)));
    let session = mail.session().expect("read").expect("there");
    assert!(!format!("{session:?}").contains(PASSWORD));
}
