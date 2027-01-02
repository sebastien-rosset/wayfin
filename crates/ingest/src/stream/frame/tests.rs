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

// --- SPEC-0025 criteria 1 to 5: text framing ----------------------------------------------------

fn text_lines(chunks: &[&[u8]]) -> (Vec<Vec<u8>>, FramerStats) {
    let mut framer = LineFramer::with_framing(Framing::Text);
    let mut lines = Vec::new();
    for chunk in chunks {
        framer.push(chunk, |l| lines.push(l.to_vec()));
    }
    (lines, framer.stats())
}

#[test]
fn the_default_framing_is_nmea0183() {
    assert_eq!(Framing::default(), Framing::Nmea0183);
    // The same bytes: the NMEA 0183 framer drops what does not start with a start character.
    assert!(one(b"17:33:21.108 R 19F51323 01 02\r\n").is_empty());
    let mut framer = LineFramer::with_framing(Framing::Nmea0183);
    let mut lines = Vec::new();
    framer.push(b"17:33:21.108 R 19F51323 01 02\r\n", |l| {
        lines.push(l.to_vec())
    });
    assert!(lines.is_empty());
}

#[test]
fn text_lines_start_anywhere() {
    let (lines, stats) =
        text_lines(&[b"17:33:21.108 R 19F51323 01 02\r\nA173321.107 23FF7 1F513 01\n"]);
    assert_eq!(
        lines,
        vec![
            b"17:33:21.108 R 19F51323 01 02".to_vec(),
            b"A173321.107 23FF7 1F513 01".to_vec()
        ]
    );
    assert_eq!(stats.lines, 2);
    assert_eq!(stats.garbage_bytes, 0);
    assert_eq!(stats.cut, 0);
}

#[test]
fn text_lines_end_at_every_kind_of_line_end_and_empty_lines_give_nothing() {
    for end in ["\r\n", "\n", "\r"] {
        let input = format!("one{end}two{end}");
        assert_eq!(
            text_lines(&[input.as_bytes()]).0,
            vec![b"one".to_vec(), b"two".to_vec()],
            "{end:?}"
        );
    }
    assert_eq!(
        text_lines(&[b"\r\n\n\r\r\nx\r\n\r\n\n"]).0,
        vec![b"x".to_vec()]
    );
}

#[test]
fn start_characters_do_not_cut_or_start_a_text_line() {
    let (lines, stats) = text_lines(&[b"a$b!c\\d$GPGGA,1*00\n"]);
    assert_eq!(lines, vec![b"a$b!c\\d$GPGGA,1*00".to_vec()]);
    assert_eq!((stats.cut, stats.garbage_bytes), (0, 0));
    // A line made of nothing but start characters is a line.
    assert_eq!(text_lines(&[b"$!\\\n"]).0, vec![b"$!\\".to_vec()]);
}

#[test]
fn text_lines_are_the_same_whatever_the_chunks() {
    let input = b"first line\r\nsecond $ line\nthird\r";
    let whole = text_lines(&[input]).0;
    assert_eq!(whole.len(), 3);
    for size in 1..input.len() {
        let chunks: Vec<&[u8]> = input.chunks(size).collect();
        assert_eq!(text_lines(&chunks).0, whole, "{size}");
    }
}

#[test]
fn a_text_line_of_511_bytes_is_kept_and_512_is_dropped() {
    let keep = vec![b'x'; MAX_LINE_LEN - 1];
    let drop = vec![b'y'; MAX_LINE_LEN];
    let mut input = keep.clone();
    input.push(b'\n');
    input.extend_from_slice(&drop);
    input.extend_from_slice(b"\nafter\n");
    let (lines, stats) = text_lines(&[&input]);
    assert_eq!(lines.len(), 2);
    assert!(lines[0] == keep, "the 511 bytes come out whole");
    assert_eq!(lines[1], b"after".to_vec());
    assert_eq!(stats.overflowed, 1);
}

