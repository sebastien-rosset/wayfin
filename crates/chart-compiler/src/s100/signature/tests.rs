//! SPEC-0213, criteria 4 and 7.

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
