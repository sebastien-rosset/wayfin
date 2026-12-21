//! Tests for SPEC-0020 criteria 1 to 10 (line framing).

use proptest::prelude::*;

use super::*;
use crate::nmea0183::tag::MAX_TAG_BLOCK_LEN;
use crate::nmea0183::{MAX_SENTENCE_LEN, checksum, validate};

/// A sentence with a correct checksum, without its end.
fn sentence(body: &str) -> String {
    format!("${body}*{:02X}", checksum(body))
}

const GGA: &str = "GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,";
const RMC: &str = "GPRMC,123519,A,4807.038,N,01131.000,E,022.4,084.4,230394,003.1,W";

fn lines_of(chunks: &[&[u8]]) -> (Vec<Vec<u8>>, FramerStats) {
    let mut framer = LineFramer::new();
    let mut lines = Vec::new();
    for chunk in chunks {
        framer.push(chunk, |l| lines.push(l.to_vec()));
    }
    (lines, framer.stats())
}

fn one(input: &[u8]) -> Vec<Vec<u8>> {
    lines_of(&[input]).0
}

// --- criterion 1 --------------------------------------------------------------------------------

#[test]
fn every_kind_of_line_end_ends_a_line() {
    let a = sentence(GGA);
    let b = sentence(RMC);
    for end in ["\r\n", "\n", "\r"] {
        let input = format!("{a}{end}{b}{end}");
        assert_eq!(
            one(input.as_bytes()),
            vec![a.clone().into_bytes(), b.clone().into_bytes()],
            "{end:?}"
        );
    }
}

#[test]
fn a_cr_lf_pair_is_one_end_and_empty_lines_give_nothing() {
    let a = sentence(GGA);
    let input = format!("\r\n\n\r{a}\r\n\r\n\n\n{a}\r\r\r");
    assert_eq!(
        one(input.as_bytes()),
        vec![a.clone().into_bytes(), a.into_bytes()]
    );
    assert!(one(b"").is_empty());
    assert!(one(b"\r\n\r\n").is_empty());
}

#[test]
fn a_line_is_handed_over_without_its_end() {
    let a = sentence(GGA);
    let lines = one(format!("{a}\r\n").as_bytes());
    assert_eq!(lines.len(), 1);
    assert!(!lines[0].ends_with(b"\r") && !lines[0].ends_with(b"\n"));
    assert_eq!(lines[0], a.as_bytes());
}

#[test]
fn a_line_without_an_end_waits() {
    let a = sentence(GGA);
    let (lines, stats) = lines_of(&[a.as_bytes()]);
    assert!(lines.is_empty());
    assert_eq!(stats.lines, 0);
}

#[test]
fn the_line_counter_counts_lines() {
    let a = sentence(GGA);
    let input = format!("{a}\r\n{a}\r\n{a}\r\n");
    let (lines, stats) = lines_of(&[input.as_bytes()]);
    assert_eq!(lines.len(), 3);
    assert_eq!(stats.lines, 3);
    assert_eq!(stats.garbage_bytes, 0);
    assert_eq!(stats.cut, 0);
    assert_eq!(stats.overflowed, 0);
}

// --- criterion 2 --------------------------------------------------------------------------------

#[test]
fn every_two_way_split_of_a_noisy_input_gives_the_same_lines() {
    let a = sentence(GGA);
    let mut input = Vec::new();
    input.extend_from_slice(b"\xFF\x00junk\r\n");
    input.extend_from_slice(a.as_bytes());
    input.extend_from_slice(b"\r\n$GPXX,cut");
    input.extend_from_slice(sentence(RMC).as_bytes());
    input.extend_from_slice(b"\n\\c:1234*00\\");
    input.extend_from_slice(a.as_bytes());
    input.extend_from_slice(b"\r\n");
    let whole = lines_of(&[&input]);
    for cut in 0..=input.len() {
        let parts = lines_of(&[&input[..cut], &input[cut..]]);
        assert_eq!(parts, whole, "cut at {cut}");
    }
    // One byte at a time.
    let singles: Vec<&[u8]> = input.chunks(1).collect();
    assert_eq!(lines_of(&singles), whole);
}