#[test]
fn after_a_text_overflow_everything_up_to_the_next_end_is_dropped_and_counted_once() {
    let mut input = vec![b'z'; 3 * MAX_LINE_LEN];
    input.extend_from_slice(b"\r\nok\r\n");
    let (lines, stats) = text_lines(&[&input]);
    assert_eq!(lines, vec![b"ok".to_vec()]);
    assert_eq!(stats.overflowed, 1);
    assert_eq!(stats.lines, 1);
}

#[test]
fn a_text_line_dropped_in_pieces_is_still_one_overflow() {
    let mut framer = LineFramer::with_framing(Framing::Text);
    let mut lines = 0;
    for _ in 0..40 {
        framer.push(&[b'q'; 100], |_| lines += 1);
        assert!(framer.buffered() <= MAX_LINE_LEN);
    }
    framer.push(b"\nnext\n", |_| lines += 1);
    assert_eq!((lines, framer.stats().overflowed), (1, 1));
}

#[test]
fn text_finish_hands_over_the_line_without_an_end_and_empties_the_framer() {
    let mut framer = LineFramer::with_framing(Framing::Text);
    let mut lines = Vec::new();
    framer.push(b"done\nnot yet", |l| lines.push(l.to_vec()));
    assert_eq!(lines, vec![b"done".to_vec()]);
    framer.finish(|l| lines.push(l.to_vec()));
    assert_eq!(lines, vec![b"done".to_vec(), b"not yet".to_vec()]);
    assert_eq!(framer.buffered(), 0);
    framer.finish(|l| lines.push(l.to_vec()));
    assert_eq!(lines.len(), 2);
}

#[test]
fn text_finish_drops_a_line_that_overflowed() {
    let mut framer = LineFramer::with_framing(Framing::Text);
    let mut lines = 0;
    framer.push(&[b'w'; 2 * MAX_LINE_LEN], |_| lines += 1);
    framer.finish(|_| lines += 1);
    assert_eq!(lines, 0);
    // And it takes lines again.
    framer.push(b"next\n", |_| lines += 1);
    assert_eq!(lines, 1);
}

proptest! {
    #[test]
    fn text_framing_never_panics_and_never_holds_more_than_the_limit(
        chunks in prop::collection::vec(prop::collection::vec(any::<u8>(), 0..700), 0..12),
    ) {
        let mut framer = LineFramer::with_framing(Framing::Text);
        for chunk in &chunks {
            framer.push(chunk, |line| {
                assert!(line.len() < MAX_LINE_LEN);
                assert!(!line.is_empty());
                assert!(!line.contains(&b'\n') && !line.contains(&b'\r'));
            });
            prop_assert!(framer.buffered() <= MAX_LINE_LEN);
        }
        framer.finish(|_| {});
        prop_assert_eq!(framer.buffered(), 0);
    }
}

// --- SPEC-0029: sentences longer than the standard ----------------------------------------------

use crate::nmea0183::STANDARD_SENTENCE_LEN;

/// A sentence of exactly `len` bytes with a correct checksum, without its end.
fn sentence_of(len: usize) -> String {
    sentence(&"X".repeat(len - 4))
}

fn over(chunks: &[&[u8]]) -> u64 {
    lines_of(chunks).1.over_standard
}

#[test]
fn the_standard_length_is_80() {
    assert_eq!(STANDARD_SENTENCE_LEN, 80);
}

#[test]
fn a_sentence_of_80_is_not_counted_and_one_of_81_is() {
    assert_eq!(over(&[format!("{}\r\n", sentence_of(80)).as_bytes()]), 0);
    assert_eq!(over(&[format!("{}\r\n", sentence_of(81)).as_bytes()]), 1);
    assert_eq!(over(&[format!("{}\r\n", sentence_of(256)).as_bytes()]), 1);
}

#[test]
fn every_long_sentence_is_counted_once() {
    let long = sentence_of(100);
    let short = sentence_of(60);
    let input = format!("{long}\r\n{short}\r\n{long}\r\n{long}\r\n");
    assert_eq!(over(&[input.as_bytes()]), 3);
}

