//! SPEC-0213, criteria 4 and 7.

use crate::s57::{MAX_BYTES, Refusal};
use crate::s100::catalogue::read_standalone;

use super::signing::{Key, base64 as encode, certify, pem};
use super::*;

#[test]
fn base64_is_read_with_its_line_ends_and_nothing_else() {
    // Criterion 7.
    for length in 0..100_u8 {
        let bytes: Vec<u8> = (0..length).map(|byte| byte.wrapping_mul(37)).collect();
        let mut text = encode(&bytes);
        text.insert_str(text.len() / 2, "\r\n  ");
        assert_eq!(base64(&text), Some(bytes), "{length}");
    }
    for bad in ["A", "AAAAA", "A===", "AA=A", "AAA*", "AA==AAAA", "===="] {
        assert_eq!(base64(bad), None, "{bad}");
    }
}

#[test]
fn a_certificate_is_read_from_pem_or_der_and_junk_is_not_one() {
    // Criterion 7.
    let root = certify("root", None, true, 40);
    for bytes in [root.der.clone(), pem(&root.der).into_bytes()] {
        assert!(installed(&bytes).is_some());
    }
    for end in 0..root.der.len() {
        assert!(certificate(&root.der[..end]).is_none(), "{end}");
    }
    for junk in [&b""[..], b"-----BEGIN CERTIFICATE-----\n!\n", &[0x30; 40]] {
        assert!(installed(junk).is_none());
    }
}

#[test]
fn without_an_installed_certificate_a_signature_still_has_to_match() {
    // Criterion 4.
    let server = certify("server", None, false, 40);
    let listed = vec![("server".to_owned(), encode(&server.der))];
    let signers = Signers::new(None, &listed, 0);
    let signed = |algorithm: &str, certificate: &str, value: Vec<u8>| Signature {
        algorithm: algorithm.to_owned(),
        certificate: certificate.to_owned(),
        value: encode(&value),
    };
    let good = signed(ECDSA, "server", server.key.sign(b"chart"));
    let judged = signers.judge(Some(&good));
    assert!(judged.unverified && !judged.expired);
    assert!(judged.check.passes(b"chart"));
    assert!(!judged.check.passes(b"chArt"));
    let other = signed(ECDSA, "server", Key::new().sign(b"chart"));
    assert!(!signers.judge(Some(&other)).check.passes(b"chart"));
    // What cannot be checked passes.
    for signature in [
        None,
        Some(signed("DSA", "server", vec![1, 2, 3])),
        Some(signed(ECDSA, "nobody", vec![1, 2, 3])),
    ] {
        let judged = signers.judge(signature.as_ref());
        assert!(judged.unverified && judged.check.passes(b"chart"));
    }
}

#[test]
fn with_an_installed_certificate_only_what_leads_to_it_passes() {
    // SPEC-0213, criteria 1, 2 and 5.
    let root = certify("root", None, true, 40);
    let coordinator = certify("coordinator", Some(&root), true, 40);
    let mere = certify("mere", Some(&root), false, 40);
    let under = |issuer| certify("server", Some(issuer), false, 40);
    let stranger = certify("root", None, true, 40);
    let old = certify("old", Some(&root), false, 21);
    let listed: Vec<(String, String)> = [
        ("coordinator", &coordinator),
        ("mere", &mere),
        ("direct", &under(&root)),
        ("indirect", &under(&coordinator)),
        ("by-mere", &under(&mere)),
        ("by-stranger", &under(&stranger)),
        ("old", &old),
    ]
    .iter()
    .map(|(id, holder)| ((*id).to_owned(), encode(&holder.der)))
    .collect();
    let installed = installed(&root.der).unwrap();
    // 2026.
    let signers = Signers::new(Some(&installed), &listed, 1_790_000_000);
    let by = |certificate: &str| {
        signers.judge(Some(&Signature {
            algorithm: ECDSA.to_owned(),
            certificate: certificate.to_owned(),
            value: encode(&[0; 8]),
        }))
    };
    for (id, trusted, expired) in [
        ("direct", true, false),
        ("indirect", true, false),
        ("old", true, true),
        ("by-mere", false, false),
        ("by-stranger", false, false),
        ("nobody", false, false),
    ] {
        let judged = by(id);
        assert_eq!(
            matches!(judged.check, Check::Verify { .. }),
            trusted,
            "{id}"
        );
        assert_eq!(
            (judged.expired, judged.unverified),
            (expired, false),
            "{id}"
        );
    }
    assert!(!signers.judge(None).check.passes(b""));
}

#[test]
fn what_is_longer_than_is_read_is_no_certificate() {
    // Criterion 7.
    let root = certify("root", None, true, 40);
    let mut padded = pem(&root.der).into_bytes();
    padded.resize(LONGEST, b'\n');
    assert!(installed(&padded).is_some());
    padded.push(b'\n');
    assert!(installed(&padded).is_none());
    // As long as is read, and longer.
    let long = |length: usize| certify(&"x".repeat(length), None, false, 40).der;
    let fits = long(7_000);
    assert!(fits.len() <= LONGEST && certificate(&fits).is_some());
    let over = long(9_000);
    assert!(over.len() > LONGEST && certificate(&over).is_none());
}

#[test]
fn a_certificate_holds_to_its_last_second() {
    // Criterion 5.
    let root = certify("root", None, true, 40);
    let server = certify("server", Some(&root), false, 21);
    let listed = vec![("server".to_owned(), encode(&server.der))];
    let installed = installed(&root.der).unwrap();
    // 2021-01-01 00:00:00.
    let last = 1_609_459_200;
    for (now, expired) in [(last, false), (last + 1, true)] {
        let signers = Signers::new(Some(&installed), &listed, now);
        let signature = Signature {
            algorithm: ECDSA.to_owned(),
            certificate: "server".to_owned(),
            value: String::new(),
        };
        assert_eq!(signers.judge(Some(&signature)).expired, expired);
    }
}

#[test]
fn a_signature_file_that_is_not_one_is_refused() {
    // Criterion 7.
    let whole = "<StandaloneDigitalSignature><certificates><certificate id=\"a\">AAAA\
                 </certificate></certificates><digitalSignature certificateRef=\"a\">AAAA\
                 </digitalSignature></StandaloneDigitalSignature>";
    assert!(read_standalone(whole.as_bytes()).is_ok());
    for end in 0..whole.len() {
        assert!(read_standalone(&whole.as_bytes()[..end]).is_err(), "{end}");
    }
    let unsigned = "<StandaloneDigitalSignature/>";
    assert!(read_standalone(unsigned.as_bytes()).is_err());
    // An attribute and a file of the longest that is read, and one byte more.
    let named =
        |length: usize| whole.replace("id=\"a\"", &format!("id=\"{}\"", "a".repeat(length)));
    assert!(read_standalone(named(4096).as_bytes()).is_ok());
    assert!(read_standalone(named(4097).as_bytes()).is_err());
    let mut padded = whole.as_bytes().to_vec();
    padded.resize(MAX_BYTES, b' ');
    assert!(read_standalone(&padded).is_ok());
    padded.push(b' ');
    assert_eq!(read_standalone(&padded), Err(Refusal::TooLarge));
}

#[test]
fn only_a_p384_key_checks_s100_signatures() {
    // Criterion 10. A point on P-256 is uncompressed too, and shorter.
    let mut read = installed(&certify("root", None, true, 40).der).unwrap();
    assert!(read.checks_s100());
    for (first, length) in [(4, 65), (3, P384_POINT)] {
        read.key = vec![first; length].into();
        assert!(!read.checks_s100(), "{first} {length}");
    }
}
