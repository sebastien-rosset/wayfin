//! The mail account of a data directory and the connections it makes (SPEC-0287, ADR-0055). The
//! protocols are the `mail` crate's; the sockets and the TLS are here.

use std::collections::HashSet;
use std::io::{self, Read, Write};
use std::net::{IpAddr, TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use engine_api::{
    MailAccount, MailChange, MailError, MailProtocol, MailRead, MailSecurity, MailServer,
    SecretHolder,
};
use mail::imap::Imap;
use mail::message::{Outgoing, Received};
use mail::pop3::Pop3;
use mail::smtp::Smtp;
use rustls::pki_types::ServerName;
use rustls::{ClientConfig, ClientConnection, RootCertStore, StreamOwned};
use secrets::{Holder, Secret, Secrets};
use serde_json::{Value, json};
use toml_edit::{DocumentMut, Item, Table, value};

#[cfg(test)]
pub(crate) mod testing;
#[cfg(test)]
mod tests;

const CONNECT_FOR: Duration = Duration::from_secs(30);
/// A satellite link can leave a server silent for long.
const SILENCE: Duration = Duration::from_secs(120);
/// The largest message that is collected.
const MOST_MESSAGE: usize = 32 << 20;
const MOST_HEADER: usize = 64 << 10;
/// Of the messages that could be the reply, the newest so many are looked at.
const MOST_LOOKED: usize = 20;
/// The address Saildocs answers from.
pub(crate) const SAILDOCS: &str = "query-reply@saildocs.com";

/// A connection, secured or not.
trait Stream: Read + Write {}
impl<T: Read + Write> Stream for T {}
type Boxed = Box<dyn Stream>;

/// What marks the messages that were there before a request was sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Mark {
    /// The mailbox's numbering, and the number the next message would get.
    Imap { validity: u32, next: u32 },
    /// The names of the messages.
    Pop3(Vec<String>),
}

impl Mark {
    pub(crate) fn written(&self) -> Value {
        match self {
            Self::Imap { validity, next } => json!({ "imap": [validity, next] }),
            Self::Pop3(names) => json!({ "pop3": names }),
        }
    }

    pub(crate) fn read(value: &Value) -> Option<Self> {
        if let Some(names) = value.get("pop3").and_then(Value::as_array) {
            let names = names.iter().map(|name| name.as_str().map(str::to_owned));
            return names.collect::<Option<_>>().map(Self::Pop3);
        }
        let numbers = value.get("imap")?;
        let number = |at: usize| u32::try_from(numbers.get(at)?.as_u64()?).ok();
        Some(Self::Imap {
            validity: number(0)?,
            next: number(1)?,
        })
    }
}

/// What reply is looked for.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Wanted<'a> {
    /// The request that was sent.
    pub request: &'a str,
    /// When it was sent, milliseconds of UTC.
    pub sent_at: i64,
    /// What was in the mailbox then, when the engine sent it through this account.
    pub mark: Option<&'a Mark>,
    /// POP3 names of messages already looked at, that were not the reply.
    pub passed: &'a [String],
}

impl Wanted<'_> {
    /// Saildocs answers under the request itself, without its `send`.
    fn subject_of(&self, received: &Received) -> bool {
        let plain = |text: &str| -> String {
            text.split_whitespace()
                .collect::<String>()
                .to_ascii_lowercase()
        };
        let asked = self.request.strip_prefix("send ").unwrap_or(self.request);
        received.from == SAILDOCS && plain(&received.subject).ends_with(&plain(asked))
    }

    /// Where no mark tells old from new (`marked` is false), only what was written since about
    /// the time of sending is taken, allowing for a clock that is a day out.
    fn recent(&self, received: &Received, marked: bool) -> bool {
        marked
            || received
                .date
                .is_none_or(|date| date >= self.sent_at / 1_000 - 24 * 3_600)
    }
}

