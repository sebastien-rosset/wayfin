//! A mail server on this computer for the tests: SMTP, IMAP and POP3 over one mailbox, plain.

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use engine_api::{MailAccount, MailChange, MailProtocol, MailSecurity, MailServer};

use super::Mail;

pub(crate) const PASSWORD: &str = "app password";

/// What the server holds and was told.
#[derive(Debug, Default)]
pub(crate) struct Box_ {
    /// The messages, each with its number.
    pub messages: Vec<(u32, Vec<u8>)>,
    next: u32,
    /// The messages that SMTP took, whole.
    pub sent: Vec<String>,
    /// Every command of the mailbox.
    pub commands: Vec<String>,
}

#[derive(Clone)]
pub(crate) struct Server {
    pub mailbox: Arc<Mutex<Box_>>,
    smtp: u16,
    imap: u16,
    pop3: u16,
}

impl Server {
    pub fn start() -> Self {
        let mailbox = Arc::new(Mutex::new(Box_ {
            next: 1,
            ..Box_::default()
        }));
        let listen = |serve: fn(TcpStream, &Mutex<Box_>) -> Option<()>| {
            let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
            let port = listener.local_addr().expect("an address").port();
            let mailbox = Arc::clone(&mailbox);
            std::thread::spawn(move || {
                for stream in listener.incoming().flatten() {
                    let mailbox = Arc::clone(&mailbox);
                    std::thread::spawn(move || serve(stream, &mailbox));
                }
            });
            port
        };
        let (smtp, imap, pop3) = (listen(smtp), listen(imap), listen(pop3));
        Self {
            mailbox,
            smtp,
            imap,
            pop3,
        }
    }

    pub fn account(&self, protocol: MailProtocol) -> MailAccount {
        let server = |port| MailServer {
            host: "127.0.0.1".to_owned(),
            port,
            security: MailSecurity::Plain,
        };
        MailAccount {
            address: "boat@example.com".to_owned(),
            user: String::new(),
            outgoing: server(self.smtp),
            protocol,
            incoming: server(match protocol {
                MailProtocol::Imap => self.imap,
                MailProtocol::Pop3 => self.pop3,
            }),
            delete_collected: false,
            check_every: 60_000,
            give_up_after: 3_600_000,
        }
    }

    pub fn deliver(&self, message: &str) {
        let mut mailbox = self.mailbox.lock().expect("the mailbox");
        let number = mailbox.next;
        mailbox.next += 1;
        mailbox.messages.push((number, message.as_bytes().to_vec()));
    }

    pub fn commands(&self) -> String {
        self.mailbox
            .lock()
            .expect("the mailbox")
            .commands
            .join("\n")
    }
}

/// A reply as Saildocs writes it: the request as its subject, and a file attached.
pub(crate) fn reply(subject: &str, text: &str, file: Option<&[u8]>) -> String {
    let mut message = format!(
        "From: query-reply@saildocs.com\r\nTo: boat@example.com\r\nSubject: {subject}\r\n\
         MIME-Version: 1.0\r\nContent-Type: multipart/mixed; boundary=part\r\n\r\n\
         --part\r\nContent-Type: text/plain\r\n\r\n{text}\r\n"
    );
    if let Some(file) = file {
        message.push_str(
            "--part\r\nContent-Type: application/octet-stream\r\n\
             Content-Disposition: attachment; filename=\"GFS.grb\"\r\n\
             Content-Transfer-Encoding: base64\r\n\r\n",
        );
        for line in base64(file).as_bytes().chunks(76) {
            message.push_str(&String::from_utf8_lossy(line));
            message.push_str("\r\n");
        }
    }
    message.push_str("--part--\r\n");
    message
}

fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let mut three = [0; 3];
        three[..chunk.len()].copy_from_slice(chunk);
        let all = u32::from_be_bytes([0, three[0], three[1], three[2]]);
        for at in 0..4 {
            out.push(if at <= chunk.len() {
                char::from(ALPHABET[(all >> (18 - 6 * at) & 63) as usize])
            } else {
                '='
            });
        }
    }
    out
}

