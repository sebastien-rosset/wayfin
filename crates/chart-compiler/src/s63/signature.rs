//! The signature files of S-63 (5.4) and the Scheme Administrator's certificate. DSA over SHA-1.

use aws_lc_rs::digest::{SHA1_FOR_LEGACY_USE_ONLY, digest};
use dsa::signature::hazmat::PrehashVerifier;
use dsa::{BoxedUint, Components, Signature, VerifyingKey};
use x509_cert::der::asn1::UintRef;
use x509_cert::der::{Decode, Reader, SliceReader};

/// The most bytes of a signature file or of a certificate that are read.
pub(super) const LONGEST: usize = 1 << 14;
/// The bytes of the modulus: S-63 uses 64.
const MODULUS: std::ops::RangeInclusive<usize> = 64..=128;
/// The bytes of the order: S-63's SHA-1 keys have 20.
const ORDER: usize = 20;
const ORDER_BITS: u32 = 160;
/// DSA's object identifier.
const DSA: &str = "1.2.840.10040.4.1";
/// The first element of the part of a signature file that the Administrator signs.
const KEY: &str = "// BIG p";

/// The Scheme Administrator's certificate, as far as it is read.
pub(super) struct Administrator {
    key: VerifyingKey,
    /// Whether it is past its date.
    pub(super) expired: bool,
}

/// An unsigned number of the bytes, held in `bits`.
fn number(bytes: &[u8], bits: u32) -> Option<BoxedUint> {
    let zeros = bytes.iter().take_while(|&&byte| byte == 0).count();
    BoxedUint::from_be_slice(&bytes[zeros..], bits).ok()
}

fn key(p: &[u8], q: &[u8], g: &[u8], y: &[u8]) -> Option<VerifyingKey> {
    // `dsa` takes no modulus that is shorter than its order, so both have the sizes of S-63.
    let significant = |bytes: &[u8]| bytes.iter().skip_while(|&&byte| byte == 0).count();
    if !MODULUS.contains(&significant(p)) || p.len() > *MODULUS.end() + 1 || significant(q) != ORDER
    {
        return None;
    }
    let bits = u32::try_from(p.len()).ok()? * 8;
    let components = Components::from_components_unchecked(
        number(p, bits)?,
        number(q, ORDER_BITS)?,
        number(g, bits)?,
    )
    .ok()?;
    VerifyingKey::from_components(components, number(y, bits)?).ok()
}

fn verified(key: &VerifyingKey, bytes: &[u8], (r, s): (&[u8], &[u8])) -> bool {
    let signature = (|| {
        if r.len() > ORDER || s.len() > ORDER {
            return None;
        }
        Signature::from_components(number(r, ORDER_BITS)?, number(s, ORDER_BITS)?)
    })();
    let hash = digest(&SHA1_FOR_LEGACY_USE_ONLY, bytes);
    signature.is_some_and(|signature| key.verify_prehash(hash.as_ref(), &signature).is_ok())
}

/// The numbers of a signature file, in their order: each is hexadecimal digits under a header
/// line, ended by a full stop.
fn elements(text: &str) -> Option<Vec<Vec<u8>>> {
    let mut elements = Vec::new();
    let mut digits = Vec::new();
    for line in text.lines().filter(|line| !line.starts_with("//")) {
        for character in line.chars().filter(|c| !c.is_whitespace()) {
            if character == '.' {
                elements.push(bytes(&digits)?);
                digits.clear();
            } else {
                digits.push(u8::try_from(character.to_digit(16)?).ok()?);
            }
        }
    }
    digits.is_empty().then_some(elements)
}

fn bytes(digits: &[u8]) -> Option<Vec<u8>> {
    digits.len().is_multiple_of(2).then(|| {
        digits
            .as_chunks::<2>()
            .0
            .iter()
            .map(|two| two[0] << 4 | two[1])
            .collect()
    })
}

/// Whether the signature file holds a data server's signature of `file`, by the key that the
/// signature file holds, and, with the Administrator's certificate, whether that key is signed
/// by it.
pub(super) fn holds(file: &[u8], signature: &[u8], administrator: Option<&Administrator>) -> bool {
    let checked = || {
        if signature.len() > LONGEST {
            return None;
        }
        let text = std::str::from_utf8(signature).ok()?;
        let [r, s, theirs_r, theirs_s, p, q, g, y]: [Vec<u8>; 8] =
            elements(text)?.try_into().ok()?;
        let server = key(&p, &q, &g, &y)?;
        if !verified(&server, file, (&r, &s)) {
            return None;
        }
        match administrator {
            Some(one) => {
                let signed = text.get(text.find(KEY)?..)?;
                verified(&one.key, signed.as_bytes(), (&theirs_r, &theirs_s)).then_some(())
            }
            None => Some(()),
        }
    };
    checked().is_some()
}

/// The certificate of the bytes, in PEM or DER, if it holds a DSA key.
pub(super) fn certificate(bytes: &[u8], now: u64) -> Option<Administrator> {
    if bytes.len() > LONGEST {
        return None;
    }
    let der = crate::s100::signature::der(bytes)?;
    let certificate = x509_cert::Certificate::from_der(&der).ok()?;
    let body = certificate.tbs_certificate();
    let info = body.subject_public_key_info();
    if info.algorithm.oid.to_string() != DSA {
        return None;
    }
    let parameters = info.algorithm.parameters.as_ref()?;
    let mut reader = SliceReader::new(parameters.value()).ok()?;
    let p = UintRef::decode(&mut reader).ok()?;
    let q = UintRef::decode(&mut reader).ok()?;
    let g = UintRef::decode(&mut reader).ok()?;
    reader.finish().ok()?;
    let y = UintRef::from_der(info.subject_public_key.as_bytes()?).ok()?;
    Some(Administrator {
        key: key(p.as_bytes(), q.as_bytes(), g.as_bytes(), y.as_bytes())?,
        expired: body.validity().not_after.to_unix_duration().as_secs() < now,
    })
}
