//! The commands on the mail account of a data directory (SPEC-0287).

use std::ffi::OsString;
use std::io::{self, BufRead, Write};
use std::path::Path;

use engine_api::{
    MailAccount, MailChange, MailError, MailProtocol, MailRead, MailSecurity, MailServer,
};

const MINUTE_MS: i64 = 60 * 1_000;

/// What is asked about the mail account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    /// The account as it is set.
    Show,
    /// Set it; the password is read from the first line of the input.
    Set(Box<MailAccount>),
    /// Connect and sign in.
    Test,
    /// Forget it.
    Remove,
}

const SECURITIES: [(MailSecurity, &str); 3] = [
    (MailSecurity::Tls, "tls"),
    (MailSecurity::StartTls, "starttls"),
    (MailSecurity::Plain, "plain"),
];

/// `HOST:PORT`, or with `:tls`, `:starttls` or `:plain` after it; the port says which otherwise.
fn server(word: &str) -> Option<MailServer> {
    let (rest, security) = match SECURITIES.iter().find_map(|(security, name)| {
        let rest = word.strip_suffix(name)?.strip_suffix(':')?;
        Some((rest, *security))
    }) {
        Some((rest, security)) => (rest, Some(security)),
        None => (word, None),
    };
    let (host, port) = rest.rsplit_once(':')?;
    let port = port.parse().ok()?;
    let usual = match port {
        465 | 993 | 995 => MailSecurity::Tls,
        _ => MailSecurity::StartTls,
    };
    // An IPv6 address is written in brackets.
    let host = host.trim_start_matches('[').trim_end_matches(']');
    Some(MailServer {
        host: host.to_owned(),
        port,
        security: security.unwrap_or(usual),
    })
}

/// `mail`, `mail set ADDRESS --smtp SERVER --imap|--pop3 SERVER [--user NAME] [--delete-collected]
/// [--check MINUTES] [--give-up HOURS]`, `mail test` or `mail remove`.
pub fn request(arguments: &[OsString]) -> Option<Request> {
    let words: Vec<_> = arguments
        .iter()
        .map(|a| a.to_str())
        .collect::<Option<_>>()?;
    match words.as_slice() {
        [] => Some(Request::Show),
        ["test"] => Some(Request::Test),
        ["remove"] => Some(Request::Remove),
        ["set", address, options @ ..] => {
            let (mut user, mut outgoing, mut incoming) = (String::new(), None, None);
            let (mut delete, mut check, mut give_up) = (false, 5, 24);
            let mut options = options.iter();
            while let Some(&option) = options.next() {
                if option == "--delete-collected" {
                    delete = true;
                    continue;
                }
                let value = options.next()?;
                match option {
                    "--user" => user = (*value).to_owned(),
                    "--smtp" => outgoing = Some(server(value)?),
                    "--imap" => incoming = Some((MailProtocol::Imap, server(value)?)),
                    "--pop3" => incoming = Some((MailProtocol::Pop3, server(value)?)),
                    "--check" => check = value.parse::<i64>().ok()?,
                    "--give-up" => give_up = value.parse::<i64>().ok()?,
                    _ => return None,
                }
            }
            let (protocol, incoming) = incoming?;
            Some(Request::Set(Box::new(MailAccount {
                address: (*address).to_owned(),
                user,
                outgoing: outgoing?,
                protocol,
                incoming,
                delete_collected: delete,
                check_every: check.checked_mul(MINUTE_MS)?,
                give_up_after: give_up.checked_mul(60 * MINUTE_MS)?,
            })))
        }
        _ => None,
    }
}

fn written(server: &MailServer) -> String {
    let security = SECURITIES
        .iter()
        .find(|(known, _)| *known == server.security)
        .map_or("", |(_, word)| word);
    format!("{}:{} {security}", server.host, server.port)
}

fn write_account(out: &mut impl Write, account: &MailAccount) -> io::Result<()> {
    writeln!(out, "address {}", account.address)?;
    if !account.user.is_empty() {
        writeln!(out, "user {}", account.user)?;
    }
    writeln!(out, "smtp {}", written(&account.outgoing))?;
    let protocol = match account.protocol {
        MailProtocol::Imap => "imap",
        MailProtocol::Pop3 => "pop3",
    };
    writeln!(out, "{protocol} {}", written(&account.incoming))?;
    if account.delete_collected {
        writeln!(out, "collected replies are deleted from the server")?;
    }
    writeln!(
        out,
        "looks every {} min, gives up after {} h",
        account.check_every / MINUTE_MS,
        account.give_up_after / (60 * MINUTE_MS)
    )
}

pub fn run(data: &Path, request: &Request) -> Result<(), String> {
    let mut mail = engine::mail(data);
    let failed = |error: MailError| error.to_string();
    let mut out = io::stdout().lock();
    let written = match request {
        Request::Show => match mail.account().map_err(failed)? {
            Some(account) => {
                let holder = mail.password_holder().map_err(failed)?;
                write_account(&mut out, &account).and_then(|()| match holder {
                    Some(holder) => writeln!(out, "password kept in {holder}"),
                    None => writeln!(out, "no password is kept"),
                })
            }
            None => writeln!(out, "no mail account is set"),
        },
        Request::Set(account) => {
            let mut password = String::new();
            io::stdin()
                .lock()
                .read_line(&mut password)
                .map_err(|error| format!("the password cannot be read: {error}"))?;
            let password = password.trim_end_matches(['\r', '\n']);
            // Nothing given keeps the one that is there.
            let password = (!password.is_empty()).then_some(password);
            mail.set_account(account, password).map_err(failed)?;
            writeln!(out, "mail account set")
        }
        Request::Test => {
            mail.test_account().map_err(failed)?;
            writeln!(out, "both servers took the sign-in")
        }
        Request::Remove => {
            mail.remove_account().map_err(failed)?;
            Ok(())
        }
    };
    written.map_err(|error| format!("cannot write: {error}"))
}