proptest! {
    #[test]
    fn any_chunking_gives_the_same_lines(
        input in proptest::collection::vec(any::<u8>(), 0..1500),
        cuts in proptest::collection::vec(0usize..1500, 0..8),
    ) {
        let mut points: Vec<usize> = cuts.into_iter().map(|c| c.min(input.len())).collect();
        points.sort_unstable();
        let mut chunks: Vec<&[u8]> = Vec::new();
        let mut from = 0;
        for p in points {
            chunks.push(&input[from..p]);
            from = p;
        }
        chunks.push(&input[from..]);
        prop_assert_eq!(lines_of(&chunks), lines_of(&[&input]));
    }

    #[test]
    fn noise_made_of_sentence_characters_keeps_every_bound(
        input in proptest::collection::vec(
            prop_oneof![Just(b'$'), Just(b'!'), Just(b'\\'), Just(b'\r'), Just(b'\n'),
                        Just(b'*'), Just(b','), any::<u8>()],
            0..3000),
    ) {
        let mut framer = LineFramer::new();
        framer.push(&input, |line| {
            assert!(!line.is_empty());
            assert!(line.len() < MAX_LINE_LEN);
            assert!(matches!(line[0], b'$' | b'!' | b'\\'));
            assert!(!line.contains(&b'\r') && !line.contains(&b'\n'));
        });
        prop_assert!(framer.buffered() <= MAX_LINE_LEN);
    }
}

// --- criterion 3 --------------------------------------------------------------------------------

#[test]
fn bytes_before_a_start_are_garbage() {
    let a = sentence(GGA);
    let input = format!("abc 12{a}\r\n");
    let (lines, stats) = lines_of(&[input.as_bytes()]);
    assert_eq!(lines, vec![a.into_bytes()]);
    assert_eq!(stats.garbage_bytes, 6);
}

#[test]
fn a_line_with_no_start_gives_no_line() {
    let (lines, stats) = lines_of(&[b"GPGGA,1,2,3*00\r\nhello\r\n"]);
    assert!(lines.is_empty());
    assert_eq!(stats.lines, 0);
    // 14 characters and 5; the line ends are not garbage.
    assert_eq!(stats.garbage_bytes, 19);
}

#[test]
fn the_three_starts_all_start_a_line() {
    let tagged = "\\s:x*00\\";
    for start in ["$GPXXX,1*00", "!AIVDM,1*00", tagged] {
        let input = format!("{start}\r\n");
        assert_eq!(one(input.as_bytes()), vec![start.as_bytes().to_vec()]);
    }
}

// --- criterion 4 --------------------------------------------------------------------------------

#[test]
fn a_start_before_an_end_cuts_the_line() {
    let a = sentence(GGA);
    let b = sentence(RMC);
    // The end of the first sentence was lost on the wire.
    let input = format!("{a}{b}\r\n");
    let (lines, stats) = lines_of(&[input.as_bytes()]);
    assert_eq!(lines, vec![a.clone().into_bytes(), b.clone().into_bytes()]);
    assert_eq!(stats.cut, 1);
    for line in &lines {
        assert!(validate(std::str::from_utf8(line).unwrap()).is_ok());
    }
}

#[test]
fn a_cut_sentence_is_handed_over_as_it_is() {
    let b = sentence(RMC);
    let input = format!("$GPGGA,1234{b}\r\n");
    let (lines, stats) = lines_of(&[input.as_bytes()]);
    assert_eq!(lines, vec![b"$GPGGA,1234".to_vec(), b.into_bytes()]);
    assert_eq!(stats.cut, 1);
    assert!(validate("$GPGGA,1234").is_err());
}

#[test]
fn a_bang_cuts_a_dollar_and_the_reverse() {
    let (lines, stats) = lines_of(&[b"$GPAAA,1!AIVDM,2$GPBBB,3\r\n"]);
    assert_eq!(
        lines,
        vec![
            b"$GPAAA,1".to_vec(),
            b"!AIVDM,2".to_vec(),
            b"$GPBBB,3".to_vec()
        ]
    );
    assert_eq!(stats.cut, 2);
}

#[test]
fn a_start_inside_a_tag_block_is_not_a_start() {
    let line = "\\s:a$b!c*00\\$GPXXX,1*00";
    let input = format!("{line}\r\n");
    let (lines, stats) = lines_of(&[input.as_bytes()]);
    assert_eq!(lines, vec![line.as_bytes().to_vec()]);
    assert_eq!(stats.cut, 0);
}

