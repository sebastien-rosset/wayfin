//! SPEC-0022 criterion 10: the encoders never panic, and what they write is a valid sentence that the
//! decoder reads as the same kind of sentence. Run with `cargo +nightly fuzz run encode_roundtrip` from
//! `crates/ingest` (see ADR-0023).
//!
//! The input is decoded as any sentence would be; every output sentence that decodes is written again
//! with the talker of a plotter, and the result is decoded once more.

#![no_main]

use ingest::nmea0183::encode;
use ingest::nmea0183::parse::{Sentence, Talker, parse};
use ingest::nmea0183::validate;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    let Ok(sentence) = parse(text) else {
        return;
    };
    let talker = Talker::ECDIS;
    let (written, formatter) = match &sentence {
        Sentence::Apb(s) => (encode::apb(talker, s), "APB"),
        Sentence::Rmb(s) => (encode::rmb(talker, s), "RMB"),
        Sentence::Xte(s) => (encode::xte(talker, s), "XTE"),
        Sentence::Bwc(s) => (encode::bwc(talker, s), "BWC"),
        Sentence::Bwr(s) => (encode::bwr(talker, s), "BWR"),
        Sentence::Bod(s) => (encode::bod(talker, s), "BOD"),
        Sentence::Wpl(s) => (encode::wpl(talker, s), "WPL"),
        _ => return,
    };
    let Ok(written) = written else {
        return;
    };
    assert!(written.len() <= encode::MAX_OUTPUT_LEN, "{written}");
    assert!(validate(&written).is_ok(), "{written}");
    let again = parse(&written).unwrap_or_else(|e| panic!("{written}: {e:?}"));
    let same_kind = matches!(
        (&again, formatter),
        (Sentence::Apb(_), "APB")
            | (Sentence::Rmb(_), "RMB")
            | (Sentence::Xte(_), "XTE")
            | (Sentence::Bwc(_), "BWC")
            | (Sentence::Bwr(_), "BWR")
            | (Sentence::Bod(_), "BOD")
            | (Sentence::Wpl(_), "WPL")
    );
    assert!(same_kind, "{written}");
});
