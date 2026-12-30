//! Tests for SPEC-0020 criteria 11 to 18 (baud-rate detection).

use std::time::Duration;

use proptest::prelude::*;

use super::*;
use crate::n2k::stream::GatewayFormat;
use crate::nmea0183::checksum;

fn secs(s: u64) -> Duration {
    Duration::from_secs(s)
}

fn ms(m: u64) -> Duration {
    Duration::from_millis(m)
}

/// A sentence with a correct checksum, with its line end.
fn good(n: u32) -> Vec<u8> {
    let body = format!("GPXXX,{n}");
    format!("${body}*{:02X}\r\n", checksum(&body)).into_bytes()
}

/// A sentence whose checksum is wrong.
fn bad(n: u32) -> Vec<u8> {
    let body = format!("GPXXX,{n}");
    format!("${body}*{:02X}\r\n", checksum(&body) ^ 0x55).into_bytes()
}

fn detector() -> BaudDetector {
    BaudDetector::new(BaudConfig::default(), None)
}

// --- criterion 33 -------------------------------------------------------------------------------

/// The bytes of a 7-bit port with parity, as a port set to 8 bits reads them.
fn with_parity(bytes: &[u8], odd: bool) -> Vec<u8> {
    bytes
        .iter()
        .map(|b| b | (((b.count_ones() % 2 == 1) != odd) as u8) << 7)
        .collect()
}

fn three_good() -> Vec<u8> {
    [good(1), good(2), good(3)].concat()
}

#[test]
fn a_port_with_parity_locks_and_says_the_top_bit_is_parity() {
    for odd in [false, true] {
        let mut d = detector();
        let bytes = with_parity(&three_good(), odd);
        assert_ne!(bytes, three_good(), "odd {odd}");
        assert_eq!(d.observe(ms(0), &bytes), Verdict::Locked(4800), "odd {odd}");
        assert!(d.high_bit_is_parity(), "odd {odd}");
        d.restart(None);
        assert!(!d.high_bit_is_parity());
    }
}

#[test]
fn a_port_without_parity_locks_without_it() {
    let mut d = detector();
    assert_eq!(d.observe(ms(0), &three_good()), Verdict::Locked(4800));
    assert!(!d.high_bit_is_parity());
}

// --- criterion 11 -------------------------------------------------------------------------------

#[test]
fn the_standard_rates_are_in_the_documented_order() {
    assert_eq!(STANDARD_BAUDS, [4800, 38400, 9600, 19200, 57600, 115200]);
}

#[test]
fn the_defaults_are_the_documented_ones() {
    let config = BaudConfig::default();
    assert_eq!(config.candidates, STANDARD_BAUDS.to_vec());
    assert_eq!(config.lock_after, 3);
    assert_eq!(config.window, secs(3));
}

/// The rates a silent port goes through, ticked once a window.
fn rates_of_a_silent_port(mut d: BaudDetector, steps: u64) -> Vec<u32> {
    let mut rates = vec![d.current()];
    for step in 0..=steps {
        d.tick(secs(3 * step));
        let c = d.current();
        if rates.last() != Some(&c) {
            rates.push(c);
        }
    }
    rates
}

#[test]
fn a_new_detector_starts_at_4800_and_walks_the_list() {
    let d = detector();
    assert_eq!(d.current(), 4800);
    let rates = rates_of_a_silent_port(d, 6);
    assert_eq!(rates[..6], [4800, 38400, 9600, 19200, 57600, 115200]);
}

#[test]
fn a_hint_is_tried_first_and_only_once() {
    let d = BaudDetector::new(BaudConfig::default(), Some(9600));
    assert_eq!(d.current(), 9600);
    let rates = rates_of_a_silent_port(d, 6);
    assert_eq!(rates[..6], [9600, 4800, 38400, 19200, 57600, 115200]);
}

#[test]
fn a_hint_that_is_not_a_candidate_is_tried_first_too() {
    let d = BaudDetector::new(BaudConfig::default(), Some(31250));
    assert_eq!(d.current(), 31250);
    let rates = rates_of_a_silent_port(d, 7);
    assert_eq!(rates[..7], [31250, 4800, 38400, 9600, 19200, 57600, 115200]);
}

#[test]
fn a_hint_of_zero_is_no_hint() {
    assert_eq!(
        BaudDetector::new(BaudConfig::default(), Some(0)).current(),
        4800
    );
}

#[test]
fn an_empty_candidate_list_means_the_standard_rates() {
    let config = BaudConfig {
        candidates: Vec::new(),
        ..BaudConfig::default()
    };
    assert_eq!(BaudDetector::new(config, None).current(), 4800);
}

