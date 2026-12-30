//! Tests for SPEC-0014 criteria 1 to 13 and 15 (tag blocks).
//!
//! Written before the implementation: they fail against the stub in `tag.rs` by design. Every
//! rejection test names the exact error, and every test that expects a failure also checks that the
//! sentence after the block comes back unchanged (Decision 2), so a stub cannot pass by returning
//! an error for everything.

use proptest::prelude::*;

use super::*;
use crate::nmea0183::checksum;

const GGA: &str = "$GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,*47";

/// The first public example (gpsd's AIVDM page), and the sentence after its block.
const EXAMPLE_1: &str = "\\g:1-2-73874,n:157036,s:r003669945,c:1241544035*4A\\!AIVDM,1,1,,B,15N4cJ`005Jrek0H@9n`DW5608EP,0*13";
const EXAMPLE_1_SENTENCE: &str = "!AIVDM,1,1,,B,15N4cJ`005Jrek0H@9n`DW5608EP,0*13";

/// The second public example (a Go parser's documentation).
const EXAMPLE_2: &str =
    "\\s:Satelite_1,c:1553390539*62\\!AIVDM,1,1,,A,13M@ah0025QdPDTCOl`K6`nV00Sv,0*52";
const EXAMPLE_2_SENTENCE: &str = "!AIVDM,1,1,,A,13M@ah0025QdPDTCOl`K6`nV00Sv,0*52";

/// A tag block with the correct checksum, followed by the plain GGA sentence.
fn tagged(content: &str) -> String {
    format!("\\{content}*{:02X}\\{GGA}", checksum(content))
}

/// What `split` says about the block of `tagged(content)`, after checking the sentence is intact.
fn block(content: &str) -> Option<Result<TagBlock, TagError>> {
    let line = tagged(content);
    let out = split(&line).expect("a closed block splits");
    assert_eq!(out.sentence, GGA, "sentence after `{content}`");
    out.tag
}

fn invalid(content: &str, key: char) {
    assert_eq!(
        block(content),
        Some(Err(TagError::InvalidValue(key))),
        "`{content}`"
    );
}

fn only(content: &str) -> TagBlock {
    match block(content) {
        Some(Ok(tag)) => tag,
        other => panic!("`{content}` gave {other:?}"),
    }
}

// --- Criterion 1 ------------------------------------------------------------------------------

#[test]
fn no_tag_block_leaves_the_line_alone() {
    for line in [
        GGA,
        "",
        "garbage",
        "!AIVDM,1,1,,B,x,0*00",
        "c:1*68",
        "é\\x\\",
    ] {
        let out = split(line).expect("no block, no error");
        assert_eq!(out.tag, None, "{line:?}");
        assert_eq!(out.sentence, line);
    }
    // The first example's sentence, alone, is a line without a block, and it is a valid one.
    assert_eq!(split(EXAMPLE_1_SENTENCE).expect("ok").tag, None);
}

// --- Criteria 2 and 3: the public examples ----------------------------------------------------

#[test]
fn public_example_with_group_and_source() {
    let out = split(EXAMPLE_1).expect("splits");
    assert_eq!(out.sentence, EXAMPLE_1_SENTENCE);
    assert_eq!(
        out.tag,
        Some(Ok(TagBlock {
            group: Some(TagGroup {
                number: 1,
                total: 2,
                id: 73874
            }),
            line_count: Some(157_036),
            source: Some("r003669945".to_string()),
            time: Some(TagTime::Seconds(1_241_544_035)),
            ..TagBlock::default()
        }))
    );
}

#[test]
fn public_example_with_source_and_time() {
    let out = split(EXAMPLE_2).expect("splits");
    assert_eq!(out.sentence, EXAMPLE_2_SENTENCE);
    assert_eq!(
        out.tag,
        Some(Ok(TagBlock {
            source: Some("Satelite_1".to_string()),
            time: Some(TagTime::Seconds(1_553_390_539)),
            ..TagBlock::default()
        }))
    );
}

// --- Criterion 4: the checksum ----------------------------------------------------------------

