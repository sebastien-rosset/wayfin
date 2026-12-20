//! Tests for SPEC-0002. Locked: see .claude/locked-tests.txt.

use super::*;

const GGA: &str = "$GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,*47";
const AIS: &str = "!AIVDM,1,1,,B,177KQJ5000G?tO`K>RA1wUbN0TKH,0*5C";

#[test]
fn accepts_valid_parametric_sentence() {
    assert_eq!(
        validate(GGA),
        Ok("GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,")
    );
}

#[test]
fn accepts_valid_encapsulated_ais_sentence() {
    assert!(validate(AIS).is_ok());
}

#[test]
fn tolerates_trailing_crlf() {
    assert!(validate(&format!("{GGA}\r\n")).is_ok());
}

#[test]
fn accepts_lowercase_checksum_digits() {
    assert!(validate("!AIVDM,1,1,,B,177KQJ5000G?tO`K>RA1wUbN0TKH,0*5c").is_ok());
}

#[test]
fn rejects_checksum_mismatch_and_reports_both_values() {
    let bad = GGA.replace("*47", "*48");
    assert_eq!(
        validate(&bad),
        Err(SentenceError::ChecksumMismatch {
            computed: 0x47,
            transmitted: 0x48
        })
    );
}

#[test]
fn rejects_missing_start_character() {
    assert_eq!(validate(&GGA[1..]), Err(SentenceError::MissingStart));
}

#[test]
fn rejects_missing_checksum() {
    assert_eq!(
        validate("$GPGGA,123519"),
        Err(SentenceError::MissingChecksum)
    );
}

#[test]
fn rejects_malformed_checksum_digits() {
    assert_eq!(
        validate("$GPGGA,1*4"),
        Err(SentenceError::InvalidChecksumDigits)
    );
    assert_eq!(
        validate("$GPGGA,1*4G"),
        Err(SentenceError::InvalidChecksumDigits)
    );
    assert_eq!(
        validate("$GPGGA,1*+47"),
        Err(SentenceError::InvalidChecksumDigits)
    );
}

#[test]
fn accepts_sentence_at_maximum_length() {
    // `$` + body + `*` + two checksum digits = MAX_SENTENCE_LEN characters.
    let body = "A".repeat(MAX_SENTENCE_LEN - 4);
    let sentence = format!("${body}*{:02X}", checksum(&body));
    assert_eq!(sentence.len(), MAX_SENTENCE_LEN);
    assert_eq!(validate(&sentence), Ok(body.as_str()));
}

#[test]
fn rejects_overlong_sentence() {
    let long = format!("${}*00", "A".repeat(MAX_SENTENCE_LEN));
    assert_eq!(validate(&long), Err(SentenceError::TooLong(long.len())));
}

#[test]
fn rejects_non_ascii_input() {
    assert_eq!(validate("$GPGGA,é*00"), Err(SentenceError::NonAscii));
}

#[test]
fn never_panics_on_short_or_empty_input() {
    for s in ["", "$", "!", "*", "$*", "$*0", "\r\n", "$\r\n"] {
        let _ = validate(s);
    }
}

#[test]
fn checksum_round_trips_for_any_printable_body() {
    for b in 0x20u8..0x7f {
        if b == b'*' {
            continue;
        }
        let body = format!("TEST,{}", b as char);
        let sentence = format!("${body}*{:02X}", checksum(&body));
        assert_eq!(validate(&sentence), Ok(body.as_str()));
    }
}