/// What looking for a reply found.
#[derive(Debug)]
pub(crate) struct Looked<T> {
    /// What `take` made of the reply, when it was there.
    pub taken: Option<T>,
    /// Of a POP3 mailbox, the names of the messages that are known not to be it.
    pub passed: Vec<String>,
}

/// The mailbox a mark belongs to: one of another account says nothing.
pub(crate) fn mailbox_of(account: &MailAccount) -> String {
    format!(
        "{:?} {} {} {}",
        account.protocol, account.incoming.host, account.user, account.address
    )
}

/// The account with what is needed to use it.
#[derive(Debug, Clone)]
pub(crate) struct Session {
    pub account: MailAccount,
    password: Option<Secret>,
    /// The roots TLS trusts instead of the system's, in tests.
    roots: Option<Arc<RootCertStore>>,
}

/// The mail account of a data directory.
#[derive(Debug)]
pub(crate) struct Mail {
    data: PathBuf,
    secrets: Secrets,
}

/// The name of the account's password among the secrets.
const PASSWORD_NAME: &str = "mail-password";

/// A test keeps to files, and out of the stores of the computer that runs it.
fn secrets_of(data: &Path) -> Secrets {
    if cfg!(test) {
        Secrets::private_files(data)
    } else {
        Secrets::new(data)
    }
}

impl Session {
    /// The password; empty when the account has none.
    fn password(&self) -> &str {
        self.password
            .as_ref()
            .map(Secret::expose)
            .unwrap_or_default()
    }
}

impl Mail {
    pub(crate) fn new(data: &Path) -> Self {
        Self {
            data: data.to_owned(),
            secrets: secrets_of(data),
        }
    }

    fn file(&self) -> PathBuf {
        self.data.join("mail.toml")
    }

    /// The account and its password, when one is set.
    pub(crate) fn session(&self) -> Result<Option<Session>, MailError> {
        let Some(account) = self.account()? else {
            return Ok(None);
        };
        Ok(Some(Session {
            account,
            password: self.secrets.get(PASSWORD_NAME).map_err(unkept)?,
            roots: None,
        }))
    }
}

fn unkept(error: secrets::Error) -> MailError {
    MailError::Failed(format!("the password: {error}"))
}

fn failed(error: &io::Error) -> MailError {
    MailError::Failed(error.to_string())
}

const SECURITIES: [(MailSecurity, &str); 3] = [
    (MailSecurity::Tls, "tls"),
    (MailSecurity::StartTls, "starttls"),
    (MailSecurity::Plain, "plain"),
];

fn written_server(server: &MailServer) -> Item {
    let security = SECURITIES
        .iter()
        .find(|(known, _)| *known == server.security)
        .map_or("tls", |(_, word)| word);
    let mut table = Table::new();
    table["host"] = value(&server.host);
    table["port"] = value(i64::from(server.port));
    table["security"] = value(security);
    Item::Table(table)
}

fn read_server(item: &Item) -> Option<MailServer> {
    let word = item.get("security")?.as_str()?;
    Some(MailServer {
        host: item.get("host")?.as_str()?.to_owned(),
        port: u16::try_from(item.get("port")?.as_integer()?).ok()?,
        security: SECURITIES.iter().find(|(_, known)| *known == word)?.0,
    })
}

fn written_account(account: &MailAccount) -> String {
    let protocol = match account.protocol {
        MailProtocol::Imap => "imap",
        MailProtocol::Pop3 => "pop3",
    };
    let mut document = DocumentMut::new();
    document["address"] = value(&account.address);
    document["user"] = value(&account.user);
    document["protocol"] = value(protocol);
    document["delete_collected"] = value(account.delete_collected);
    document["check_every"] = value(account.check_every);
    document["give_up_after"] = value(account.give_up_after);
    document["outgoing"] = written_server(&account.outgoing);
    document["incoming"] = written_server(&account.incoming);
    document.to_string()
}