#[test]
fn candidates_are_used_as_given() {
    let config = BaudConfig {
        candidates: vec![2400, 4800],
        ..BaudConfig::default()
    };
    let rates = rates_of_a_silent_port(BaudDetector::new(config, None), 3);
    assert_eq!(rates[..3], [2400, 4800, 2400]);
}

// --- criterion 12 -------------------------------------------------------------------------------

#[test]
fn three_sentences_in_a_row_lock() {
    let mut d = detector();
    assert_eq!(d.observe(ms(0), &good(1)), Verdict::Probing(4800));
    assert_eq!(d.observe(ms(10), &good(2)), Verdict::Probing(4800));
    assert_eq!(d.observe(ms(20), &good(3)), Verdict::Locked(4800));
}

#[test]
fn the_sentences_may_come_in_one_chunk_or_in_pieces() {
    let mut chunk = good(1);
    chunk.extend(good(2));
    chunk.extend(good(3));
    assert_eq!(detector().observe(ms(0), &chunk), Verdict::Locked(4800));
    let mut d = detector();
    let mut last = Verdict::NoSignal;
    for byte in &chunk {
        last = d.observe(ms(0), std::slice::from_ref(byte));
    }
    assert_eq!(last, Verdict::Locked(4800));
}

#[test]
fn a_bad_sentence_in_between_starts_the_count_again() {
    let mut d = detector();
    assert_eq!(d.observe(ms(0), &good(1)), Verdict::Probing(4800));
    assert_eq!(d.observe(ms(1), &good(2)), Verdict::Probing(4800));
    assert_eq!(d.observe(ms(2), &bad(3)), Verdict::Probing(4800));
    assert_eq!(d.observe(ms(3), &good(4)), Verdict::Probing(4800));
    assert_eq!(d.observe(ms(4), &good(5)), Verdict::Probing(4800));
    assert_eq!(d.observe(ms(5), &good(6)), Verdict::Locked(4800));
}

#[test]
fn a_broken_line_between_sentences_starts_the_count_again_too() {
    let mut d = detector();
    d.observe(ms(0), &good(1));
    d.observe(ms(1), &good(2));
    d.observe(ms(2), b"$\xFF\xFE\x80\x81\r\n");
    assert_eq!(d.observe(ms(3), &good(3)), Verdict::Probing(4800));
}

#[test]
fn lock_after_is_a_setting_and_zero_means_one() {
    for (lock_after, needed) in [(1, 1), (0, 1), (2, 2), (5, 5)] {
        let config = BaudConfig {
            lock_after,
            ..BaudConfig::default()
        };
        let mut d = BaudDetector::new(config, None);
        for n in 1..needed {
            assert_eq!(
                d.observe(ms(0), &good(n)),
                Verdict::Probing(4800),
                "{lock_after}"
            );
        }
        assert_eq!(
            d.observe(ms(0), &good(99)),
            Verdict::Locked(4800),
            "{lock_after}"
        );
    }
}

#[test]
fn a_lock_names_the_rate_it_was_found_at() {
    let mut d = detector();
    // Walk to 9600.
    d.tick(ms(0));
    d.tick(secs(3));
    d.tick(secs(3) + ms(1));
    d.tick(secs(6) + ms(1));
    assert_eq!(d.current(), 9600);
    let mut chunk = good(1);
    chunk.extend(good(2));
    chunk.extend(good(3));
    assert_eq!(d.observe(secs(7), &chunk), Verdict::Locked(9600));
    assert_eq!(d.current(), 9600);
}

// --- criterion 13 -------------------------------------------------------------------------------

proptest! {
    #[test]
    fn bytes_that_are_not_sentences_never_lock(
        chunks in proptest::collection::vec(proptest::collection::vec(any::<u8>(), 0..300), 0..40),
    ) {
        let mut d = detector();
        let mut now = Duration::ZERO;
        for chunk in &chunks {
            // Random bytes would need three correct checksums in a row; take the sentence starts away
            // so that the property is exact.
            let cleaned: Vec<u8> = chunk.iter().map(|b| if matches!(b, b'$' | b'!') { b'.' } else { *b }).collect();
            now += ms(100);
            prop_assert!(!matches!(d.observe(now, &cleaned), Verdict::Locked(_)));
        }
    }

    #[test]
    fn chunks_cut_anywhere_lock_the_same(cut in 0usize..80) {
        let mut input = good(1);
        input.extend(good(2));
        input.extend(good(3));
        let cut = cut.min(input.len());
        let mut d = detector();
        d.observe(ms(0), &input[..cut]);
        prop_assert_eq!(d.observe(ms(1), &input[cut..]), Verdict::Locked(4800));
    }
}

// --- criteria 14 to 16 --------------------------------------------------------------------------