#[test]
fn checksum_rules() {
    // Lower-case digits are accepted, as in SPEC-0002.
    let lower = EXAMPLE_1.replace("*4A", "*4a");
    assert!(matches!(split(&lower).expect("ok").tag, Some(Ok(_))));

    // A mismatch reports both values and still returns the sentence.
    let content = "c:1";
    let wrong = checksum(content) ^ 1;
    let line = format!("\\{content}*{wrong:02X}\\{GGA}");
    let out = split(&line).expect("splits");
    assert_eq!(out.sentence, GGA);
    assert_eq!(
        out.tag,
        Some(Err(TagError::ChecksumMismatch {
            computed: checksum(content),
            transmitted: wrong
        }))
    );

    // The checksum is checked before the fields: a bad value under a bad checksum reports only
    // the checksum.
    let line = format!("\\c:x*{:02X}\\{GGA}", checksum("c:x") ^ 1);
    assert!(matches!(
        split(&line).expect("ok").tag,
        Some(Err(TagError::ChecksumMismatch { .. }))
    ));

    for (text, error) in [
        ("c:1", TagError::MissingChecksum),
        ("c:1*4", TagError::InvalidChecksumDigits),
        ("c:1*4G", TagError::InvalidChecksumDigits),
        ("c:1*004", TagError::InvalidChecksumDigits),
        ("c:1*", TagError::InvalidChecksumDigits),
    ] {
        let line = format!("\\{text}\\{GGA}");
        let out = split(&line).expect("splits");
        assert_eq!(out.sentence, GGA, "{text}");
        assert_eq!(out.tag, Some(Err(error)), "{text}");
    }
}

// --- Criterion 5: structure and length --------------------------------------------------------

#[test]
fn structure_and_length_limit() {
    assert_eq!(split("\\c:1*68"), Err(TagError::Unterminated));
    assert_eq!(split("\\"), Err(TagError::Unterminated));
    assert_eq!(
        split(&format!("\\{}", "a".repeat(500))),
        Err(TagError::Unterminated)
    );

    // 160 characters between the backslashes, the checksum included, is accepted.
    let fits = format!("s:{}", "a".repeat(MAX_TAG_BLOCK_LEN - 3 - 2));
    let line = format!("\\{fits}*{:02X}\\{GGA}", checksum(&fits));
    assert_eq!(line.len(), 2 + MAX_TAG_BLOCK_LEN + GGA.len());
    let out_ok = split(&line).expect("160 fits");
    assert!(matches!(out_ok.tag, Some(Ok(_))));
    assert_eq!(out_ok.sentence, GGA);

    // One more is too long, and says how long it is; so is a block of a thousand.
    let over = format!("s:{}", "a".repeat(MAX_TAG_BLOCK_LEN - 3 - 1));
    let line = format!("\\{over}*{:02X}\\{GGA}", checksum(&over));
    assert_eq!(split(&line), Err(TagError::TooLong(MAX_TAG_BLOCK_LEN + 1)));
    let line = format!("\\{}\\{GGA}", "a".repeat(1000));
    assert_eq!(split(&line), Err(TagError::TooLong(1000)));
}

// --- Criterion 6: time ------------------------------------------------------------------------

#[test]
fn time_units_and_limits() {
    assert_eq!(
        only("c:99999999999").time,
        Some(TagTime::Seconds(99_999_999_999))
    );
    assert_eq!(
        only("c:100000000000").time,
        Some(TagTime::Milliseconds(100_000_000_000))
    );
    assert_eq!(
        only("c:1553390539123").time,
        Some(TagTime::Milliseconds(1_553_390_539_123))
    );
    assert_eq!(only("c:0").time, Some(TagTime::Seconds(0)));
    assert_eq!(
        only("c:999999999999999").time,
        Some(TagTime::Milliseconds(999_999_999_999_999))
    );
    for bad in [
        "c:1000000000000000",
        "c:-5",
        "c:+5",
        "c:1.5",
        "c:12a",
        "c: 5",
        "c:0x10",
    ] {
        invalid(bad, 'c');
    }
}

// --- Criterion 7: destination and text --------------------------------------------------------

