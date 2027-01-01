//! SPEC-0287: a forecast asked by email, from the job to the stored forecast.

use std::cell::Cell;

use engine_api::{
    Area, Download, EmailForecast, ForecastModel, ForecastRead, Held, Job, JobChange, JobError,
    JobId, JobRead, JobRequest, JobState, MailChange, MailProgress, MailProtocol, NewJob,
};

use crate::jobs::{Outcome, Queue};
use crate::mailbox::Mail;
use crate::mailbox::testing::{Directory, PASSWORD, Server, grib, reply};

const MINUTE: i64 = 60_000;
/// Saildocs answers under the request without its `send`.
const SUBJECT: &str = "GFS:34N,36N,122W,119W|0.25,0.25|0,3..48|WIND,PRMSL,GUST";

fn wanted() -> EmailForecast {
    EmailForecast {
        download: Download {
            model: ForecastModel::Gfs,
            area: Area {
                south: 34.0,
                north: 36.0,
                west: -122.0,
                east: -119.0,
            },
            wind: true,
            waves: false,
            hours: 48,
            step: 3,
        },
        spacing: 0.25,
    }
}

fn job() -> NewJob<engine_api::When> {
    NewJob {
        request: JobRequest::Email(wanted()),
        priority: 0,
        not_before: None,
        every: None,
        regardless: true,
    }
}

fn open(data: &Directory) -> Queue {
    Queue::open(&data.0).expect("open")
}

fn only(data: &Directory) -> Job {
    let jobs = open(data).jobs().expect("jobs");
    assert_eq!(jobs.len(), 1, "{jobs:?}");
    jobs.into_iter().next().expect("one")
}

/// Runs the due jobs at `now`; how many.
fn run(data: &Directory, now: i64) -> usize {
    let never = |_: &JobRequest, _: Option<u64>, _: &mut dyn FnMut(usize, usize) -> bool| {
        Outcome::Refused("no download was asked for".to_owned())
    };
    let clock = Cell::new(now);
    let now = clock.into_inner();
    open(data)
        .run_with(&|| now, &never, &|| true)
        .expect("run")
        .expect("alone")
}

fn forecasts(data: &Directory) -> usize {
    crate::forecasts(&data.0)
        .expect("open")
        .datasets()
        .expect("list")
        .len()
}

fn cycle(protocol: MailProtocol) {
    let name = format!("cycle-{protocol:?}");
    let (data, server) = (Directory::new(&name), Server::start());
    // What was there before is not taken for the reply, whatever it says.
    server.deliver(&reply(SUBJECT, "an older reply", Some(b"GRIB damaged")));
    open(&data).add(&job()).expect("added");
    assert_eq!(only(&data).held, Some(Held::NoMailAccount));
    assert_eq!(run(&data, 0), 0);
    let Some(MailProgress::ToSend(request)) = only(&data).mail else {
        panic!("{:?}", only(&data));
    };
    assert_eq!(request.body, format!("send {SUBJECT}"));

    data.account(&server, protocol);
    assert_eq!(only(&data).held, None);
    assert_eq!(run(&data, 1_000), 1);
    let sent = server.mailbox.lock().expect("the mailbox").sent.clone();
    assert_eq!(sent.len(), 1);
    assert!(sent[0].contains("To: <query@saildocs.com>"), "{}", sent[0]);
    assert!(
        sent[0].ends_with(&format!("\n\nsend {SUBJECT}\n")),
        "{}",
        sent[0]
    );
    let after = only(&data);
    assert_eq!(after.state, JobState::Waiting);
    assert_eq!(after.not_before, Some(1_000 + MINUTE));
    assert!(matches!(
        after.mail,
        Some(MailProgress::Awaiting { sent_at: 1_000, .. })
    ));

    // Not looked for before its time; then nothing is there, and it waits again.
    assert_eq!(run(&data, 30_000), 0);
    assert_eq!(run(&data, 2 * MINUTE), 1);
    assert_eq!(only(&data).state, JobState::Waiting);

    server.deliver(&reply("GFS:1N,2N,3W,4W", "another request", Some(&grib())));
    server.deliver(&reply(SUBJECT, "Grib extracted", Some(&grib())));
    assert_eq!(run(&data, 4 * MINUTE), 1);
    let done = only(&data);
    assert_eq!(
        (done.state, done.mail),
        (JobState::Done, None),
        "{:?}",
        done.problem
    );
    assert_eq!(forecasts(&data), 1);
    assert_eq!(server.mailbox.lock().expect("the mailbox").sent.len(), 1);
    let commands = server.commands();
    assert!(!commands.contains("DELE"), "{commands}");
    assert!(!commands.contains("SELECT"), "{commands}");
    assert_eq!(
        server.mailbox.lock().expect("the mailbox").messages.len(),
        3
    );
}

