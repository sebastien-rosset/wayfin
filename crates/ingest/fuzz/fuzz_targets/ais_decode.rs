//! SPEC-0019 criterion 22: the AIS bits, the armoring and the message decoder never panic and keep
//! their bounds; SPEC-0070 criterion 11 for the data of the binary messages. Run with `cargo +nightly fuzz run ais_decode` from `crates/ingest` (see ADR-0023).
//!
//! The input is used three ways: as bits (a message of any length, whose first six bits are its
//! type), as an armored payload with the first byte as the fill count, and as lines for the
//! assembler, each with a correct checksum so that the decoder sees the text.

#![no_main]

use std::time::Duration;

use ingest::nmea0183::ais::application::{self, Application, Carrier, Lasting};
use ingest::nmea0183::ais::{AisMessage, Bits, decode, unarmor};
use ingest::nmea0183::assemble::Limits;
use ingest::nmea0183::checksum;
use ingest::nmea0183::message::{AisAssembler, Assembled};
use ingest::nmea0183::parse::{Sentence, parse};
use libfuzzer_sys::fuzz_target;

/// Most bits an assembled message can have: nine sentences of at most 256 characters (SPEC-0019).
const MOST_BITS: usize = 9 * 256 * 6;

/// Decodes a message, and reads what a beacon says in it and the content of its data.
fn read(bits: &Bits) {
    match decode(bits) {
        Ok(AisMessage::SafetyBroadcast(message)) => {
            let _ = message.beacon_state();
            let _ = message.epirb_hex_id();
        }
        Ok(AisMessage::Binary(message)) => {
            let _ = message.content();
        }
        Ok(AisMessage::SlotBinary(message)) => {
            let _ = message.content();
        }
        _ => {}
    }
}

/// SPEC-0070 criterion 11: any bits as the data of a message with any numbers. The first byte chooses
/// one of the known numbers and the form, so that most inputs reach a layout.
fn read_application(data: &[u8]) {
    let Some((first, rest)) = data.split_first() else {
        return;
    };
    let bits = Bits::from_bits(
        rest.iter()
            .flat_map(|byte| (0..8).map(move |shift| byte >> shift & 1 == 1)),
    );
    let (area, function) = match first % 64 {
        function @ 0..=47 => (1, function),
        48..=50 => (200, 10),
        51 => (200, 21),
        52 => (200, 22),
        53..=54 => (200, 23),
        55..=56 => (200, 24),
        57..=58 => (200, 40),
        59 => (200, 55),
        60..=61 => (235, 10),
        62 => (250, 10),
        _ => (316, 1),
    };
    let carrier = Carrier {
        addressed: first & 64 != 0,
        slot: first & 128 != 0,
    };
    let content = application::read(carrier, area, function, &bits);
    // The lists keep the bounds of the spec.
    match &content {
        Some(Application::Notice(notice)) => {
            assert!(notice.shapes.len() <= 10);
            assert!(!notice.shapes.is_empty() || notice.lasting == Lasting::Cancelled);
        }
        Some(Application::Route(route)) => {
            assert!(route.points.len() <= 16);
            assert!(!route.points.is_empty() || route.lasting == Lasting::Cancelled);
        }
        Some(Application::CentreTargets(targets)) => assert!((1..=4).contains(&targets.len())),
        Some(Application::TidalWindow(window)) => assert!((1..=3).contains(&window.places.len())),
        Some(Application::InlandLevels(levels)) => assert!((1..=4).contains(&levels.gauges.len())),
        Some(Application::Sensors(reports)) => assert!((1..=8).contains(&reports.len())),
        Some(Application::Cargo(cargo)) => assert!((1..=28).contains(&cargo.items.len())),
        _ => {}
    }
}

fuzz_target!(|data: &[u8]| {
    // As bits.
    let bits = Bits::from_bits(
        data.iter()
            .flat_map(|byte| (0..8).map(move |shift| byte >> shift & 1 == 1)),
    );
    read(&bits);
    read_application(data);
    for (start, len) in [(0, 6), (3, 30), (37, 64), (100, 65), (1000, 12)] {
        let _ = bits.unsigned(start, len);
        let _ = bits.signed(start, len);
        let _ = bits.text(start, len);
    }

    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    // As a payload.
    if let Some((first, rest)) = data.split_first() {
        if let Ok(payload) = std::str::from_utf8(rest) {
            if let Ok(bits) = unarmor(payload, first % 8) {
                assert!(bits.len() <= payload.len() * 6);
                read(&bits);
            }
        }
    }
    // As sentences.
    let mut assembler = AisAssembler::new(Limits {
        max_groups: 4,
        timeout: Duration::from_millis(500),
    });
    let mut now: u64 = 1_000;
    for line in text.lines().take(200) {
        let delta = (line.len() as u64) * 37;
        now = if line.starts_with('-') {
            now.saturating_sub(delta)
        } else {
            now.saturating_add(delta)
        };
        let framed = format!("!{line}*{:02X}", checksum(line));
        if let Ok(Sentence::Vdm(sentence)) = parse(&framed) {
            if let Assembled::Complete(frame) = assembler.push(Duration::from_millis(now), sentence)
            {
                assert!(frame.bits.len() <= MOST_BITS);
                read(&frame.bits);
            }
        }
        assert!(assembler.pending() <= 4);
    }
});