#[test]
fn destination_and_text_limits() {
    let fifteen = "abcdefghijklmno";
    assert_eq!(
        only(&format!("d:{fifteen}")).destination.as_deref(),
        Some(fifteen)
    );
    assert_eq!(only(&format!("t:{fifteen}")).text.as_deref(), Some(fifteen));
    assert_eq!(only("t:hello world").text.as_deref(), Some("hello world"));
    assert_eq!(only("d:a:b").destination.as_deref(), Some("a:b"));
    invalid(&format!("d:{fifteen}p"), 'd');
    invalid(&format!("t:{fifteen}p"), 't');
    invalid("d:a\u{1}b", 'd');
    invalid("t:a\u{7f}b", 't');
    invalid("t:a*b", 't');
}

// --- Criterion 8: line count and relative time ------------------------------------------------

#[test]
fn line_count_and_relative_time() {
    assert_eq!(only("n:1").line_count, Some(1));
    assert_eq!(only("n:4294967295").line_count, Some(u32::MAX));
    assert_eq!(only("r:18446744073709551615").relative_time, Some(u64::MAX));
    assert_eq!(only("r:1").relative_time, Some(1));
    for bad in ["n:0", "n:4294967296", "n:-1", "n:1.0", "n:a", "n:00x"] {
        invalid(bad, 'n');
    }
    for bad in ["r:0", "r:18446744073709551616", "r:-1", "r:1.0", "r:a"] {
        invalid(bad, 'r');
    }
}

// --- Criterion 9: group grammar ---------------------------------------------------------------

#[test]
fn group_grammar() {
    assert_eq!(
        only("g:1-2-3").group,
        Some(TagGroup {
            number: 1,
            total: 2,
            id: 3
        })
    );
    assert_eq!(
        only("g:2-2-4294967295").group,
        Some(TagGroup {
            number: 2,
            total: 2,
            id: u32::MAX
        })
    );
    assert_eq!(
        only("g:1-1-0").group,
        Some(TagGroup {
            number: 1,
            total: 1,
            id: 0
        })
    );
    for bad in [
        "g:0-2-3",
        "g:3-2-3",
        "g:1-2",
        "g:1-2-3-4",
        "g:1--3",
        "g:-1-2-3",
        "g:a-2-3",
        "g:1-2-4294967296",
        "g:1-0-3",
        "g:1_2_3",
    ] {
        invalid(bad, 'g');
    }
}

// --- Criterion 10: source ---------------------------------------------------------------------

#[test]
fn source_characters() {
    assert_eq!(only("s:Satelite_1").source.as_deref(), Some("Satelite_1"));
    assert_eq!(only("s:a:b c").source.as_deref(), Some("a:b c"));
    let long = "x".repeat(100);
    assert_eq!(
        only(&format!("s:{long}")).source.as_deref(),
        Some(long.as_str())
    );
    invalid("s:a\u{1f}b", 's');
    invalid("s:a*b", 's');
}

// --- Criterion 11: empty values ---------------------------------------------------------------

#[test]
fn empty_values_and_empty_block() {
    assert_eq!(only("c:,s:,d:,t:,n:,r:,g:"), TagBlock::default());

    // `\*00\` is an empty block: valid, and every field absent.
    let line = format!("\\*00\\{GGA}");
    let out = split(&line).expect("splits");
    assert_eq!(out.sentence, GGA);
    assert_eq!(out.tag, Some(Ok(TagBlock::default())));

    for bad in ["c:1,,s:x", "c:1,", ",c:1", ","] {
        assert_eq!(block(bad), Some(Err(TagError::EmptyField)), "`{bad}`");
    }
}

// --- Criterion 12: keys -----------------------------------------------------------------------

#[test]
fn key_rules_and_unknown_keys() {
    assert_eq!(block("c1"), Some(Err(TagError::MissingColon)));
    assert_eq!(block("s:ok,c1"), Some(Err(TagError::MissingColon)));
    for bad in ["cc:1", "1:x", ":x", "-:x", " c:1"] {
        assert_eq!(block(bad), Some(Err(TagError::InvalidKey)), "`{bad}`");
    }
    assert_eq!(block("c:1,c:2"), Some(Err(TagError::DuplicateKey('c'))));
    assert_eq!(block("s:a,x:1,s:b"), Some(Err(TagError::DuplicateKey('s'))));
    assert_eq!(block("z:1,z:2"), Some(Err(TagError::DuplicateKey('z'))));

    // Other single letters are kept by name, in order, and are not an error. Case matters.
    let tag = only("y:5,s:src,a:abc,z:");
    assert_eq!(tag.unknown_keys, vec!['y', 'a', 'z']);
    assert_eq!(tag.source.as_deref(), Some("src"));
    let tag = only("c:1,C:2");
    assert_eq!(tag.unknown_keys, vec!['C']);
    assert_eq!(tag.time, Some(TagTime::Seconds(1)));
}

