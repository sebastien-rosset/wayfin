//! Tests for SPEC-0002.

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

/// A framed sentence of exactly `length` characters (before the line end) with a correct checksum.
fn sentence_of_length(length: usize) -> String {
    // `$` + body + `*` + two checksum digits.
    let body = "A".repeat(length - 4);
    format!("${body}*{:02X}", checksum(&body))
}

#[test]
fn accepts_sentence_at_maximum_length() {
    // The limit is written out, so it cannot move without this test failing (SPEC-0002, Decision 3).
    let sentence = sentence_of_length(256);
    assert_eq!(sentence.len(), 256);
    assert_eq!(MAX_SENTENCE_LEN, 256);
    assert_eq!(validate(&sentence), Ok(&sentence[1..sentence.len() - 3]));
}

#[test]
fn rejects_overlong_sentence() {
    let long = sentence_of_length(257);
    assert_eq!(validate(&long), Err(SentenceError::TooLong(257)));
    // The line end does not count, and a very long line is rejected without being read further.
    assert_eq!(
        validate(&format!("{long}\r\n")),
        Err(SentenceError::TooLong(257))
    );
    assert_eq!(
        validate(&format!("${}*00", "A".repeat(100_000))),
        Err(SentenceError::TooLong(100_004))
    );
}

#[test]
fn accepts_sentences_longer_than_the_standard() {
    // The standard allows 80 characters before the line end; real senders exceed it (#119).
    for length in [81, 82, 83, 101, 128, 255] {
        let sentence = sentence_of_length(length);
        assert!(validate(&sentence).is_ok(), "length {length}");
        assert!(
            validate(&format!("{sentence}\r\n")).is_ok(),
            "length {length} with CRLF"
        );
    }
}

#[test]
fn a_fully_populated_sentence_decodes() {
    // A GGA with every digit a receiver can print (90 characters) and a long station ID: the
    // framing accepts it and the decoder returns its values.
    let body =
        "GPGGA,123519.123,4807.038123,N,01131.000123,E,1,12,0.90,545.400,M,-134.567,M,12.5,0123";
    let sentence = format!("${body}*{:02X}", checksum(body));
    assert!(
        sentence.len() > 80,
        "the example must be over the old limit"
    );
    assert!(matches!(
        parse::parse(&sentence),
        Ok(parse::Sentence::Gga(_))
    ));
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
