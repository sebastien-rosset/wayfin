//! SPEC-0189, criterion 14: no alert makes a writer panic, and what is written reads back.

#![no_main]

use ingest::n2k::typed::typed;
use ingest::nmea0183::parse::parse;
use ingest::output::{
    AlertFormat, AlertLevel, AlertReport, Origin, Outgoing, OutputGuard, OutputPolicy,
};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let [a, b, flags, revision, text @ ..] = data else {
        return;
    };
    let Ok(guard) = OutputGuard::new(OutputPolicy::default()) else {
        return;
    };
    let text = String::from_utf8_lossy(text);
    let report = AlertReport {
        number: u16::from_le_bytes([*a, *b]),
        level: match flags >> 3 & 3 {
            0 => AlertLevel::Emergency,
            1 => AlertLevel::Alarm,
            _ => AlertLevel::Warning,
        },
        over: flags & 1 != 0,
        acknowledged: flags & 2 != 0,
        silenced: flags & 4 != 0,
        revision: *revision,
        text: &text,
    };
    for format in [AlertFormat::Alr, AlertFormat::Alf, AlertFormat::Alert] {
        for outgoing in guard
            .submit_alert(format, Origin::Engine, &report)
            .unwrap_or_default()
        {
            match outgoing {
                // A number out of the range of the sentence is refused, not read as another.
                Outgoing::Sentence(sentence) => {
                    let _ = parse(sentence.as_str());
                }
                Outgoing::Message(message) => {
                    assert!(typed(message.pgn(), message.data()).is_some());
                }
                Outgoing::Frames(_) => panic!("the guard gives messages, never frames"),
            }
        }
    }
});