#[test]
fn an_encapsulated_sentence_has_the_same_limit() {
    let long = sentence_of(90).replacen('$', "!", 1);
    let short = sentence_of(80).replacen('$', "!", 1);
    assert_eq!(over(&[format!("{long}\r\n{short}\r\n").as_bytes()]), 1);
}

#[test]
fn a_tag_block_does_not_count_towards_the_length() {
    let tag = format!("\\{}\\", "s:abcdefghijklmnopqrstuvwxyz0123456*00");
    assert!(tag.len() >= 38);
    assert_eq!(
        over(&[format!("{tag}{}\r\n", sentence_of(80)).as_bytes()]),
        0
    );
    assert_eq!(
        over(&[format!("{tag}{}\r\n", sentence_of(81)).as_bytes()]),
        1
    );
}

#[test]
fn a_line_with_only_a_tag_block_is_not_counted() {
    let tag = format!(
        "\\{}\\",
        "c:1234567890123456789012345678901234567890123456789012345678901234567890*00"
    );
    assert_eq!(over(&[format!("{tag}\r\n").as_bytes()]), 0);
}

#[test]
fn a_sentence_cut_by_the_next_one_is_counted_by_its_own_length() {
    let long = &sentence_of(100)[..95];
    let next = sentence_of(50);
    let input = format!("{long}{next}\r\n");
    let (lines, stats) = lines_of(&[input.as_bytes()]);
    assert_eq!(lines.len(), 2);
    assert_eq!((stats.cut, stats.over_standard), (1, 1));
}

#[test]
fn a_long_sentence_handed_over_by_finish_is_counted() {
    let mut framer = LineFramer::new();
    framer.push(sentence_of(90).as_bytes(), |_| {});
    assert_eq!(framer.stats().over_standard, 0);
    framer.finish(|_| {});
    assert_eq!(framer.stats().over_standard, 1);
}

#[test]
fn a_line_dropped_as_too_long_is_counted_as_overflow_only() {
    let input = format!("${}\r\n", "A".repeat(MAX_LINE_LEN + 10));
    let (lines, stats) = lines_of(&[input.as_bytes()]);
    assert!(lines.is_empty());
    assert_eq!((stats.overflowed, stats.over_standard), (1, 0));
}

#[test]
fn the_count_does_not_depend_on_the_chunking() {
    let input = format!(
        "{}\r\n{}\r\n{}\r\n",
        sentence_of(90),
        sentence_of(80),
        sentence_of(200)
    );
    let bytes = input.as_bytes();
    let singles: Vec<&[u8]> = bytes.chunks(1).collect();
    assert_eq!(over(&singles), 2);
    assert_eq!(over(&[bytes]), 2);
    let sevens: Vec<&[u8]> = bytes.chunks(7).collect();
    assert_eq!(over(&sevens), 2);
}

#[test]
fn counting_does_not_change_the_lines() {
    let input = format!("{}\r\n{}\r\n", sentence_of(90), sentence_of(60));
    let lines = one(input.as_bytes());
    assert_eq!(
        lines,
        vec![sentence_of(90).into_bytes(), sentence_of(60).into_bytes()]
    );
}

#[test]
fn text_framing_never_counts() {
    let mut framer = LineFramer::with_framing(Framing::Text);
    let line = format!("{}\r\n", "A".repeat(300));
    framer.push(line.as_bytes(), |_| {});
    assert_eq!(framer.stats().over_standard, 0);
}

// --- SPEC-0096 criterion 1: binary framing -------------------------------------------------------

fn binary_frames(chunks: &[&[u8]]) -> (Vec<Vec<u8>>, FramerStats) {
    let mut framer = LineFramer::with_framing(Framing::ActisenseBinary);
    let mut frames = Vec::new();
    for chunk in chunks {
        framer.push(chunk, |l| frames.push(l.to_vec()));
    }
    (frames, framer.stats())
}