#[test]
fn a_start_after_a_tag_block_and_its_sentence_cuts() {
    let (lines, stats) = lines_of(&[b"\\s:a*00\\$GPAAA,1$GPBBB,2\r\n"]);
    assert_eq!(
        lines,
        vec![b"\\s:a*00\\$GPAAA,1".to_vec(), b"$GPBBB,2".to_vec()]
    );
    assert_eq!(stats.cut, 1);
}

// --- criteria 5 and 6 ---------------------------------------------------------------------------

#[test]
fn the_line_limit_holds_a_tag_block_and_a_sentence() {
    assert_eq!(MAX_LINE_LEN, 512);
    const { assert!(MAX_LINE_LEN >= MAX_TAG_BLOCK_LEN + 2 + MAX_SENTENCE_LEN) };
}

#[test]
fn the_longest_legal_line_gets_through() {
    let tag = format!("\\{}\\", "t".repeat(MAX_TAG_BLOCK_LEN));
    let body = "x".repeat(MAX_SENTENCE_LEN - 1);
    let line = format!("{tag}{body}");
    assert_eq!(line.len(), MAX_TAG_BLOCK_LEN + 2 + MAX_SENTENCE_LEN - 1);
    let input = format!("{line}\r\n");
    let (lines, stats) = lines_of(&[input.as_bytes()]);
    assert_eq!(lines.len(), 1);
    assert_eq!(stats.overflowed, 0);
}

#[test]
fn a_line_without_an_end_is_dropped_at_the_limit() {
    let a = sentence(GGA);
    let junk = format!("${}", "A".repeat(MAX_LINE_LEN * 3));
    let input = format!("{junk}\r\n{a}\r\n");
    let (lines, stats) = lines_of(&[input.as_bytes()]);
    assert_eq!(lines, vec![a.into_bytes()]);
    assert_eq!(stats.overflowed, 1);
}

#[test]
fn the_line_of_exactly_the_limit_is_dropped_and_one_byte_less_is_kept() {
    let keep = format!("${}", "B".repeat(MAX_LINE_LEN - 2));
    assert_eq!(keep.len(), MAX_LINE_LEN - 1);
    let drop = format!("${}", "B".repeat(MAX_LINE_LEN - 1));
    assert_eq!(drop.len(), MAX_LINE_LEN);
    let (lines, stats) = lines_of(&[format!("{keep}\r\n{drop}\r\n").as_bytes()]);
    assert_eq!(lines, vec![keep.into_bytes()]);
    assert_eq!(stats.overflowed, 1);
}

#[test]
fn after_an_overflow_everything_up_to_the_next_end_is_dropped() {
    let a = sentence(GGA);
    let junk = "x".repeat(MAX_LINE_LEN * 2);
    let input = format!("${junk}\r\nstill dropped\r\n{a}\r\n");
    let (lines, stats) = lines_of(&[input.as_bytes()]);
    assert_eq!(lines, vec![a.into_bytes()]);
    assert_eq!(stats.overflowed, 1);
}

#[test]
fn after_an_overflow_a_start_resumes_framing() {
    let a = sentence(GGA);
    let junk = "x".repeat(MAX_LINE_LEN * 2);
    let input = format!("${junk}{a}\r\n");
    let (lines, stats) = lines_of(&[input.as_bytes()]);
    assert_eq!(lines, vec![a.into_bytes()]);
    assert_eq!(stats.overflowed, 1);
}

#[test]
fn a_stray_backslash_cannot_swallow_the_lines_after_it() {
    let a = sentence(GGA);
    let input = format!("\\no closing backslash here\r\n{a}\r\n");
    // The first line is handed over (it is a tag block that never closes: the sentence layer rejects
    // it), and the next line is a line of its own.
    let (lines, _) = lines_of(&[input.as_bytes()]);
    assert_eq!(lines.last(), Some(&a.clone().into_bytes()));
    // With no end at all, the block is an overflow after MAX_TAG_BLOCK_LEN + 2 bytes and the sentence that
    // follows is found.
    let long = format!("\\{}{a}\r\n", "z".repeat(MAX_TAG_BLOCK_LEN + 40));
    let (lines, stats) = lines_of(&[long.as_bytes()]);
    assert_eq!(lines, vec![a.into_bytes()]);
    assert_eq!(stats.overflowed, 1);
}