#[test]
fn the_first_window_starts_at_the_first_call_and_each_next_one_at_its_switch() {
    let mut d = detector();
    // The first call starts the window at 10 s.
    assert_eq!(d.tick(secs(10)), Verdict::Probing(4800));
    assert_eq!(d.tick(secs(12) + ms(999)), Verdict::Probing(4800));
    assert_eq!(d.tick(secs(13)), Verdict::Probing(38400));
    assert_eq!(d.current(), 38400);
    // The next window starts at the call that switched, at 13 s.
    assert_eq!(d.tick(secs(15) + ms(999)), Verdict::Probing(38400));
    assert_eq!(d.tick(secs(16)), Verdict::Probing(9600));
}

#[test]
fn noise_does_not_extend_a_window() {
    let mut d = detector();
    d.observe(secs(0), b"\xFF\xFF");
    assert_eq!(d.observe(secs(2), b"\xFF\xFF"), Verdict::Probing(4800));
    assert_eq!(d.observe(secs(3), b"\xFF\xFF"), Verdict::Probing(38400));
}

#[test]
fn a_switch_forgets_the_sentences_of_the_rate_before() {
    let mut d = detector();
    d.observe(secs(0), &good(1));
    d.observe(secs(1), &good(2));
    assert_eq!(d.observe(secs(3), b"\xFF"), Verdict::Probing(38400));
    // Two good ones were seen at 4800; they do not count at 38400.
    assert_eq!(d.observe(secs(3), &good(3)), Verdict::Probing(38400));
    assert_eq!(d.observe(secs(3), &good(4)), Verdict::Probing(38400));
    assert_eq!(d.observe(secs(3), &good(5)), Verdict::Locked(38400));
}

#[test]
fn a_switch_forgets_half_a_line_too() {
    let mut d = detector();
    let first = good(1);
    d.observe(secs(0), &first[..5]);
    assert_eq!(d.observe(secs(3), b""), Verdict::Probing(38400));
    // The rest of the line, without its start, is not a sentence and must not be joined to the part
    // that was read at the other rate.
    d.observe(secs(3), &first[5..]);
    d.observe(secs(3), &good(10));
    assert_eq!(d.observe(secs(3), &good(11)), Verdict::Probing(38400));
    assert_eq!(d.observe(secs(3), &good(12)), Verdict::Locked(38400));
}

#[test]
fn every_rate_failing_is_no_signal_once() {
    let mut d = detector();
    let mut seen = Vec::new();
    let mut now = secs(0);
    // Two cycles: the windows start at the switch, so every call here is one window on.
    for _ in 0..13 {
        seen.push(d.tick(now));
        now += secs(3);
    }
    assert_eq!(
        seen,
        vec![
            Verdict::Probing(4800),
            Verdict::Probing(38400),
            Verdict::Probing(9600),
            Verdict::Probing(19200),
            Verdict::Probing(57600),
            Verdict::Probing(115200),
            Verdict::NoSignal,
            Verdict::Probing(38400),
            Verdict::Probing(9600),
            Verdict::Probing(19200),
            Verdict::Probing(57600),
            Verdict::Probing(115200),
            Verdict::NoSignal,
        ]
    );
}

#[test]
fn after_no_signal_the_first_rate_is_current_again() {
    let mut d = detector();
    let mut now = secs(0);
    for _ in 0..7 {
        d.tick(now);
        now += secs(3);
    }
    assert_eq!(d.current(), 4800);
}

#[test]
fn a_silent_port_cycles_on_ticks_alone() {
    let mut d = detector();
    let mut rates = std::collections::BTreeSet::new();
    let mut now = secs(0);
    for _ in 0..20 {
        if let Verdict::Probing(r) = d.tick(now) {
            rates.insert(r);
        }
        now += secs(1);
    }
    assert_eq!(rates.len(), 6);
}

// --- criterion 17 -------------------------------------------------------------------------------

#[test]
fn a_stream_at_38400_is_found_after_4800_and_no_other() {
    let mut d = detector();
    let mut tried = vec![d.current()];
    let mut n = 0;
    let mut now = Duration::ZERO;
    let verdict = loop {
        now += ms(100);
        assert!(now < secs(60), "never locked");
        let chunk = if d.current() == 38400 {
            n += 1;
            good(n)
        } else {
            // What a wrong rate looks like: bytes with the high bit set.
            vec![0xE6, 0x98, 0x80, 0xFE, 0x0D, 0x0A]
        };
        let v = d.observe(now, &chunk);
        if let Verdict::Probing(r) = v
            && tried.last() != Some(&r)
        {
            tried.push(r);
        }
        if let Verdict::Locked(_) = v {
            break v;
        }
    };
    assert_eq!(verdict, Verdict::Locked(38400));
    assert_eq!(tried, vec![4800, 38400]);
}