// --- Criterion 13: non-ASCII ------------------------------------------------------------------

#[test]
fn non_ascii_block_keeps_the_sentence() {
    for line in [
        format!("\\s:é*{:02X}\\{GGA}", checksum("s:é")),
        format!("\\s:é*00\\{GGA}"),
    ] {
        let out = split(&line).expect("splits");
        assert_eq!(out.sentence, GGA);
        assert_eq!(out.tag, Some(Err(TagError::NonAscii)));
    }
}

// --- Criterion 15: never panics ---------------------------------------------------------------

#[test]
fn split_never_panics_on_known_edges() {
    for line in [
        "\\", "\\\\", "\\*\\", "\\*00", "\\é\\é", "\\\\\\\\", "\\:\\", "\\,\\",
    ] {
        let _ = split(line);
    }
    // A good line still splits, so a stub that errors on everything cannot pass.
    assert!(matches!(split(EXAMPLE_1).expect("ok").tag, Some(Ok(_))));
}

proptest! {
    /// Whatever the text, `split` returns, and the sentence is the part of the line after the block.
    #[test]
    fn split_never_panics(line in "[\\\\*:,a-zA-Z0-9 é-]{0,300}") {
        if let Ok(out) = split(&line) {
            prop_assert!(line.ends_with(out.sentence));
            if out.tag.is_none() {
                prop_assert_eq!(out.sentence, line.as_str());
            }
        }
    }

    /// A block built from valid entries with a correct checksum always decodes, and its sentence
    /// comes back exactly.
    #[test]
    fn valid_blocks_always_decode(
        time in 0u64..100_000_000_000,
        count in 1u32..,
        source in "[a-zA-Z0-9_ ]{1,30}",
    ) {
        let content = format!("c:{time},n:{count},s:{source}");
        let tag = only(&content);
        prop_assert_eq!(tag.time, Some(TagTime::Seconds(time)));
        prop_assert_eq!(tag.line_count, Some(count));
        prop_assert_eq!(tag.source.as_deref(), Some(source.as_str()));
    }
}

// The keys of NMEA 4.00 (IEC 62320-1): `x` counts lines, `i` is a text, `<n>G<total>` groups.
#[test]
fn keys_of_nmea_4_00() {
    let tag = only("x:157,i:hello,s:r003669945");
    assert_eq!(tag.line_count, Some(157));
    assert_eq!(tag.text.as_deref(), Some("hello"));
    assert!(tag.unknown_keys.is_empty());
    let tag = only("1G2:6243,s:x,c:1241544035");
    assert_eq!(
        tag.group,
        Some(TagGroup {
            number: 1,
            total: 2,
            id: 6243
        })
    );
    assert_eq!(only("12G12:0").group.map(|g| g.id), Some(0));
    // The same entry under its two names is a duplicate.
    for (bad, key) in [("n:1,x:2", 'n'), ("t:a,i:b", 't'), ("g:1-2-3,1G2:3", 'g')] {
        assert_eq!(block(bad), Some(Err(TagError::DuplicateKey(key))), "{bad}");
    }
    for bad in ["0G2:1", "3G2:1", "1G2:x", "1G2:1-2"] {
        assert_eq!(block(bad), Some(Err(TagError::InvalidValue('g'))), "{bad}");
    }
    for bad in ["G2:1", "1G:1", "1H2:1", "1G2G3:1"] {
        assert_eq!(block(bad), Some(Err(TagError::InvalidKey)), "{bad}");
    }
}

// SPEC-0095, criterion 14: the recorder's sender entry; anyone else's `a` is left alone.
#[test]
fn an_address_is_read_and_anything_else_under_its_letter_is_only_unknown() {
    let block = only("a:192.168.1.2");
    assert_eq!(
        block.address,
        Some("192.168.1.2".parse().expect("an address"))
    );
    assert!(block.unknown_keys.is_empty());
    let block = only("a:north");
    assert_eq!(block.address, None);
    assert_eq!(block.unknown_keys, ['a']);
}
