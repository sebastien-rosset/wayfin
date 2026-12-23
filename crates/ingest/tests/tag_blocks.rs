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

/// Lines of the sample file of the Danish Maritime Authority's AisLib (Apache-2.0): the 4.00 and
/// 4.10 forms, each naming only the group on the second line.
#[test]
fn a_recorded_group_names_its_time_on_the_first_line_only() {
    for lines in [
        [
            r"\1G2:0125,c:1354719387*0D\!AIVDM,2,1,4,A,539LiHP2;42`@pE<000<tq@V1<TpL4000000001?1SV@@73R0J0TQCAD,0*1E",
            r"\2G2:0125*7B\!AIVDM,2,2,4,A,R0EQCP000000000,2*45",
        ],
        [
            r"\g:1-2-0136,c:1354725824*22\!BSVDM,2,1,4,B,53B>2V000000uHH4000@T4p4000000000000000S30C6340006h00000,0*4C",
            r"\g:2-2-0136*59\!BSVDM,2,2,4,B,000000000000000,2*3A",
        ],
    ] {
        let mut groups = TagGroupAssembler::new(Limits::default());
        let [first, second] = lines.map(|line| split(line).expect("a tagged line"));
        assert_eq!(groups.push(Duration::ZERO, &first), Assembled::Pending);
        assert_eq!(
            groups.push(Duration::ZERO, &second),
            Assembled::Complete(vec![first.sentence.to_owned(), second.sentence.to_owned()])
        );
    }
}

fn tagged(block: &str) -> String {
    format!("\\{block}*{:02X}\\$GPGLL,,,,,,V*00", checksum(block))
}

#[test]
fn group_lines_without_a_source_and_the_limits_of_a_group() {
    let mut groups = TagGroupAssembler::new(Limits::default());
    let mut push = |block: &str| {
        let line = tagged(block);
        groups.push(Duration::ZERO, &split(&line).expect("a tagged line"))
    };
    // Two stations wait on one id: a line that names neither cannot be placed.
    assert_eq!(push("s:one,g:1-2-7"), Assembled::Pending);
    assert_eq!(push("s:two,g:1-2-7"), Assembled::Pending);
    assert_eq!(push("g:2-2-7"), Assembled::Rejected(Reject::Orphan));
    assert!(matches!(push("s:two,g:2-2-7"), Assembled::Complete(_)));
    // Now only one waits.
    assert!(matches!(push("g:2-2-7"), Assembled::Complete(_)));

    // 99 lines are the most.
    for number in 1..99 {
        assert_eq!(push(&format!("g:{number}-99-8")), Assembled::Pending);
    }
    assert!(matches!(push("g:99-99-8"), Assembled::Complete(lines) if lines.len() == 99));
}

#[test]
fn a_sentence_too_long_for_the_standard_is_not_kept() {
    let mut groups = TagGroupAssembler::new(Limits::default());
    let line = format!("{}{}", tagged("g:1-2-9"), "A".repeat(300));
    assert_eq!(
        groups.push(Duration::ZERO, &split(&line).expect("a tagged line")),
        Assembled::Rejected(Reject::InvalidFragment)
    );
    assert_eq!(groups.counters().rejected, 1);
}
