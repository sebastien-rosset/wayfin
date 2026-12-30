//! Keys, certificates and signatures made for the tests: nothing here is a real identity.

use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::{ECDSA_P384_SHA384_ASN1_SIGNING, EcdsaKeyPair, KeyPair};

pub(crate) struct Key(EcdsaKeyPair);

/// A certificate as DER, and the key it certifies.
pub(crate) struct Holder {
    pub(crate) der: Vec<u8>,
    pub(crate) key: Key,
}

fn tagged(tag: u8, parts: &[&[u8]]) -> Vec<u8> {
    let body = parts.concat();
    let mut out = vec![tag];
    let length = body.len();
    // DER takes the shortest way of writing a length.
    if length < 128 {
        out.push(length as u8);
    } else if length < 256 {
        out.extend([0x81, length as u8]);
    } else {
        out.extend([0x82, (length >> 8) as u8, length as u8]);
    }
    out.extend(body);
    out
}

fn sequence(parts: &[&[u8]]) -> Vec<u8> {
    tagged(0x30, parts)
}

fn bits(bytes: &[u8]) -> Vec<u8> {
    tagged(0x03, &[&[0], bytes])
}

fn name(common: &str) -> Vec<u8> {
    let attribute = sequence(&[&[0x06, 3, 0x55, 4, 3], &tagged(0x0c, &[common.as_bytes()])]);
    sequence(&[&tagged(0x31, &[&attribute])])
}

impl Key {
    pub(crate) fn new() -> Self {
        let random = SystemRandom::new();
        let algorithm = &ECDSA_P384_SHA384_ASN1_SIGNING;
        let pkcs8 = EcdsaKeyPair::generate_pkcs8(algorithm, &random).unwrap();
        Self(EcdsaKeyPair::from_pkcs8(algorithm, pkcs8.as_ref()).unwrap())
    }

    pub(crate) fn sign(&self, bytes: &[u8]) -> Vec<u8> {
        let signature = self.0.sign(&SystemRandom::new(), bytes).unwrap();
        signature.as_ref().to_vec()
    }
}

/// A certificate of a new key for `subject`, signed by `issuer`, or by itself without one.
pub(crate) fn certify(subject: &str, issuer: Option<&Holder>, authority: bool, year: u8) -> Holder {
    let key = Key::new();
    // ecdsa-with-SHA384, and an EC public key on secp384r1.
    let algorithm = sequence(&[&[0x06, 8, 0x2a, 0x86, 0x48, 0xce, 0x3d, 4, 3, 3]]);
    let curve = sequence(&[
        &[0x06, 7, 0x2a, 0x86, 0x48, 0xce, 0x3d, 2, 1],
        &[0x06, 5, 0x2b, 0x81, 0x04, 0x00, 0x22],
    ]);
    let public = sequence(&[&curve, &bits(key.0.public_key().as_ref())]);
    let time = |year: u8| tagged(0x17, &[format!("{year:02}0101000000Z").as_bytes()]);
    let constraints: &[u8] = if authority { &[1, 1, 0xff] } else { &[] };
    let extension = sequence(&[
        &[0x06, 3, 0x55, 0x1d, 0x13],
        &tagged(0x04, &[&sequence(&[constraints])]),
    ]);
    let tbs = sequence(&[
        &[0xa0, 3, 2, 1, 2],
        &[2, 1, 7],
        &algorithm,
        &name(if issuer.is_some() { "issuer" } else { subject }),
        &sequence(&[&time(20), &time(year)]),
        &name(subject),
        &public,
        &tagged(0xa3, &[&sequence(&[&extension])]),
    ]);
    let signature = issuer.map_or(&key, |issuer| &issuer.key).sign(&tbs);
    let der = sequence(&[&tbs, &algorithm, &bits(&signature)]);
    Holder { der, key }
}

pub(crate) fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::new();
    for chunk in bytes.chunks(3) {
        let mut word = [0; 4];
        word[1..=chunk.len()].copy_from_slice(chunk);
        let word = u32::from_be_bytes(word);
        for at in 0..4 {
            if at <= chunk.len() {
                text.push(char::from(LETTERS[(word >> (18 - 6 * at)) as usize & 63]));
            } else {
                text.push('=');
            }
        }
    }
    text
}

pub(crate) fn pem(der: &[u8]) -> String {
    let body = base64(der);
    let lines: Vec<&str> = body
        .as_bytes()
        .chunks(64)
        .map(|line| std::str::from_utf8(line).unwrap())
        .collect();
    format!(
        "-----BEGIN CERTIFICATE-----\n{}\n-----END CERTIFICATE-----\n",
        lines.join("\n")
    )
}