/// Criteria 6, 14 and 16: over IMAP the request is sent, the reply found and imported, and
/// nothing in the mailbox changed.
#[test]
fn a_request_is_sent_and_its_reply_imported_over_imap() {
    cycle(MailProtocol::Imap);
}

/// Criteria 14 and 16: the same over POP3.
#[test]
fn a_request_is_sent_and_its_reply_imported_over_pop3() {
    cycle(MailProtocol::Pop3);
}

/// Criterion 15: a POP3 account that says so removes the reply it collected, and only that.
#[test]
fn a_collected_reply_is_removed_from_pop3_when_the_account_says_so() {
    let (data, server) = (Directory::new("delete"), Server::start());
    server.deliver("Subject: mine\r\n\r\nkeep me\r\n");
    let mut account = server.account(MailProtocol::Pop3);
    account.delete_collected = true;
    Mail::new(&data.0)
        .set_account(&account, Some(PASSWORD))
        .expect("set");
    open(&data).add(&job()).expect("added");
    run(&data, 0);
    server.deliver(&reply(SUBJECT, "Grib extracted", Some(&grib())));
    run(&data, 2 * MINUTE);
    assert_eq!(only(&data).state, JobState::Done);
    let mailbox = server.mailbox.lock().expect("the mailbox");
    assert_eq!(mailbox.messages.len(), 1);
    assert!(mailbox.messages[0].1.starts_with(b"Subject: mine"));
}

/// Criterion 17: a reply with no forecast fails the job with what it says, no reply is given up
/// after the account's time, and a resumed job asks again.
#[test]
fn an_error_reply_or_no_reply_fails_the_job() {
    let (data, server) = (Directory::new("failed"), Server::start());
    data.account(&server, MailProtocol::Imap);
    open(&data).add(&job()).expect("added");
    run(&data, 0);
    server.deliver(&reply(SUBJECT, "Error: Incorrect syntax", None));
    run(&data, 2 * MINUTE);
    let failed = only(&data);
    assert_eq!(failed.state, JobState::Failed);
    assert!(
        failed
            .problem
            .as_ref()
            .is_some_and(|p| p.contains("Incorrect syntax")),
        "{failed:?}"
    );

    open(&data).resume(failed.id).expect("resumed");
    assert_eq!(run(&data, 10 * MINUTE), 1);
    assert_eq!(server.mailbox.lock().expect("the mailbox").sent.len(), 2);
    run(&data, 12 * MINUTE);
    assert_eq!(only(&data).state, JobState::Waiting);
    run(&data, 70 * MINUTE);
    let given_up = only(&data);
    assert_eq!(given_up.state, JobState::Failed);
    assert_eq!(given_up.problem.as_deref(), Some("no reply in 1 hours"));
}

/// Criteria 18 and 19: a server that is not there is tried later; a refused sign-in is not tried
/// again by itself.
#[test]
fn a_lost_connection_is_tried_later_and_a_wrong_password_is_not() {
    let (data, server) = (Directory::new("lost"), Server::start());
    let mut account = server.account(MailProtocol::Imap);
    let port = account.incoming.port;
    account.incoming.port = 1;
    let mut mail = Mail::new(&data.0);
    mail.set_account(&account, Some(PASSWORD)).expect("set");
    open(&data).add(&job()).expect("added");
    run(&data, 0);
    let short = only(&data);
    assert_eq!(
        (short.state, short.not_before),
        (JobState::Waiting, Some(MINUTE))
    );
    assert!(server.mailbox.lock().expect("the mailbox").sent.is_empty());

    account.incoming.port = port;
    mail.set_account(&account, Some("wrong")).expect("set");
    run(&data, 2 * MINUTE);
    assert_eq!(only(&data).state, JobState::Failed);
}

