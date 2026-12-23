//! SPEC-0014 criterion 14: a sentence behind a tag block parses as it does without one.

use std::time::Duration;

use ingest::nmea0183::assemble::{Limits, Reject};
use ingest::nmea0183::checksum;
use ingest::nmea0183::message::{Assembled, TagGroupAssembler};
use ingest::nmea0183::parse::parse;
use ingest::nmea0183::tag::{TagError, split};

const GGA: &str = "$GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,*47";
const BAD_CHECKSUM: &str = "$GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,*48";

fn with_block(block: &str, sentence: &str) -> String {
    format!("\\{block}\\{sentence}")
}

#[test]
fn tagged_sentence_parses_like_the_plain_one() {
    let plain = parse(GGA);
    assert!(plain.is_ok(), "the plain sentence is valid: {plain:?}");

    for block in [
        "s:Satelite_1,c:1553390539*62", // valid
        "s:Satelite_1,c:1553390539*00", // bad checksum
        "c:abc*00",                     // bad value and bad checksum
        "g:1-2*00",                     // bad group
        "*00",                          // empty
        "s:é*00",                       // non-ASCII
        "x:1,x:2*00",                   // duplicate key
    ] {
        let line = with_block(block, GGA);
        let split = split(&line).expect("a closed block splits");
        assert_eq!(split.sentence, GGA, "{block}");
        assert_eq!(parse(split.sentence), plain, "{block}");
    }
}

#[test]
fn a_bad_sentence_stays_bad_behind_a_block() {
    let plain = parse(BAD_CHECKSUM);
    assert!(plain.is_err());
    let line = with_block("s:a,c:1*48", BAD_CHECKSUM);
    let split = split(&line).expect("splits");
    assert_eq!(parse(split.sentence), plain);
}

#[test]
fn the_parser_still_refuses_a_line_that_starts_with_a_backslash() {
    // The caller splits first (SPEC-0014 Scope); `parse` and `validate` are unchanged.
    let line = with_block("s:a*4B", GGA);
    assert!(parse(&line).is_err());
    assert_eq!(split("\\s:a*4B"), Err(TagError::Unterminated));
}

// SPEC-0014: the sentences of a `g` group are collected whatever their types are.
#[test]
fn a_group_of_unlike_sentences_is_collected_in_order() {
    let mut groups = TagGroupAssembler::new(Limits::default());
    let line =
        |block: &str, sentence: &str| format!("\\{block}*{:02X}\\{sentence}", checksum(block));
    let at = Duration::from_millis(1);
    let mut push = |line: &str| groups.push(at, &split(line).expect("a tag block"));
    // Two stations use the same id at once; their groups do not mix.
    assert_eq!(push(&line("g:1-2-7,s:a", "$GPZDA,1")), Assembled::Pending);
    assert_eq!(push(&line("g:1-2-7,s:b", "$GPGLL,9")), Assembled::Pending);
    assert_eq!(
        push(&line("g:2-2-7,s:a", "$GPVTG,2")),
        Assembled::Complete(vec!["$GPZDA,1".to_owned(), "$GPVTG,2".to_owned()])
    );
    assert_eq!(
        push(&line("g:2-2-99,s:a", "$GPVTG,3")),
        Assembled::Rejected(Reject::Orphan)
    );
    assert_eq!(
        push(&line("g:1-100-1", "$GPZDA,1")),
        Assembled::Rejected(Reject::InvalidFragment)
    );
    // A line in no group is not the assembler's business.
    assert_eq!(
        push("$GPZDA,1"),
        Assembled::Rejected(Reject::InvalidFragment)
    );
}