#[test]
fn a_tag_block_of_the_longest_length_is_not_an_overflow() {
    let tag = format!("\\{}\\", "t".repeat(MAX_TAG_BLOCK_LEN));
    let input = format!("{tag}$GPXXX,1*00\r\n");
    let (lines, stats) = lines_of(&[input.as_bytes()]);
    assert_eq!(lines.len(), 1);
    assert_eq!(stats.overflowed, 0);
    // One byte more is.
    let tag = format!("\\{}\\", "t".repeat(MAX_TAG_BLOCK_LEN + 1));
    let input = format!("{tag}$GPXXX,1*00\r\n");
    let (lines, stats) = lines_of(&[input.as_bytes()]);
    assert_eq!(stats.overflowed, 1);
    assert_eq!(lines, vec![b"$GPXXX,1*00".to_vec()]);
}

// --- criterion 7 --------------------------------------------------------------------------------

#[test]
fn finish_hands_over_the_rest_and_empties_the_framer() {
    let a = sentence(GGA);
    let mut framer = LineFramer::new();
    let mut lines = Vec::new();
    framer.push(a.as_bytes(), |l| lines.push(l.to_vec()));
    assert!(lines.is_empty());
    assert!(framer.buffered() > 0);
    framer.finish(|l| lines.push(l.to_vec()));
    assert_eq!(lines, vec![a.into_bytes()]);
    assert_eq!(framer.buffered(), 0);
    framer.finish(|l| lines.push(l.to_vec()));
    assert_eq!(lines.len(), 1);
    assert_eq!(framer.stats().lines, 1);
}

#[test]
fn finish_after_a_complete_line_gives_nothing() {
    let mut framer = LineFramer::new();
    let mut n = 0;
    framer.push(b"$GPXXX,1*00\r\n", |_| n += 1);
    framer.finish(|_| n += 1);
    assert_eq!(n, 1);
}

#[test]
fn finish_gives_nothing_for_garbage_without_a_start() {
    let mut framer = LineFramer::new();
    let mut n = 0;
    framer.push(b"no start here", |_| n += 1);
    framer.finish(|_| n += 1);
    assert_eq!(n, 0);
}

// --- criterion 8 --------------------------------------------------------------------------------

#[test]
fn nul_and_high_bytes_inside_a_line_are_kept() {
    let line = b"$GPTXT,\x00\xFF\xE9,x*00".to_vec();
    let mut input = line.clone();
    input.extend_from_slice(b"\r\n");
    assert_eq!(one(&input), vec![line.clone()]);
    assert!(validate(&String::from_utf8_lossy(&line)).is_err());
}

// --- criterion 9 --------------------------------------------------------------------------------

#[test]
fn the_buffer_never_passes_the_limit() {
    let mut framer = LineFramer::new();
    let mut max = 0;
    for _ in 0..10 {
        framer.push(&[b'$'; 100], |_| {});
        max = max.max(framer.buffered());
    }
    assert!(max <= MAX_LINE_LEN);
    assert!(framer.buffered() <= MAX_LINE_LEN);
}

// --- criterion 10 -------------------------------------------------------------------------------

#[test]
fn a_sentence_after_four_kilobytes_of_noise_comes_out_whole() {
    let a = sentence(GGA);
    // Noise with no line end, no start character and no backslash.
    let mut input: Vec<u8> = (0..4096u32)
        .map(|i| {
            let b = (i.wrapping_mul(2_654_435_761) >> 13) as u8;
            if matches!(b, b'$' | b'!' | b'\\' | b'\r' | b'\n') {
                0xA5
            } else {
                b
            }
        })
        .collect();
    input.extend_from_slice(a.as_bytes());
    input.extend_from_slice(b"\r\n");
    let (lines, stats) = lines_of(&[&input]);
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0], a.as_bytes());
    assert_eq!(stats.garbage_bytes, 4096);
    assert!(validate(std::str::from_utf8(&lines[0]).unwrap()).is_ok());
}