/// A real reply of Saildocs (SPEC-0288).
pub(crate) fn grib() -> Vec<u8> {
    let path = format!(
        "{}/../ingest/tests/grib1/saildocs-gfs.grb",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read(path).expect("the file")
}

/// A data directory of a test, removed with it.
pub(crate) struct Directory(pub PathBuf, #[allow(dead_code)] mpsc::Sender<()>);

impl Directory {
    pub fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("engine-mail-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("directory");
        // A conversation that never ends would otherwise hang the tests.
        let (done, is_done) = mpsc::channel();
        std::thread::spawn(move || {
            if is_done.recv_timeout(Duration::from_secs(60)) == Err(mpsc::RecvTimeoutError::Timeout)
            {
                std::process::abort();
            }
        });
        Self(path, done)
    }

    pub fn account(&self, server: &Server, protocol: MailProtocol) {
        Mail::new(&self.0)
            .set_account(&server.account(protocol), Some(PASSWORD))
            .expect("set");
    }
}

impl Drop for Directory {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn read_line(from: &mut BufReader<TcpStream>) -> Option<String> {
    let mut line = String::new();
    (from.read_line(&mut line).ok()? > 0).then(|| line.trim_end().to_owned())
}

fn say(to: &mut TcpStream, text: &str) -> Option<()> {
    to.write_all(text.as_bytes()).ok()
}

fn signed_in(password: &str) -> bool {
    password.contains(PASSWORD)
        || password == base64(format!("\0boat@example.com\0{PASSWORD}").as_bytes())
}

fn smtp(mut stream: TcpStream, mailbox: &Mutex<Box_>) -> Option<()> {
    let mut lines = BufReader::new(stream.try_clone().ok()?);
    say(&mut stream, "220 ready\r\n")?;
    loop {
        let line = read_line(&mut lines)?;
        let (verb, rest) = line.split_at(line.len().min(4));
        match verb {
            "AUTH" if signed_in(rest.trim_start_matches(" PLAIN ")) => {
                say(&mut stream, "235 in\r\n")?;
            }
            "AUTH" => say(&mut stream, "535 wrong\r\n")?,
            "DATA" => {
                say(&mut stream, "354 go\r\n")?;
                let mut message = String::new();
                loop {
                    let line = read_line(&mut lines)?;
                    if line == "." {
                        break;
                    }
                    message.push_str(&line);
                    message.push('\n');
                }
                mailbox.lock().ok()?.sent.push(message);
                say(&mut stream, "250 queued\r\n")?;
            }
            "QUIT" => return say(&mut stream, "221 bye\r\n"),
            _ => say(&mut stream, "250 ok\r\n")?,
        }
    }
}

fn imap(mut stream: TcpStream, mailbox: &Mutex<Box_>) -> Option<()> {
    let mut lines = BufReader::new(stream.try_clone().ok()?);
    say(&mut stream, "* OK ready\r\n")?;
    loop {
        let line = read_line(&mut lines)?;
        let (tag, command) = line.split_once(' ')?;
        let mut held = mailbox.lock().ok()?;
        if !command.starts_with("LOGIN") {
            held.commands.push(command.to_owned());
        }
        if command.starts_with("LOGIN") {
            if !signed_in(command) {
                say(&mut stream, &format!("{tag} NO wrong\r\n"))?;
                continue;
            }
        } else if command == "EXAMINE INBOX" {
            let next = held.next;
            say(
                &mut stream,
                &format!("* OK [UIDVALIDITY 1] ok\r\n* OK [UIDNEXT {next}] ok\r\n"),
            )?;
        } else if let Some(search) = command.strip_prefix("UID SEARCH UID ") {
            let first: u32 = search.split_once(':')?.0.parse().ok()?;
            let found: String = held
                .messages
                .iter()
                .filter(|(number, _)| *number >= first)
                .map(|(number, _)| format!(" {number}"))
                .collect();
            say(&mut stream, &format!("* SEARCH{found}\r\n"))?;
        } else if let Some(fetch) = command.strip_prefix("UID FETCH ") {
            let (number, what) = fetch.split_once(' ')?;
            let number: u32 = number.parse().ok()?;
            let (_, message) = held.messages.iter().find(|(known, _)| *known == number)?;
            let text = String::from_utf8_lossy(message);
            let part = if what.contains("HEADER") {
                format!("{}\r\n\r\n", text.split("\r\n\r\n").next()?)
            } else {
                text.into_owned()
            };
            say(
                &mut stream,
                &format!(
                    "* 1 FETCH (UID {number} BODY[] {{{}}}\r\n{part})\r\n",
                    part.len()
                ),
            )?;
        }
        say(&mut stream, &format!("{tag} OK done\r\n"))?;
        if command == "LOGOUT" {
            return Some(());
        }
    }
}

fn pop3(mut stream: TcpStream, mailbox: &Mutex<Box_>) -> Option<()> {
    let mut lines = BufReader::new(stream.try_clone().ok()?);
    say(&mut stream, "+OK ready\r\n")?;
    // Numbers are places in the mailbox as it was when the conversation began.
    let messages = mailbox.lock().ok()?.messages.clone();
    let mut deleted = Vec::new();
    loop {
        let line = read_line(&mut lines)?;
        let mut words = line.split(' ');
        let verb = words.next()?;
        if !matches!(verb, "USER" | "PASS") {
            mailbox.lock().ok()?.commands.push(line.clone());
        }
        let message = || {
            let number: usize = line.split(' ').nth(1)?.parse().ok()?;
            messages.get(number.checked_sub(1)?)
        };
        match verb {
            "PASS" if !signed_in(&line) => say(&mut stream, "-ERR wrong\r\n")?,
            "UIDL" => {
                let listed: String = messages
                    .iter()
                    .enumerate()
                    .map(|(at, (number, _))| format!("{} id{number}\r\n", at + 1))
                    .collect();
                say(&mut stream, &format!("+OK\r\n{listed}.\r\n"))?;
            }
            "TOP" | "RETR" => {
                let text = String::from_utf8_lossy(&message()?.1).into_owned();
                let part = if verb == "TOP" {
                    format!("{}\r\n\r\n", text.split("\r\n\r\n").next()?)
                } else {
                    text
                };
                say(&mut stream, &format!("+OK\r\n{part}.\r\n"))?;
            }
            "DELE" => {
                deleted.push(message()?.0);
                say(&mut stream, "+OK\r\n")?;
            }
            "QUIT" => {
                mailbox
                    .lock()
                    .ok()?
                    .messages
                    .retain(|(number, _)| !deleted.contains(number));
                return say(&mut stream, "+OK bye\r\n");
            }
            _ => say(&mut stream, "+OK\r\n")?,
        }
    }
}