fn read_account(text: &str) -> Option<MailAccount> {
    let document: DocumentMut = text.parse().ok()?;
    let text = |key: &str| Some(document.get(key)?.as_str()?.to_owned());
    let protocol = match document.get("protocol")?.as_str()? {
        "imap" => MailProtocol::Imap,
        "pop3" => MailProtocol::Pop3,
        _ => return None,
    };
    Some(MailAccount {
        address: text("address")?,
        user: text("user")?,
        outgoing: read_server(document.get("outgoing")?)?,
        protocol,
        incoming: read_server(document.get("incoming")?)?,
        delete_collected: document.get("delete_collected")?.as_bool()?,
        check_every: document.get("check_every")?.as_integer()?,
        give_up_after: document.get("give_up_after")?.as_integer()?,
    })
}

fn checked(account: &MailAccount) -> Result<(), MailError> {
    let refused = |why: &str| Err(MailError::BadRequest(why.to_owned()));
    let word = |text: &str| !text.contains(|c: char| c.is_control() || c.is_whitespace());
    let address = word(&account.address)
        && account
            .address
            .split_once('@')
            .is_some_and(|(name, domain)| !name.is_empty() && !domain.is_empty());
    if !address {
        return refused("the address is not one");
    }
    for server in [&account.outgoing, &account.incoming] {
        if server.host.is_empty() || !word(&server.host) || server.port == 0 {
            return refused("a server needs a name and a port");
        }
    }
    if account.user.chars().any(char::is_control) {
        return refused("the user name has a line break");
    }
    if account.check_every < 60_000 {
        return refused("a reply is not looked for more often than every minute");
    }
    if account.give_up_after < account.check_every {
        return refused("it would be given up before it is looked for");
    }
    Ok(())
}

/// Writes a file that only its owner reads.
fn write_private(path: &Path, text: &str) -> io::Result<()> {
    let mut options = std::fs::File::options();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let part = path.with_extension("part");
    // One left behind keeps its old permissions, so it is made anew.
    match std::fs::remove_file(&part) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    let mut file = options.open(&part)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    std::fs::rename(part, path)
}

impl MailRead for Mail {
    fn account(&self) -> Result<Option<MailAccount>, MailError> {
        match std::fs::read_to_string(self.file()) {
            Ok(text) => read_account(&text)
                .map(Some)
                .ok_or_else(|| MailError::Failed("the mail account is damaged".to_owned())),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(failed(&error)),
        }
    }

    fn password_holder(&self) -> Result<Option<SecretHolder>, MailError> {
        let holder = self.secrets.holder(PASSWORD_NAME).map_err(unkept)?;
        Ok(holder.map(|holder| match holder {
            Holder::File => SecretHolder::PrivateFile,
            Holder::SystemdTpm => SecretHolder::SystemdTpm,
            Holder::SystemdHostKey => SecretHolder::SystemdHostKey,
            Holder::SecretService => SecretHolder::DesktopKeyRing,
            Holder::CredentialManager => SecretHolder::CredentialManager,
            Holder::Keychain => SecretHolder::Keychain,
            Holder::Keystore => SecretHolder::AndroidKeystore,
        }))
    }
}

impl MailChange for Mail {
    fn set_account(
        &mut self,
        account: &MailAccount,
        password: Option<&str>,
    ) -> Result<(), MailError> {
        checked(account)?;
        // A kept password is not handed to other servers than it was given for.
        if password.is_none() && self.password_holder()?.is_some() {
            let reached = |one: &MailAccount| {
                (
                    one.address.clone(),
                    one.user.clone(),
                    one.outgoing.clone(),
                    one.protocol,
                    one.incoming.clone(),
                )
            };
            if self.account()?.as_ref().map(reached) != Some(reached(account)) {
                return Err(MailError::BadRequest(
                    "the servers or the user changed, so give the password again".to_owned(),
                ));
            }
        }
        if password.is_some_and(|password| password.chars().any(char::is_control)) {
            return Err(MailError::BadRequest(
                "the password has a line break".to_owned(),
            ));
        }
        secrets::private_directory(&self.data).map_err(|error| failed(&error))?;
        match password {
            Some("") => self.secrets.remove(PASSWORD_NAME).map_err(unkept)?,
            Some(password) => {
                self.secrets.put(PASSWORD_NAME, password).map_err(unkept)?;
            }
            None => {}
        }
        write_private(&self.file(), &written_account(account)).map_err(|error| failed(&error))
    }