#[test]
fn binary_frames_are_given_without_their_marks() {
    // Noise, a frame with a doubled 0x10, noise, a second frame.
    let stream = b"\x03\x0d\x10\x02\x93\x10\x10\x0a\r\n\x10\x03zz\x10\x02\xa0\x01\x10\x03";
    let expected = [b"\x93\x10\x0a\r\n".to_vec(), b"\xa0\x01".to_vec()];
    assert_eq!(binary_frames(&[stream]).0, expected);
    for cut in 0..stream.len() {
        let (a, b) = stream.split_at(cut);
        assert_eq!(binary_frames(&[a, b]).0, expected, "cut at {cut}");
    }
}

#[test]
fn a_broken_binary_frame_is_dropped_and_the_next_one_read() {
    let good = b"\x10\x02\x01\x02\x10\x03";
    // Cut by the next start, and a 0x10 followed by neither mark nor itself.
    for broken in [&b"\x10\x02\x05\x05"[..], b"\x10\x02\x05\x10\x07\x05"] {
        let stream = [broken, good].concat();
        assert_eq!(binary_frames(&[&stream]).0, [vec![1, 2]], "{broken:?}");
    }
    // A stray 0x10 before the start mark.
    let stray = [&b"\x10"[..], good].concat();
    assert_eq!(binary_frames(&[&stray]).0, [vec![1, 2]]);
    let long = [
        &b"\x10\x02"[..],
        &[5; 2 * MAX_BINARY_FRAME_LEN],
        b"\x10\x03",
        good,
    ]
    .concat();
    let (frames, stats) = binary_frames(&[&long]);
    assert_eq!(frames, [vec![1, 2]]);
    assert_eq!(stats.overflowed, 1);
}

#[test]
fn a_binary_frame_without_an_end_is_not_given_at_the_end_of_the_stream() {
    let mut framer = LineFramer::with_framing(Framing::ActisenseBinary);
    let mut frames = 0;
    framer.push(b"\x10\x02\x93\x01", |_| frames += 1);
    framer.finish(|_| frames += 1);
    assert_eq!(frames, 0);
}

#[test]
fn a_binary_frame_goes_on_after_the_end_of_a_datagram() {
    let mut framer = LineFramer::with_framing(Framing::ActisenseBinary);
    let mut frames = Vec::new();
    // Cut after a lone 0x10 too.
    for datagram in [&b"\x10\x02\x01\x10"[..], b"\x10\x02\x10", b"\x03"] {
        framer.push(datagram, |l| frames.push(l.to_vec()));
        framer.finish(|l| frames.push(l.to_vec()));
    }
    assert_eq!(frames, [vec![1, 0x10, 2]]);
}

#[test]
fn what_a_binary_stream_loses_is_counted() {
    // Two noise bytes, a stray 0x10, a frame cut by the next, and that one.
    let (frames, stats) = binary_frames(&[b"ab\x10\x10\x02\x05\x10\x02\x01\x10\x03"]);
    assert_eq!(frames, [vec![1]]);
    assert_eq!(
        (
            stats.lines,
            stats.cut,
            stats.garbage_bytes,
            stats.overflowed
        ),
        (1, 1, 3, 0)
    );
}

// --- SPEC-0116: `.ebl` records ------------------------------------------------------------------

fn framed(framing: Framing, bytes: &[u8], size: usize) -> Vec<Vec<u8>> {
    let mut framer = LineFramer::with_framing(framing);
    let mut frames = Vec::new();
    for chunk in bytes.chunks(size) {
        framer.push(chunk, |frame| frames.push(frame.to_vec()));
        assert!(framer.buffered() <= MAX_BINARY_FRAME_LEN);
    }
    frames
}

// Criterion 2: a time record, a `0x07 0x95` record with a doubled ESC and a `DLE STX` among its
// data, and a binary frame between records.
const EBL: &[u8] = &[
    0x1B, 0x01, 0x03, 1, 2, 3, 4, 5, 6, 7, 8, 0x1B, 0x0A, //
    0x1B, 0x01, 0x07, 0x95, 0x08, 0x28, 0x9A, 0x00, 0x01, 0xF8, 0x09, 0x1B, 0x1B, 0x10,
    0x02, //
    0x1B, 0x0A, //
    0x10, 0x02, 0xA0, 0x01, 0x07, 0x58, 0x10, 0x03,
];