/// Criterion 20: without an account the client sends the request and gives the reply.
#[test]
fn a_request_sent_by_hand_is_answered_by_hand() {
    let data = Directory::new("hand");
    let id = open(&data).add(&job()).expect("added");
    open(&data).sent_at(id, 5_000).expect("sent");
    assert!(matches!(
        only(&data).mail,
        Some(MailProgress::Awaiting { sent_at: 5_000, .. })
    ));
    let refused = open(&data).answered(id, b"no forecast", 6_000);
    assert!(
        matches!(refused, Err(JobError::BadRequest(_))),
        "{refused:?}"
    );
    assert!(only(&data).mail.is_some());
    let imported = open(&data).answered(id, &grib(), 6_000).expect("imported");
    // Wind, pressure and gusts at each of the 17 times asked for.
    assert_eq!(imported.added, 51);
    assert_eq!(only(&data).state, JobState::Done);
    assert_eq!(forecasts(&data), 1);
    assert!(matches!(
        open(&data).sent_at(JobId(99), 0),
        Err(JobError::NotFound(_))
    ));
}

/// Criterion 20: a request sent by hand is collected once an account is set, from a reply dated
/// about then.
#[test]
fn a_request_sent_by_hand_is_collected_by_an_account_set_later() {
    let (data, server) = (Directory::new("later"), Server::start());
    let id = open(&data).add(&job()).expect("added");
    let sent = 1_798_759_805_000;
    open(&data).sent_at(id, sent).expect("sent");
    let dated = |date: &str| {
        reply(SUBJECT, "Grib extracted", Some(&grib())).replacen(
            "Subject:",
            &format!("Date: {date}\r\nSubject:"),
            1,
        )
    };
    data.account(&server, MailProtocol::Imap);
    server.deliver(&dated("Mon, 28 Dec 2026 10:00:00 +0000"));
    open(&data).resume(id).expect("resumed");
    run(&data, sent + MINUTE);
    assert_eq!(only(&data).state, JobState::Waiting);
    server.deliver(&dated("Fri, 1 Jan 2027 00:00:00 +0000"));
    run(&data, sent + 3 * MINUTE);
    assert_eq!(only(&data).state, JobState::Done);
    assert!(server.mailbox.lock().expect("the mailbox").sent.is_empty());
}

/// Criteria 21 and 22: a repeating job sends again, and the download rules hold it as weather.
#[test]
fn an_email_job_repeats_and_follows_the_download_rules() {
    let (data, server) = (Directory::new("repeat"), Server::start());
    data.account(&server, MailProtocol::Imap);
    let mut held = job();
    held.regardless = false;
    held.every = Some(6 * 60 * MINUTE);
    open(&data).add(&held).expect("added");
    // An unmarked connection starts nothing.
    assert_eq!(run(&data, 0), 0);
    let mut queue = open(&data);
    let mut policy = queue.policy().expect("policy");
    policy.connection = engine_api::ConnectionClass::Free;
    queue.set_policy(&policy).expect("set");
    assert_eq!(run(&data, 0), 1);
    server.deliver(&reply(SUBJECT, "Grib extracted", Some(&grib())));
    run(&data, 2 * MINUTE);
    let again = only(&data);
    assert_eq!(again.state, JobState::Waiting);
    assert_eq!(again.not_before, Some(2 * MINUTE + 6 * 60 * MINUTE));
    assert!(matches!(again.mail, Some(MailProgress::ToSend(_))));
    run(&data, 7 * 60 * MINUTE);
    assert_eq!(server.mailbox.lock().expect("the mailbox").sent.len(), 2);
}