    fn remove_account(&mut self) -> Result<(), MailError> {
        // The password first: an account that stays shows that there is something to remove.
        self.secrets.remove(PASSWORD_NAME).map_err(unkept)?;
        remove(&self.file())
    }

    fn test_account(&mut self) -> Result<(), MailError> {
        self.session()?.ok_or(MailError::NotSet)?.test()
    }
}

fn remove(path: &Path) -> Result<(), MailError> {
    match std::fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(failed(&error)),
        _ => Ok(()),
    }
}

fn said(error: mail::Error) -> MailError {
    match error {
        mail::Error::Io(_) | mail::Error::Closed => MailError::Unreachable(error.to_string()),
        mail::Error::SignIn(why) => MailError::SignIn(why),
        mail::Error::Unsendable(_) => MailError::BadRequest(error.to_string()),
        _ => MailError::Server(error.to_string()),
    }
}

/// Whether an address is on this computer or the network it is on.
fn near(address: IpAddr) -> bool {
    match address.to_canonical() {
        IpAddr::V4(v4) => v4.is_loopback() || v4.is_private() || v4.is_link_local(),
        IpAddr::V6(v6) => v6.is_loopback() || v6.is_unique_local() || v6.is_unicast_link_local(),
    }
}

/// A TCP connection to the server. Without TLS a password would cross it as it is, so that is only
/// done to a server on the boat's own network.
fn dial(server: &MailServer) -> Result<TcpStream, MailError> {
    let unreachable =
        |why: &dyn std::fmt::Display| MailError::Unreachable(format!("{}: {why}", server.host));
    let addresses: Vec<_> = (server.host.as_str(), server.port)
        .to_socket_addrs()
        .map_err(|error| unreachable(&error))?
        .collect();
    if server.security == MailSecurity::Plain && !addresses.iter().all(|a| near(a.ip())) {
        return Err(MailError::BadRequest(format!(
            "{} is not on the boat's network, so it needs TLS",
            server.host
        )));
    }
    let mut last = unreachable(&"it has no address");
    for address in addresses {
        match TcpStream::connect_timeout(&address, CONNECT_FOR) {
            Ok(stream) => {
                stream
                    .set_read_timeout(Some(SILENCE))
                    .and_then(|()| stream.set_write_timeout(Some(SILENCE)))
                    .map_err(|error| unreachable(&error))?;
                return Ok(stream);
            }
            Err(error) => last = unreachable(&error),
        }
    }
    Err(last)
}

/// What a connection that is not yet secured yields: the stream, then the protocol over TLS.
impl Session {
    fn secured(&self, stream: TcpStream, server: &MailServer) -> Result<Boxed, MailError> {
        let roots = match &self.roots {
            Some(roots) => Arc::clone(roots),
            None => {
                let mut roots = RootCertStore::empty();
                roots.add_parsable_certificates(rustls_native_certs::load_native_certs().certs);
                Arc::new(roots)
            }
        };
        let bad = |why: &dyn std::fmt::Display| MailError::Unreachable(format!("TLS: {why}"));
        let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
        let config = ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .map_err(|error| bad(&error))?
            .with_root_certificates(roots)
            .with_no_client_auth();
        let name = ServerName::try_from(server.host.clone()).map_err(|error| bad(&error))?;
        let connection =
            ClientConnection::new(Arc::new(config), name).map_err(|error| bad(&error))?;
        Ok(Box::new(StreamOwned::new(connection, stream)))
    }

    fn user(&self) -> &str {
        if self.account.user.is_empty() {
            &self.account.address
        } else {
            &self.account.user
        }
    }

