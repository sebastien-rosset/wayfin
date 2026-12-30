//! The signatures of S-100 Part 15, clause 15-8 (SPEC-0213).

#[cfg(test)]
pub(crate) mod signing;
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::sync::Arc;

use aws_lc_rs::signature::{ECDSA_P384_SHA384_ASN1, UnparsedPublicKey};
use x509_cert::der::{Decode, Encode};
use x509_cert::ext::pkix::BasicConstraints;

/// The most certificates of a set that are read, as each is checked against each. A set has one
/// for each producer and coordinator, so a handful; one that is over it leaves its files unsigned.
const MOST: usize = 64;
/// The most bytes of an installed certificate or of a listed one.
const LONGEST: usize = 1 << 14;

/// The bytes of an uncompressed point on P-384.
const P384_POINT: usize = 97;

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
    Verify {
        /// The point of the key on P-384.
        key: Arc<[u8]>,
        /// The signature, in DER.
        signature: Vec<u8>,
    },
}

impl Check {
    /// Whether the file of the bytes passes.
    #[must_use]
    pub fn passes(&self, bytes: &[u8]) -> bool {
        match self {
            Self::Accept => true,
            Self::Refuse => false,
            Self::Verify { key, signature } => verified(key, bytes, signature),
        }
    }
}

fn verified(key: &[u8], bytes: &[u8], signature: &[u8]) -> bool {
    UnparsedPublicKey::new(&ECDSA_P384_SHA384_ASN1, key)
        .verify(bytes, signature)
        .is_ok()
}

/// What a signature of a file comes to.
#[derive(Debug, Clone, Default)]
pub struct Judged {
    /// What the file has to pass.
    pub check: Check,
    /// Who signed is not established.
    pub unverified: bool,
    /// A certificate on the way to the installed one is past its date.
    pub expired: bool,
}

/// A certificate, as far as it is read.
#[derive(Debug, Clone)]
pub struct Certificate {
    key: Arc<[u8]>,
    /// What its issuer signed, and the signature.
    signed: Vec<u8>,
    signature: Vec<u8>,
    /// Whom it was issued to.
    subject: String,
    /// Whether it may certify others.
    authority: bool,
    /// The last moment it holds, in seconds since 1970.
    until: u64,
}

impl Certificate {
    /// Whether its key is a P-384 point, which S-100 signatures are checked with.
    #[must_use]
    pub fn checks_s100(&self) -> bool {
        self.key.len() == P384_POINT && self.key.first() == Some(&4)
    }

    /// Whom it was issued to.
    #[must_use]
    pub fn subject(&self) -> &str {
        &self.subject
    }

    /// The last moment it holds, in seconds since 1970.
    #[must_use]
    pub fn until(&self) -> u64 {
        self.until
    }

    fn signed_by(&self, issuer: &Self) -> bool {
        verified(&issuer.key, &self.signed, &self.signature)
    }
}

/// The certificate of DER bytes.
#[must_use]
pub fn certificate(der: &[u8]) -> Option<Certificate> {
    if der.len() > LONGEST {
        return None;
    }
    let read = x509_cert::Certificate::from_der(der).ok()?;
    let body = read.tbs_certificate();
    let key = body
        .subject_public_key_info()
        .subject_public_key
        .as_bytes()?;
    let constraints = body.get_extension::<BasicConstraints>().ok()?;
    Some(Certificate {
        key: key.into(),
        signed: body.to_der().ok()?,
        subject: body.subject().to_string(),
        signature: read.signature().as_bytes()?.to_vec(),
        authority: constraints.is_some_and(|(_, constraints)| constraints.ca),
        until: body.validity().not_after.to_unix_duration().as_secs(),
    })
}

/// The certificate of an installed file, in PEM or DER.
#[must_use]
pub fn installed(bytes: &[u8]) -> Option<Certificate> {
    if bytes.len() > LONGEST {
        return None;
    }
    certificate(&der(bytes)?)
}