/// Criterion 23: a request that Saildocs is not asked for is not added.
#[test]
fn a_job_that_cannot_be_asked_by_email_is_not_added() {
    let data = Directory::new("bad");
    let mut bad = wanted();
    bad.spacing = 0.3;
    let added = open(&data).add(&NewJob {
        request: JobRequest::Email(bad),
        ..job()
    });
    assert!(matches!(added, Err(JobError::BadRequest(_))), "{added:?}");
}

/// Criteria 14 and 17: an older reply is not taken from a mailbox that the request was not sent
/// from, and a mailbox full of other mail is read through to the reply over several looks.
#[test]
fn another_mailbox_and_a_full_one_are_read_right() {
    let (data, server) = (Directory::new("other"), Server::start());
    data.account(&server, MailProtocol::Pop3);
    open(&data).add(&job()).expect("added");
    let sent = 1_798_759_805_000;
    run(&data, sent);
    server.deliver(&reply(SUBJECT, "Grib extracted", Some(&grib())));
    // More than one look reads.
    for _ in 0..30 {
        server.deliver("Subject: news\r\n\r\nhello\r\n");
    }
    run(&data, sent + 2 * MINUTE);
    assert_eq!(only(&data).state, JobState::Waiting);
    run(&data, sent + 4 * MINUTE);
    assert_eq!(only(&data).state, JobState::Done);

    let (data, other) = (Directory::new("switched"), Server::start());
    data.account(&server, MailProtocol::Pop3);
    open(&data).add(&job()).expect("added");
    run(&data, sent);
    other.deliver(&reply(SUBJECT, "Grib extracted", Some(&grib())).replacen(
        "Subject:",
        "Date: Mon, 28 Dec 2026 10:00:00 +0000\r\nSubject:",
        1,
    ));
    data.account(&other, MailProtocol::Imap);
    run(&data, sent + 2 * MINUTE);
    assert_eq!(only(&data).state, JobState::Waiting);
}

/// Criteria 14 and 22: a message from someone else is not the reply, whatever its subject, and a
/// reply over the budget of a metered connection is not asked for.
#[test]
fn only_saildocs_answers_and_the_budget_holds_a_request() {
    let (data, server) = (Directory::new("sender"), Server::start());
    data.account(&server, MailProtocol::Imap);
    let mut held = job();
    held.regardless = false;
    open(&data).add(&held).expect("added");
    let mut queue = open(&data);
    let mut policy = queue.policy().expect("policy");
    policy.connection = engine_api::ConnectionClass::Metered;
    policy.metered_budget = Some(10);
    queue.set_policy(&policy).expect("set");
    assert_eq!(run(&data, 0), 0);
    assert!(matches!(only(&data).held, Some(Held::Budget(size)) if size > 10));

    policy.metered_budget = None;
    open(&data).set_policy(&policy).expect("set");
    assert_eq!(run(&data, 0), 1);
    server.deliver(&reply(SUBJECT, "Grib extracted", Some(&grib())).replacen(
        "query-reply@saildocs.com",
        "someone@example.com",
        1,
    ));
    run(&data, 2 * MINUTE);
    assert_eq!(only(&data).state, JobState::Waiting);
    assert_eq!(forecasts(&data), 0);
}

/// Criteria 17 and 18: a mailbox that stays out of reach is given up in the end too.
#[test]
fn a_mailbox_out_of_reach_is_given_up() {
    let (data, server) = (Directory::new("gone"), Server::start());
    data.account(&server, MailProtocol::Imap);
    open(&data).add(&job()).expect("added");
    run(&data, 0);
    let mut account = server.account(MailProtocol::Imap);
    account.incoming.port = 1;
    Mail::new(&data.0)
        .set_account(&account, Some(PASSWORD))
        .expect("set");
    run(&data, 2 * MINUTE);
    assert_eq!(only(&data).state, JobState::Waiting);
    run(&data, 90 * MINUTE);
    let given_up = only(&data);
    assert_eq!(given_up.state, JobState::Failed);
    assert!(
        given_up
            .problem
            .as_ref()
            .is_some_and(|why| why.starts_with("no reply in 1 hours: ")),
        "{given_up:?}"
    );
}
