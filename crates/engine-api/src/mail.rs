//! The mail account that sends requests by email and collects their replies (SPEC-0287).

use std::fmt;

/// How a connection to a mail server is secured.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MailSecurity {
    /// TLS from the start.
    Tls,
    /// TLS asked for on the open connection.
    StartTls,
    /// None: only for a server on the boat's own network.
    Plain,
}

/// How mail is collected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MailProtocol {
    /// IMAP.
    Imap,
    /// POP3.
    Pop3,
}

/// A mail server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailServer {
    /// Its name or address.
    pub host: String,
    /// Its port.
    pub port: u16,
    /// How the connection is secured.
    pub security: MailSecurity,
}

/// The one mail account of a data directory. Its password is not part of it: it is given when the
/// account is set, and never read back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailAccount {
    /// The address mail is sent from.
    pub address: String,
    /// The name signed in with; the address when empty.
    pub user: String,
    /// Where mail is sent.
    pub outgoing: MailServer,
    /// How mail is collected.
    pub protocol: MailProtocol,
    /// Where it is collected.
    pub incoming: MailServer,
    /// Whether a collected reply is removed from a POP3 server. Nothing else is ever removed.
    pub delete_collected: bool,
    /// How long between looks for a reply, in milliseconds; at least a minute.
    pub check_every: i64,
    /// How long after sending a request it is given up, in milliseconds.
    pub give_up_after: i64,
}

/// What holds a secret, such as the mail password (SPEC-0311).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SecretHolder {
    /// A file that only its owner reads.
    PrivateFile,
    /// systemd's credential service, with a TPM.
    SystemdTpm,
    /// systemd's credential service, with its host key.
    SystemdHostKey,
    /// The desktop's key ring (Secret Service).
    DesktopKeyRing,
    /// The Windows Credential Manager.
    CredentialManager,
    /// The Keychain of macOS and iOS.
    Keychain,
    /// Android, under a Keystore key.
    AndroidKeystore,
}

impl fmt::Display for SecretHolder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::PrivateFile => "a private file",
            Self::SystemdTpm => "systemd credentials with a TPM",
            Self::SystemdHostKey => "systemd credentials with the host key",
            Self::DesktopKeyRing => "the desktop key ring",
            Self::CredentialManager => "the Windows Credential Manager",
            Self::Keychain => "the Keychain",
            Self::AndroidKeystore => "the Android Keystore",
        })
    }
}

/// Why an operation on the mail account failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MailError {
    /// The account is not taken as it is.
    BadRequest(String),
    /// No account is set.
    NotSet,
    /// The server cannot be reached, or the connection failed.
    Unreachable(String),
    /// The server would not sign in.
    SignIn(String),
    /// The server would not do what was asked, or did not answer as it should.
    Server(String),
    /// What is stored cannot be read or written.
    Failed(String),
}

impl fmt::Display for MailError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadRequest(why) => write!(f, "not taken: {why}"),
            Self::NotSet => f.write_str("no mail account is set"),
            Self::Unreachable(why) => write!(f, "the mail server was not reached: {why}"),
            Self::SignIn(why) => write!(f, "the mail server refused the sign-in: {why}"),
            Self::Server(why) => write!(f, "the mail server failed: {why}"),
            Self::Failed(why) => write!(f, "the mail account failed: {why}"),
        }
    }
}

impl std::error::Error for MailError {}

/// Reading the mail account (ADR-0003, the read group).
pub trait MailRead {
    /// The account, without its password.
    ///
    /// # Errors
    ///
    /// When it cannot be read.
    fn account(&self) -> Result<Option<MailAccount>, MailError>;

    /// What holds the account's password, when one is kept. The password is not read.
    ///
    /// # Errors
    ///
    /// When that cannot be told.
    fn password_holder(&self) -> Result<Option<SecretHolder>, MailError>;
}

/// The operations on the mail account (ADR-0003, the change group).
pub trait MailChange {
    /// Sets the account. `password` replaces the stored one; `None` keeps it, and an empty one
    /// removes it.
    ///
    /// # Errors
    ///
    /// When the account is not one or cannot be written.
    fn set_account(
        &mut self,
        account: &MailAccount,
        password: Option<&str>,
    ) -> Result<(), MailError>;

    /// Removes the account and its password.
    ///
    /// # Errors
    ///
    /// When it cannot be removed.
    fn remove_account(&mut self) -> Result<(), MailError>;

    /// Connects and signs in to both servers, sending and reading nothing.
    ///
    /// # Errors
    ///
    /// What failed first.
    fn test_account(&mut self) -> Result<(), MailError>;
}
