# SPEC-0287: mail accounts, and forecast requests sent and collected by the engine

- **Charter job:** Plan
- **Owner:** product owner
- **Decision records:** ADR-0055, ADR-0051
- **Issues:** #1207, #1208, #1209, #1210, #1211, #1154

## User story

As a skipper with an email link, I want to ask for a forecast once and have it arrive in the app,
without opening a mail program, waiting there and moving attachments by hand.

## What this is

**Email is optional.** Nothing connects to a mail server until a client sets an account. Without one,
an email job still works: the client reads the email to send, says when it was sent and hands over
the reply file.

**One account** per data directory: an address, a user name when it is not the address, the server
that sends (SMTP), the server that holds the mailbox (IMAP or POP3), whether collected replies are
deleted (POP3), how often a reply is looked for and after how long it is given up. It is kept in
`mail.toml`; its password (an app password where the provider has those) in
`secrets/mail-password`, readable by its owner only and never read back by a client.

**Connections.** Each server is reached over TLS from the start, over TLS after `STARTTLS`, or
without TLS. Without TLS is only for a server on the boat's own network (loopback, private or
link-local addresses), such as a satellite terminal's mail server. A message of more than 32 MiB is
not collected. A kept password is used only with the servers and user it was given for. Testing an account signs in to both servers and sends nothing.

**The email job.** A forecast request by email (SPEC-0253) added to the queue:

1. The job notes what is in the mailbox, then sends the request to Saildocs: plain text, with no
   signature or footer.
2. It looks for the reply every so often (5 minutes by default): a new message from
   `query-reply@saildocs.com` whose subject ends with the request.
3. The GRIB attachment is imported (SPEC-0220, SPEC-0288) and the job is done. A reply with no GRIB
   file fails the job with what it says, and so does no reply within the time set (24 hours by
   default).

An IMAP mailbox is only read: nothing is marked, moved or deleted. A POP3 message is deleted only
when the account says so and its forecast was imported. The spam folder is not looked in.

A connection that drops, or a server that says to try later, is tried again after 1, 5, 15 and 60
minutes, until the time to give up has passed since the request was sent. A refused sign-in fails the job
and is not tried again by itself. Resuming a failed or done job sends the request again. An email
job counts as weather for the download policy and budget (SPEC-0264, SPEC-0280), with the estimated
size of the reply.

**Sending for other things.** The account sends any plain text message; alerts (#1228) and voyage
updates (#1229) can use it.

`engine-api` reads, sets, tests and removes the account, adds email jobs, reads their progress and
takes `sent` and `reply`. `cli` has `mail`, `mail set`, `mail test`, `mail remove`, `job add ...
email`, `job sent` and `job reply`.

## Acceptance criteria

1. **Given** a request to compose, **then** the message holds exactly its text as the body; text
   that is not ASCII arrives as written.
2. **Given** a message to send by SMTP, **then** the protocol's commands are used and a line that is
   a dot does not end the message.
3. **Given** a refused sign-in, **then** it is told apart from another refusal, and from a refusal
   that will pass.
4. **Given** an address, password or subject with a line break, **then** nothing is sent and no
   command or header is added by it.
5. **Given** a server that says more before TLS starts, **then** the connection is not used.
6. **Given** an IMAP mailbox, **then** it is opened to read only, searched and read without marking
   anything.
7. **Given** a POP3 mailbox, **then** messages are listed and read, and nothing is deleted unless
   asked.
8. **Given** a message larger than the limit, **then** it is not read and the reason says so.
9. **Given** a received message with an attachment, **then** its bytes are given as they were sent.
10. **Given** an account that is set, **then** it is read back, its password is kept apart and
    private, and removing the account removes both; what is no account is refused, and so is a
    change of server or user without the password.
11. **Given** a server without TLS that is not on the boat's network, **then** it is not spoken to.
12. **Given** an account, **when** it is tested, **then** both servers are signed in to, nothing is
    sent, and a wrong password and an absent server are told apart.
13. **Given** a server with a trusted certificate, **then** TLS is used from the start or after
    `STARTTLS`; **given** an untrusted one, **then** nothing is sent to it.
14. **Given** an email job and an account, **then** the request is sent once, the job waits and
    looks at the set interval, and older messages, replies to other requests and those of a mailbox
    the request was not sent from are passed over.
15. **Given** a POP3 account that deletes what it collects, **then** only the imported reply is
    deleted.
16. **Given** the reply, **then** its forecast is imported and the job is done, over IMAP and POP3.
17. **Given** a reply with no GRIB file, **then** the job fails with what it says; **given** no reply
    in time, **then** it fails and says so; **when** resumed, **then** it asks again.
18. **Given** a connection that fails, **then** the job is tried later.
19. **Given** a refused sign-in, **then** the job fails and is not tried again by itself.
20. **Given** no account, **then** the job is held, and `sent` and `reply` complete it; **given** an
    account set after `sent`, **then** a reply dated from a day before is collected.
21. **Given** a repeating email job, **then** it sends again at its interval.
22. **Given** an email job, **then** the download rules hold it as weather.
23. **Given** a request Saildocs cannot be asked, **then** the job is not added.
24. **Given** the `cli` commands, **then** an email job is sent and answered by hand.
25. **Given** the `cli` commands, **then** an account is set with its password from the input, shown
    without it and removed.

## Budgets

Looking for a reply reads the header of at most 20 new messages and then one whole message. Listing
jobs opens no connection.

## Out of scope

- Signing in with OAuth, which Outlook.com needs and Gmail needs where app passwords are off: #1212,
  #1213.
- Radio email systems with their own protocol (Winlink, SailMail's client): the request can be sent
  and the reply imported by hand.
- Sending alerts and voyage updates: #1228, #1229.
- Other Saildocs models and subscriptions: #1129.
- Screens: #1214, #1215.
- On iOS the system's TLS roots cannot be read, as for downloads: #1156.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1, 9 | `mail/src/message/tests.rs` | unit |
| 2 to 5 | `mail/src/smtp/tests.rs`, `mail/src/pop3/tests.rs`, `mail/src/imap/tests.rs` | unit |
| 6 to 8 | `mail/src/imap/tests.rs`, `mail/src/pop3/tests.rs` | unit |
| 10 to 13 | `engine/src/mailbox/tests.rs`, against servers on this computer | integration |
| 14 to 23 | `engine/src/jobs/email/tests.rs`, against servers on this computer | integration |
| 24, 25 | `cli/tests/mail.rs` | integration |
