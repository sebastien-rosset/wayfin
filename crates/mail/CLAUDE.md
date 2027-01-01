# mail

SMTP, IMAP, POP3 and the messages (ADR-0055). A core crate: no socket, no TLS, no clock and no file.
The caller opens the stream (`engine` does); this crate only speaks over it. Only `engine` may use it.

- Whatever a server or a message says is untrusted: every line, reply and message is bounded, and
  nothing panics. Each protocol and the message reader have a fuzz target.
- Nothing in a mailbox is changed but by `Pop3::delete`: IMAP opens it with `EXAMINE` and reads with
  `BODY.PEEK`.
- Text that goes into a command is checked for line breaks first.
