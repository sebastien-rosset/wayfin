# ADR-0055: The engine sends and collects email itself, through an account the crew sets

- **Date:** 2027-01-01
- **Decider:** product owner
- **Amends:** ADR-0051 (email requests: the engine may now send and collect them)

## Context

A forecast by email (Saildocs) is the cheap way to get weather over a satellite or radio link, and
doing it by hand is slow: send from a mail program, wait, save the attachment, import it. ADR-0051
and SPEC-0253 said the engine sends no mail. The same ability would later send alerts and voyage
updates.

## Options

1. **By hand only.** Nothing to build or secure; the chore stays.
2. **Each provider's API with OAuth** (Gmail, Outlook). No password is kept, but each provider needs
   an application registered by the project, Gmail's reading scope needs a yearly paid review, and
   nothing works with a satellite provider's mail server.
3. **SMTP, IMAP and POP3 with a password.** Works with most providers (app passwords) and with mail
   servers on board. Outlook.com no longer takes passwords; OAuth can be added later (#1212, #1213).

For the protocols of option 3:

- **`lettre`, `imap` and `pop3` crates.** `imap` 2 is old and 3 is an alpha, `async-imap` needs an
  async runtime the engine does not have, and together they bring many crates.
- **Our own clients** for the few commands used, over a stream the caller opens, with `mail-parser`
  (Apache-2.0 or MIT) to read messages, whose many encodings are the hard part.

## Decision

Option 3 with our own clients.

- A core crate `mail` speaks SMTP, IMAP4rev1 and POP3 and writes and reads messages. It opens no
  socket, knows no TLS and reads no clock. Only `engine` may use it. `mail-parser` is its one
  dependency. Each protocol and the message reader have a fuzz target.
- `engine` opens the connections, with `rustls` and the system's roots. **Without TLS only to an
  address on the boat's own network.**
- **Optional.** No mail server is spoken to until a client sets an account. Sending and importing by
  hand keep working without one.
- One account per data directory. The password is a file in `secrets/` that only its owner reads
  (ADR-0029), in plain text; no client can read it back.
- The engine changes nothing in a mailbox, except that it may delete, by POP3 and only when the
  account says so, the reply it imported.
- A forecast by email is a job of the download manager: its rules and budgets apply, though it does
  not pass the request gate.

## Consequences

- We maintain three small protocol clients. A server that strays from the standard is our bug to fix.
- Whoever can read the data directory as its owner can read the mail password, so an app password is
  the one to give.
- `tools/check-deps.py` keeps `mail` out of every crate but `engine`.

## Revisit when

A provider the crew needs takes no password, a server needs more of a protocol than a small client
should carry, or a platform keeps secrets in a store the engine can use.