    /// Connected and signed in to the sending server.
    fn smtp(&self) -> Result<Smtp<Boxed>, MailError> {
        const NAME: &str = "localhost";
        let server = &self.account.outgoing;
        let tcp = dial(server)?;
        let mut smtp = match server.security {
            MailSecurity::Tls => Smtp::new(self.secured(tcp, server)?).map_err(said)?,
            MailSecurity::Plain => Smtp::new(Box::new(tcp) as Boxed).map_err(said)?,
            MailSecurity::StartTls => {
                let mut open = Smtp::new(tcp).map_err(said)?;
                open.hello(NAME).map_err(said)?;
                let tcp = open.starttls().map_err(said)?;
                Smtp::resume(self.secured(tcp, server)?)
            }
        };
        smtp.hello(NAME).map_err(said)?;
        // A server on board may ask for no sign-in.
        if !self.password().is_empty() {
            smtp.sign_in(self.user(), self.password()).map_err(said)?;
        }
        Ok(smtp)
    }

    fn imap(&self) -> Result<Imap<Boxed>, MailError> {
        let server = &self.account.incoming;
        let tcp = dial(server)?;
        let mut imap = match server.security {
            MailSecurity::Tls => Imap::new(self.secured(tcp, server)?).map_err(said)?,
            MailSecurity::Plain => Imap::new(Box::new(tcp) as Boxed).map_err(said)?,
            MailSecurity::StartTls => {
                let tcp = Imap::new(tcp).and_then(Imap::starttls).map_err(said)?;
                Imap::resume(self.secured(tcp, server)?)
            }
        };
        imap.sign_in(self.user(), self.password()).map_err(said)?;
        Ok(imap)
    }

    fn pop3(&self) -> Result<Pop3<Boxed>, MailError> {
        let server = &self.account.incoming;
        let tcp = dial(server)?;
        let mut pop = match server.security {
            MailSecurity::Tls => Pop3::new(self.secured(tcp, server)?).map_err(said)?,
            MailSecurity::Plain => Pop3::new(Box::new(tcp) as Boxed).map_err(said)?,
            MailSecurity::StartTls => {
                let tcp = Pop3::new(tcp).and_then(Pop3::starttls).map_err(said)?;
                Pop3::resume(self.secured(tcp, server)?)
            }
        };
        pop.sign_in(self.user(), self.password()).map_err(said)?;
        Ok(pop)
    }

    fn test(&self) -> Result<(), MailError> {
        self.smtp()?.quit();
        self.mark().map(drop)
    }

    /// What is in the mailbox now.
    pub(crate) fn mark(&self) -> Result<Mark, MailError> {
        match self.account.protocol {
            MailProtocol::Imap => {
                let mut imap = self.imap()?;
                let mailbox = imap.examine_inbox().map_err(said)?;
                imap.logout();
                Ok(Mark::Imap {
                    validity: mailbox.validity,
                    next: mailbox.next,
                })
            }
            MailProtocol::Pop3 => {
                let mut pop = self.pop3()?;
                let listed = pop.list().map_err(said)?;
                pop.quit().map_err(said)?;
                Ok(Mark::Pop3(listed.into_iter().map(|one| one.uid).collect()))
            }
        }
    }

    /// Sends a message of text, with nothing added to it.
    pub(crate) fn send(
        &self,
        to: &str,
        subject: &str,
        body: &str,
        now: i64,
    ) -> Result<(), MailError> {
        let id = format!("{now}.{}", std::process::id());
        let message = mail::message::compose(&Outgoing {
            from: &self.account.address,
            to,
            subject,
            body,
            date: now / 1_000,
            id: &id,
        })
        .map_err(said)?;
        let mut smtp = self.smtp()?;
        smtp.send(&self.account.address, to, &message)
            .map_err(|error| match error {
                // A code of 5: the server will not take it, however often it is asked.
                mail::Error::Refused(why) if why.starts_with('5') => {
                    MailError::BadRequest(format!("the server will not send it: {why}"))
                }
                other => said(other),
            })?;
        smtp.quit();
        Ok(())
    }

