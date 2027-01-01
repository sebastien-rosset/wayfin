//! SPEC-0287: reading a mailbox by IMAP.

use super::{Imap, Mailbox};
use crate::Error;
use crate::testing::Script;

/// Criterion 6: the inbox is opened to read only, searched and read without marking anything.
#[test]
fn the_inbox_is_read_without_changing_it() {
    let mut script = Script::new(
        "* OK ready\r\n",
        &[
            "a1 OK signed in\r\n",
            "* 3 EXISTS\r\n* OK [UIDVALIDITY 7] ok\r\n* OK [UIDNEXT 41] next\r\n\
             a2 OK [READ-ONLY] done\r\n",
            "* SEARCH 40 12\r\na3 OK done\r\n",
            "* 3 FETCH (UID 40 BODY[] {12}\r\nSubject: x\r\n)\r\na4 OK done\r\n",
            "* BYE\r\na5 OK done\r\n",
        ],
    );
    let mut imap = Imap::new(&mut script).unwrap();
    imap.sign_in("boat@example.com", "pa\"ss").unwrap();
    assert_eq!(
        imap.examine_inbox().unwrap(),
        Mailbox {
            validity: 7,
            next: 41
        }
    );
    // The 12 is what `n:*` gives back though it is before `n`.
    assert_eq!(
        imap.search_from("query-reply@saildocs.com", 20).unwrap(),
        [40]
    );
    assert_eq!(imap.retrieve(40, 100).unwrap(), b"Subject: x\r\n");
    imap.logout();
    assert_eq!(
        script.sent(),
        "a1 LOGIN \"boat@example.com\" \"pa\\\"ss\"\r\na2 EXAMINE INBOX\r\n\
         a3 UID SEARCH UID 20:* FROM \"query-reply@saildocs.com\"\r\n\
         a4 UID FETCH 40 (BODY.PEEK[])\r\na5 LOGOUT\r\n"
    );
}

/// Criteria 3 and 8: a refused password, and a message over the limit.
#[test]
fn a_refused_password_and_too_large_a_message_are_said() {
    let mut script = Script::new("* OK\r\n", &["a1 NO [AUTHENTICATIONFAILED] bad\r\n"]);
    let mut imap = Imap::new(&mut script).unwrap();
    assert!(matches!(imap.sign_in("u", "p"), Err(Error::SignIn(_))));

    let mut script = Script::new("* OK\r\n", &["* 1 FETCH (BODY[] {4000000000}\r\n"]);
    let mut imap = Imap::new(&mut script).unwrap();
    assert!(matches!(imap.retrieve(1, 1000), Err(Error::TooLarge)));
}

/// Criterion 8: a length that a server makes up does not overflow the count, nor make it wait.
#[test]
fn a_made_up_length_is_too_large() {
    let lengths = format!("* 1 FETCH (BODY[] {{1}}\r\nx {{{}}}\r\n", usize::MAX);
    let mut script = Script::new("", &[&lengths]);
    let mut imap = Imap::resume(&mut script);
    assert!(matches!(imap.retrieve(1, 100), Err(Error::TooLarge)));
}

/// Criterion 3: a name that is not ASCII is sent as a literal, once the server says to go on.
#[test]
fn a_password_that_is_not_ascii_is_sent_as_a_literal() {
    let mut script = Script::new("* OK\r\n", &["+ go\r\n", "a1 OK in\r\n"]);
    let mut imap = Imap::new(&mut script).unwrap();
    imap.sign_in("user", "pé").unwrap();
    assert_eq!(script.sent(), "a1 LOGIN \"user\" {3}\r\npé\r\n");

    let mut script = Script::new("* OK\r\n", &["a1 NO no literals\r\n"]);
    let mut imap = Imap::new(&mut script).unwrap();
    assert!(matches!(imap.sign_in("user", "pé"), Err(Error::SignIn(_))));
}

/// Criterion 8: the text around literals and the lines of an answer are counted to their limits.
#[test]
fn an_answer_is_read_up_to_its_limits() {
    let retrieve = |answer: String, most| {
        let mut script = Script::new("", &[&answer]);
        Imap::resume(&mut script).retrieve(1, most)
    };
    let message = "x".repeat(500);
    let fetched = format!("* 1 FETCH (BODY[] {{500}}\r\n{message})\r\na1 OK\r\n");
    assert_eq!(retrieve(fetched.clone(), 500).unwrap(), message.as_bytes());
    assert!(matches!(retrieve(fetched, 499), Err(Error::TooLarge)));

    let around = |length| {
        let long = "A".repeat(length);
        retrieve(
            format!("* 1 FETCH {long} {{1}}\r\nx {{1}}\r\ny)\r\na1 OK\r\n"),
            100,
        )
    };
    // The first literal leaves its line as the text before it and two characters.
    assert!(around(super::MOST_SAID - 13).is_ok());
    assert!(matches!(
        around(super::MOST_SAID - 12),
        Err(Error::TooLarge)
    ));

    // Untagged lines of 1,000 bytes: as many as fit in the allowance, and one more.
    let search = |more: &str| {
        let line = format!("* {}\r\n", "y".repeat(998));
        let answer = format!("{}{more}a1 OK\r\n", line.repeat(1_000));
        let mut script = Script::new("", &[&answer]);
        Imap::resume(&mut script).examine_inbox()
    };
    assert!(matches!(search(""), Err(Error::Protocol(_))));
    assert!(matches!(search("*\r\n"), Err(Error::TooLarge)));
}
