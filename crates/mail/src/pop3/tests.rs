//! SPEC-0287: reading a mailbox by POP3.

use super::{Listed, Pop3};
use crate::Error;
use crate::testing::Script;

/// Criterion 7: messages are listed and read, dots doubled by the server made single, and nothing
/// is deleted.
#[test]
fn a_mailbox_is_listed_and_read_without_deleting() {
    let mut script = Script::new(
        "+OK ready\r\n",
        &[
            "+OK\r\n",
            "+OK\r\n",
            "+OK\r\n1 aaa\r\n2 bbb\r\n.\r\n",
            "+OK\r\nSubject: x\r\n.\r\n",
            "+OK\r\nSubject: x\r\n\r\n..a\r\n.\r\n",
            "+OK bye\r\n",
        ],
    );
    let mut pop = Pop3::new(&mut script).unwrap();
    pop.sign_in("user", "pass").unwrap();
    let listed = pop.list().unwrap();
    let uid = |number, uid: &str| Listed {
        number,
        uid: uid.to_owned(),
    };
    assert_eq!(listed, [uid(1, "aaa"), uid(2, "bbb")]);
    assert_eq!(pop.header(2, 100).unwrap(), b"Subject: x\r\n");
    assert_eq!(pop.retrieve(2, 100).unwrap(), b"Subject: x\r\n\r\n.a\r\n");
    pop.quit().unwrap();
    assert!(!script.sent().contains("DELE"));
    assert_eq!(
        script.sent(),
        "USER user\r\nPASS pass\r\nUIDL\r\nTOP 2 0\r\nRETR 2\r\nQUIT\r\n"
    );
}

/// Criteria 3 and 8: a refused password, and a message over the limit.
#[test]
fn a_refused_password_and_too_large_a_message_are_said() {
    let mut script = Script::new("+OK\r\n", &["+OK\r\n", "-ERR no\r\n"]);
    let mut pop = Pop3::new(&mut script).unwrap();
    assert!(matches!(pop.sign_in("u", "p"), Err(Error::SignIn(_))));

    let mut script = Script::new("+OK\r\n", &["+OK\r\n0123456789\r\n.\r\n"]);
    let mut pop = Pop3::new(&mut script).unwrap();
    assert!(matches!(pop.retrieve(1, 8), Err(Error::TooLarge)));
}

/// Criterion 4: a password cannot add a command.
#[test]
fn a_password_with_a_line_break_is_not_sent() {
    let mut script = Script::new("+OK\r\n", &[]);
    let mut pop = Pop3::new(&mut script).unwrap();
    let signed = pop.sign_in("user", "pass\r\nDELE 1");
    assert!(matches!(signed, Err(Error::Unsendable(_))));
    assert!(script.sent().is_empty());
}

/// Criterion 3: a mailbox that another client holds has not refused the password.
#[test]
fn a_mailbox_in_use_is_not_a_wrong_password() {
    let mut script = Script::new("+OK\r\n", &["+OK\r\n", "-ERR [IN-USE] locked\r\n"]);
    let mut pop = Pop3::new(&mut script).unwrap();
    assert!(matches!(pop.sign_in("u", "p"), Err(Error::Refused(_))));
}

/// Criterion 8: a message of exactly the limit is read; one over it is read to its end, so that the
/// next command is answered.
#[test]
fn a_message_over_the_limit_leaves_the_conversation_in_step() {
    let mut script = Script::new(
        "+OK\r\n",
        &[
            "+OK\r\n0123456789\r\n.\r\n",
            "+OK\r\n0123456789\r\nmore\r\n.\r\n",
            "+OK\r\n",
        ],
    );
    let mut pop = Pop3::new(&mut script).unwrap();
    assert_eq!(pop.retrieve(1, 12).unwrap(), b"0123456789\r\n");
    assert!(matches!(pop.retrieve(2, 11), Err(Error::TooLarge)));
    pop.quit().unwrap();
}

/// Criterion 7: a mailbox of thousands of messages is listed.
#[test]
fn a_large_mailbox_is_listed() {
    let listed: String = (1..=8_000)
        .map(|n| format!("{n} 0123456789abcdef{n}\r\n"))
        .collect();
    let answer = format!("+OK\r\n{listed}.\r\n");
    let mut script = Script::new("+OK\r\n", &[&answer]);
    let mut pop = Pop3::new(&mut script).unwrap();
    assert_eq!(pop.list().unwrap().len(), 8_000);
}
