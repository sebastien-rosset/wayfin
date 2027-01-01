//! SPEC-0287: sending.

use super::Smtp;
use crate::Error;
use crate::testing::Script;

/// Criterion 2: the commands of a message sent, a line of a dot doubled.
#[test]
fn a_message_is_sent_as_the_protocol_says() {
    let mut script = Script::new(
        "220 hello\r\n",
        &[
            "250-mail.example\r\n250-STARTTLS\r\n250 AUTH PLAIN\r\n",
            "235 welcome\r\n",
            "250 ok\r\n",
            "250 ok\r\n",
            "354 go on\r\n",
            "250 queued\r\n",
            "221 bye\r\n",
        ],
    );
    let mut smtp = Smtp::new(&mut script).unwrap();
    smtp.hello("boat").unwrap();
    smtp.sign_in("user", "pass").unwrap();
    smtp.send(
        "boat@example.com",
        "query@saildocs.com",
        b"Subject: x\r\n\r\nsend GFS\n.\n",
    )
    .unwrap();
    smtp.quit();
    assert_eq!(
        script.sent(),
        "EHLO boat\r\nAUTH PLAIN AHVzZXIAcGFzcw==\r\nMAIL FROM:<boat@example.com>\r\n\
         RCPT TO:<query@saildocs.com>\r\nDATA\r\nSubject: x\r\n\r\nsend GFS\r\n..\r\n.\r\nQUIT\r\n"
    );
}

/// Criterion 3: a refused sign-in is told apart from another refusal.
#[test]
fn a_refused_sign_in_and_a_refused_message_are_told_apart() {
    let mut script = Script::new("220 hello\r\n", &["535 5.7.8 bad password\r\n"]);
    let mut smtp = Smtp::new(&mut script).unwrap();
    let refused = smtp.sign_in("user", "wrong");
    assert!(matches!(refused, Err(Error::SignIn(said)) if said.contains("bad password")));

    let mut script = Script::new("220 hello\r\n", &["250 ok\r\n", "550 no such\r\n"]);
    let mut smtp = Smtp::new(&mut script).unwrap();
    let refused = smtp.send("a@example.com", "b@example.com", b"x");
    assert!(matches!(refused, Err(Error::Refused(said)) if said.contains("550")));
}

/// Criterion 4: an address cannot add a command.
#[test]
fn an_address_with_a_line_break_is_not_sent() {
    let mut script = Script::new("220 hello\r\n", &[]);
    let mut smtp = Smtp::new(&mut script).unwrap();
    for to in [
        "a@example.com\r\nRSET",
        "a b@example.com",
        "nobody",
        "<a@b>",
    ] {
        let sent = smtp.send("boat@example.com", to, b"x");
        assert!(matches!(sent, Err(Error::Unsendable(_))), "{to:?}");
    }
    assert!(script.sent().is_empty());
}

/// Criterion 5: what is said before TLS is not taken as said inside it.
#[test]
fn an_answer_with_more_behind_it_does_not_start_tls() {
    let mut script = Script::new("220 hello\r\n", &["220 go\r\n250 injected\r\n"]);
    let smtp = Smtp::new(&mut script).unwrap();
    assert!(matches!(smtp.starttls(), Err(Error::Protocol(_))));
    let mut script = Script::new("220 hello\r\n", &["220 go\r\n"]);
    assert!(Smtp::new(&mut script).unwrap().starttls().is_ok());
}

/// Criteria 2 and 3: a carriage return alone does not end the message, and a code that says to
/// try later has not refused the password.
#[test]
fn a_lone_return_is_a_line_and_a_passing_refusal_is_not_a_sign_in_one() {
    let mut script = Script::new(
        "220 ok\r\n",
        &["250 ok\r\n", "250 ok\r\n", "354 go\r\n", "250 ok\r\n"],
    );
    let mut smtp = Smtp::new(&mut script).unwrap();
    smtp.send("a@example.com", "b@example.com", b"x\r.\rQUIT\r\n")
        .unwrap();
    assert!(script.sent().ends_with("DATA\r\nx\r\n..\r\nQUIT\r\n.\r\n"));

    let mut script = Script::new("220 ok\r\n", &["454 later\r\n"]);
    let mut smtp = Smtp::new(&mut script).unwrap();
    assert!(matches!(smtp.sign_in("u", "p"), Err(Error::Refused(_))));
}

/// Criterion 3: a refusal of several lines is said whole.
#[test]
fn a_reply_of_several_lines_is_said_whole() {
    let mut script = Script::new("220 ok\r\n", &["550-not\r\n550 here\r\n"]);
    let mut smtp = Smtp::new(&mut script).unwrap();
    match smtp.hello("boat") {
        Err(Error::Refused(said)) => assert_eq!(said, "550 not here"),
        other => panic!("{other:?}"),
    }
}
