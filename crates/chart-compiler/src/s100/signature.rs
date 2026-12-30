//! The signatures of S-100 Part 15, clause 15-8 (SPEC-0213).

#[cfg(test)]
pub(crate) mod signing;
#[cfg(test)]
mod tests;

use std::sync::Arc;

/// The algorithm of S-100 files, as a catalogue names it.
pub const ECDSA: &str = "ECDSA-384-SHA2";

/// A signature as a catalogue lists it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Signature {
    /// The algorithm it says it is of.
    pub algorithm: String,
    /// The identifier of the certificate that made it.
    pub certificate: String,
    /// The signature, in base64.
    pub value: String,
}

/// What a file has to pass before it is read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Check {
    /// Nothing: there is nothing that can be checked.
    #[default]
    Accept,
    /// It is not to be read.
    Refuse,
    /// Its signature has to be of this key.
    Verify { key: Arc<[u8]>, signature: Vec<u8> },
}

impl Check {
    /// Whether the file of the bytes passes.
    #[must_use]
    pub fn passes(&self, _bytes: &[u8]) -> bool {
        true
    }
}

/// What a signature of a file comes to.
#[derive(Debug, Clone, Default)]
pub struct Judged {
    pub check: Check,
    /// Who signed is not established.
    pub unverified: bool,
    /// A certificate on the way to the installed one is past its date.
    pub expired: bool,
}

/// A certificate, as far as it is read.
#[derive(Debug, Clone)]
pub struct Certificate;

/// The certificate of DER bytes.
#[must_use]
pub fn certificate(_der: &[u8]) -> Option<Certificate> {
    None
}

/// The certificate of an installed file, in PEM or DER.
#[must_use]
pub fn installed(_bytes: &[u8]) -> Option<Certificate> {
    None
}

/// The bytes of a base64 text, which may be broken into lines.
#[must_use]
pub fn base64(_text: &str) -> Option<Vec<u8>> {
    None
}

/// The certificates of a set, judged against the installed one.
pub struct Signers;

impl Signers {
    /// `listed` are the identifiers and base64 certificates of the set; `now` is in seconds since
    /// 1970.
    #[must_use]
    pub fn new(_installed: Option<&Certificate>, _listed: &[(String, String)], _now: u64) -> Self {
        Self
    }

    #[must_use]
    pub fn judge(&self, _signature: Option<&Signature>) -> Judged {
        Judged::default()
    }
}