/// The DER of a certificate file, which may be in PEM.
pub(crate) fn der(bytes: &[u8]) -> Option<Vec<u8>> {
    let text = std::str::from_utf8(bytes).ok().and_then(|text| {
        text.trim()
            .strip_prefix("-----BEGIN CERTIFICATE-----")?
            .strip_suffix("-----END CERTIFICATE-----")
    });
    match text {
        Some(body) => base64(body),
        None => Some(bytes.to_vec()),
    }
}

/// The bytes of a base64 text, which may be broken into lines.
#[must_use]
pub fn base64(text: &str) -> Option<Vec<u8>> {
    let letters: Vec<u8> = text
        .bytes()
        .filter(|byte| !byte.is_ascii_whitespace())
        .collect();
    if !letters.len().is_multiple_of(4) {
        return None;
    }
    let padding = letters
        .iter()
        .rev()
        .take_while(|&&byte| byte == b'=')
        .count();
    if padding > 2 {
        return None;
    }
    let mut bytes = Vec::with_capacity(letters.len() / 4 * 3);
    let (mut held, mut bits) = (0_u32, 0);
    for &letter in &letters[..letters.len() - padding] {
        let value = match letter {
            b'A'..=b'Z' => letter - b'A',
            b'a'..=b'z' => letter - b'a' + 26,
            b'0'..=b'9' => letter - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        held = (held << 6 | u32::from(value)) & 0xffff;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            bytes.push((held >> bits) as u8);
        }
    }
    Some(bytes)
}

/// The certificates of a set, judged against the installed one.
pub struct Signers {
    /// Whether there is an installed certificate.
    anchored: bool,
    /// Each certificate of the set by its identifier: its key, and until when it is trusted if it
    /// leads to the installed one.
    listed: BTreeMap<String, (Arc<[u8]>, Option<u64>)>,
    now: u64,
}

impl Signers {
    /// `listed` are the identifiers and base64 certificates of the set; `now` is in seconds since
    /// 1970.
    #[must_use]
    pub fn new(installed: Option<&Certificate>, listed: &[(String, String)], now: u64) -> Self {
        let read: Vec<(&String, Certificate)> = listed
            .iter()
            .take(MOST)
            .filter_map(|(id, text)| Some((id, certificate(&base64(text)?)?)))
            .collect();
        // Those that the installed one certifies and that may certify others.
        let coordinators: Vec<&Certificate> = read
            .iter()
            .map(|(_, one)| one)
            .filter(|one| one.authority && installed.is_some_and(|root| one.signed_by(root)))
            .collect();
        let until = |one: &Certificate| {
            let root = installed?;
            if one.signed_by(root) {
                return Some(one.until.min(root.until));
            }
            let by = coordinators.iter().find(|by| one.signed_by(by))?;
            Some(one.until.min(by.until).min(root.until))
        };
        Self {
            anchored: installed.is_some(),
            listed: read
                .iter()
                .map(|(id, one)| ((*id).clone(), (one.key.clone(), until(one))))
                .collect(),
            now,
        }
    }

    /// What a file with this signature has to pass.
    #[must_use]
    pub fn judge(&self, signature: Option<&Signature>) -> Judged {
        let found = signature
            .filter(|signature| signature.algorithm == ECDSA)
            .and_then(|signature| {
                let (key, until) = self.listed.get(&signature.certificate)?;
                // A value that is not base64 is a signature that no file matches.
                let value = base64(&signature.value).unwrap_or_default();
                let check = Check::Verify {
                    key: key.clone(),
                    signature: value,
                };
                Some((check, *until))
            });
        if !self.anchored {
            return Judged {
                check: found.map_or(Check::Accept, |(check, _)| check),
                unverified: true,
                expired: false,
            };
        }
        match found {
            Some((check, Some(until))) => Judged {
                check,
                unverified: false,
                expired: self.now > until,
            },
            _ => Judged {
                check: Check::Refuse,
                ..Judged::default()
            },
        }
    }
}