    /// Looks for the reply to a request and hands it to `take`; when that says it was taken, and
    /// the account says so, it is removed from a POP3 server.
    pub(crate) fn collect<T>(
        &self,
        wanted: Wanted<'_>,
        take: impl FnOnce(Received) -> (T, bool),
    ) -> Result<Looked<T>, MailError> {
        match self.account.protocol {
            MailProtocol::Imap => self.collect_imap(wanted, take),
            MailProtocol::Pop3 => self.collect_pop3(wanted, take),
        }
    }

    fn collect_imap<T>(
        &self,
        wanted: Wanted<'_>,
        take: impl FnOnce(Received) -> (T, bool),
    ) -> Result<Looked<T>, MailError> {
        let mut imap = self.imap()?;
        let mailbox = imap.examine_inbox().map_err(said)?;
        // The numbers of a mailbox that was numbered anew say nothing.
        let (first, marked) = match wanted.mark {
            Some(Mark::Imap { validity, next }) if *validity == mailbox.validity => (*next, true),
            _ => (1, false),
        };
        let found = imap.search_from(SAILDOCS, first).map_err(said)?;
        let mut reply = None;
        for &uid in found.iter().rev().take(MOST_LOOKED) {
            let header = imap.header(uid, MOST_HEADER).map_err(said)?;
            let header = mail::message::read(&header).unwrap_or_default();
            if wanted.subject_of(&header) && wanted.recent(&header, marked) {
                let whole = imap.retrieve(uid, MOST_MESSAGE).map_err(too_large)?;
                reply = mail::message::read(&whole);
                break;
            }
        }
        imap.logout();
        Ok(Looked {
            taken: reply.map(|reply| take(reply).0),
            passed: Vec::new(),
        })
    }

    fn collect_pop3<T>(
        &self,
        wanted: Wanted<'_>,
        take: impl FnOnce(Received) -> (T, bool),
    ) -> Result<Looked<T>, MailError> {
        let mut pop = self.pop3()?;
        let listed = pop.list().map_err(said)?;
        let (before, marked): (&[String], bool) = match wanted.mark {
            Some(Mark::Pop3(names)) => (names, true),
            _ => (&[], false),
        };
        let before: HashSet<&str> = before.iter().map(String::as_str).collect();
        let seen: HashSet<&str> = wanted.passed.iter().map(String::as_str).collect();
        // Only names still there are worth remembering.
        let mut passed: Vec<String> = listed
            .iter()
            .filter(|one| seen.contains(one.uid.as_str()))
            .map(|one| one.uid.clone())
            .collect();
        let new = listed
            .iter()
            .rev()
            .filter(|one| !before.contains(one.uid.as_str()) && !seen.contains(one.uid.as_str()));
        let mut taken = None;
        for one in new.take(MOST_LOOKED) {
            let header = match pop.header(one.number, MOST_HEADER) {
                Ok(header) => mail::message::read(&header).unwrap_or_default(),
                // Someone's message with a huge header does not stand in the way of the reply.
                Err(mail::Error::TooLarge) => Received::default(),
                Err(error) => return Err(said(error)),
            };
            if !(wanted.subject_of(&header) && wanted.recent(&header, marked)) {
                passed.push(one.uid.clone());
                continue;
            }
            let whole = pop.retrieve(one.number, MOST_MESSAGE).map_err(too_large)?;
            if let Some(reply) = mail::message::read(&whole) {
                let (done, remove) = take(reply);
                // What was taken is kept whatever the server does with the rest.
                if remove && self.account.delete_collected {
                    let _ = pop.delete(one.number);
                }
                taken = Some(done);
            }
            break;
        }
        let _ = pop.quit();
        Ok(Looked { taken, passed })
    }
}

/// A reply over the limit will not get smaller by being asked for again.
fn too_large(error: mail::Error) -> MailError {
    match error {
        mail::Error::TooLarge => {
            MailError::BadRequest(format!("the reply is over {} MiB", MOST_MESSAGE >> 20))
        }
        other => said(other),
    }
}