#[test]
fn ebl_records_give_their_frames_with_a_checksum() {
    // What the record holds after its 0x07, then the checksum of it.
    let mut raw = vec![
        0x95, 0x08, 0x28, 0x9A, 0x00, 0x01, 0xF8, 0x09, 0x1B, 0x10, 0x02,
    ];
    let sum = raw.iter().fold(0u8, |sum, b| sum.wrapping_add(*b));
    raw.push(sum.wrapping_neg());
    for size in [1, 2, 3, 7, EBL.len()] {
        let frames = framed(Framing::ActisenseLog, EBL, size);
        assert_eq!(frames.len(), 2, "{size}: {frames:?}");
        assert_eq!(frames[0], raw, "{size}");
        assert_eq!(frames[1], [0xA0, 0x01, 0x07, 0x58]);
    }
}

#[test]
fn an_unended_or_over_long_record_is_dropped_and_the_next_one_read() {
    let mut bytes = vec![0x1B, 0x01, 0x07, 0x95];
    bytes.extend([0x55; 2 * MAX_BINARY_FRAME_LEN]);
    bytes.extend([0x1B, 0x0A, 0x1B, 0x01, 0x07, 0x95, 0x01]);
    // Cut by the start of another.
    bytes.extend([0x1B, 0x01, 0x07, 0xA0, 0x00, 0x1B, 0x0A]);
    let frames = framed(Framing::ActisenseLog, &bytes, 9);
    assert_eq!(frames, [vec![0xA0, 0x00, 0x60]]);
}

// Criterion 3.
#[test]
fn a_live_binary_stream_takes_ebl_marks_as_noise() {
    let frames = framed(Framing::ActisenseBinary, EBL, 4);
    assert_eq!(frames, [vec![0xA0, 0x01, 0x07, 0x58]]);
}

// Criterion 2: what the framer counts in a binary log.
#[test]
fn a_binary_log_counts_noise_cuts_and_long_records() {
    let stats = |bytes: &[u8]| {
        let mut framer = LineFramer::with_framing(Framing::ActisenseLog);
        let mut frames = Vec::new();
        framer.push(bytes, |frame| frames.push(frame.to_vec()));
        (frames, framer.stats())
    };
    // Outside a record an `ESC` marks nothing but a start: it and what follows are noise.
    for noise in [[0x1B, 0x0A], [0x1B, b'x']] {
        let (frames, counted) = stats(&noise);
        assert!(frames.is_empty());
        assert_eq!(counted.garbage_bytes, 2, "{noise:?}");
    }
    let (_, counted) = stats(&[0x1B, 0x1B, 0x00]);
    assert_eq!(counted.garbage_bytes, 3);
    // A record cut by the start of the next, twice.
    let (frames, counted) = stats(&[
        0x1B, 0x01, 0x07, 0x1B, 0x01, 0x07, 0x1B, 0x01, 0x07, 0xA0, 0x00, 0x1B, 0x0A,
    ]);
    assert_eq!((frames.len(), counted.cut), (1, 2));
    // A mark that means nothing inside a record ends it.
    let (frames, _) = stats(&[0x1B, 0x01, 0x07, 0xA0, 0x1B, b'x', 0x00, 0x1B, 0x0A]);
    assert!(frames.is_empty());
    let mut long = Vec::new();
    for _ in 0..2 {
        long.extend([0x1B, 0x01]);
        long.extend([0x55; MAX_BINARY_FRAME_LEN]);
    }
    let (_, counted) = stats(&long);
    assert_eq!(counted.overflowed, 2);
}

// Criterion 2: a record with a type and nothing else holds no frame.
#[test]
fn an_empty_ebl_record_gives_nothing() {
    let frames = framed(Framing::ActisenseLog, &[0x1B, 0x01, 0x07, 0x1B, 0x0A], 8);
    assert!(frames.is_empty(), "{frames:?}");
}