#[test]
fn a_stream_at_the_last_rate_is_found_after_five_windows() {
    let mut d = detector();
    let mut now = Duration::ZERO;
    let mut n = 0;
    loop {
        now += ms(100);
        assert!(now < secs(60), "never locked");
        let chunk = if d.current() == 115_200 {
            n += 1;
            good(n)
        } else {
            vec![0x00, 0xFF]
        };
        if let Verdict::Locked(rate) = d.observe(now, &chunk) {
            assert_eq!(rate, 115_200);
            // Five windows of 3 s, then three sentences.
            assert!(now >= secs(15) && now < secs(16), "{now:?}");
            break;
        }
    }
}

// --- criterion 18 -------------------------------------------------------------------------------

#[test]
fn locked_stays_locked_whatever_follows() {
    let mut d = detector();
    let mut chunk = good(1);
    chunk.extend(good(2));
    chunk.extend(good(3));
    assert_eq!(d.observe(ms(0), &chunk), Verdict::Locked(4800));
    assert_eq!(d.observe(secs(100), b"\xFF\xFF"), Verdict::Locked(4800));
    assert_eq!(d.tick(secs(200)), Verdict::Locked(4800));
    assert_eq!(d.current(), 4800);
}

#[test]
fn restart_begins_again_with_a_hint() {
    let mut d = detector();
    let mut chunk = good(1);
    chunk.extend(good(2));
    chunk.extend(good(3));
    d.observe(ms(0), &chunk);
    d.restart(Some(38400));
    assert_eq!(d.current(), 38400);
    assert_eq!(d.tick(secs(1)), Verdict::Probing(38400));
    // And with no hint it begins at the first rate.
    d.restart(None);
    assert_eq!(d.current(), 4800);
    // Its window starts afresh.
    assert_eq!(d.tick(secs(500)), Verdict::Probing(4800));
    assert_eq!(d.tick(secs(502)), Verdict::Probing(4800));
}

// --- SPEC-0025, criteria 16 and 17 -------------------------------------------------------------

fn gateway(format: GatewayFormat) -> BaudDetector {
    let config = BaudConfig {
        expects: Some(format),
        ..BaudConfig::default()
    };
    BaudDetector::new(config, None)
}

/// A received NGT-1 frame between its marks, with a byte that has the top bit set.
fn binary() -> Vec<u8> {
    let body = [
        0x93, 0x0D, 2, 0x02, 0xFD, 0x01, 0xFF, 0x80, 0, 0, 0, 0, 2, 0xAA, 0xBB,
    ];
    let sum = body.iter().fold(0u8, |sum, b| sum.wrapping_add(*b));
    let mut frame = vec![0x10, 0x02];
    frame.extend(body);
    frame.push(0u8.wrapping_sub(sum));
    frame.extend([0x10, 0x03]);
    frame
}

/// Three lines, or frames, of each format.
fn three(format: GatewayFormat) -> Vec<u8> {
    let one: Vec<u8> = match format {
        GatewayFormat::YachtDevicesRaw => {
            b"17:33:21.107 R 19F51323 01 02 03 04 05 06 07 08\r\n".to_vec()
        }
        GatewayFormat::ActisenseAscii => b"A173321.107 23FF7 1F513 012F3070002F30\r\n".to_vec(),
        GatewayFormat::Ikonvert => b"!PDGY,127250,2,1,255,1.5,AQID\r\n".to_vec(),
        GatewayFormat::Candump => b"(1.0) can0 09F80123#0102030405060708\n".to_vec(),
        GatewayFormat::ActisenseBinary => binary(),
    };
    one.repeat(3)
}

const FORMATS: [GatewayFormat; 5] = [
    GatewayFormat::YachtDevicesRaw,
    GatewayFormat::ActisenseAscii,
    GatewayFormat::Ikonvert,
    GatewayFormat::Candump,
    GatewayFormat::ActisenseBinary,
];

// Criterion 16.
#[test]
fn a_gateway_locks_on_its_own_format_and_no_other() {
    for format in FORMATS {
        for sent in FORMATS {
            let locked = gateway(format).observe(ms(0), &three(sent)) == Verdict::Locked(4800);
            assert_eq!(locked, format == sent, "{format:?} hears {sent:?}");
        }
        let nmea = gateway(format).observe(ms(0), &three_good());
        assert_eq!(nmea, Verdict::Probing(4800), "{format:?}");
        // Two are not enough.
        let one = three(format).len() / 3;
        let two = gateway(format).observe(ms(0), &three(format)[..2 * one]);
        assert_eq!(two, Verdict::Probing(4800), "{format:?}");
    }
}

// Criterion 17.
#[test]
fn a_gateways_top_bit_is_data() {
    let mut d = gateway(GatewayFormat::ActisenseAscii);
    let bytes = with_parity(&three(GatewayFormat::ActisenseAscii), false);
    assert_eq!(d.observe(ms(0), &bytes), Verdict::Probing(4800));
    assert!(!d.high_bit_is_parity());
}
