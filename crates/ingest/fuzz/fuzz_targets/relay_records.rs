//! SPEC-0164: writing what was decoded from any input never panics. The input is used as the bits of
//! an AIS message, as a DSC sentence and as the payload of PGN 129808.

#![no_main]

use std::time::Duration;

use ingest::mapping::ais::{Said, said};
use ingest::mapping::dsc;
use ingest::n2k::Message;
use ingest::nmea0183::ais::{Bits, decode};
use ingest::nmea0183::checksum;
use ingest::nmea0183::dsc::DscAssembler;
use ingest::nmea0183::parse::{Sentence, Talker, parse};
use ingest::output::{OutputGuard, OutputKind, OutputPolicy, Protocol, RelayRecord};
use libfuzzer_sys::fuzz_target;

fn write(record: RelayRecord<'_>) {
    let Ok(mut guard) = OutputGuard::new(OutputPolicy::default()) else {
        return;
    };
    guard.set_enabled(Duration::ZERO, OutputKind::Relay(record.kind()), true);
    for protocol in [Protocol::Nmea0183, Protocol::Nmea2000] {
        let _ = guard.submit_record(Duration::ZERO, protocol, Duration::ZERO, record, 9);
    }
}

fn call(news: &[engine_api::CallNews]) {
    for news in news {
        if let engine_api::CallNews::Received(call) | engine_api::CallNews::Expanded(call) = news {
            write(RelayRecord::Call {
                call,
                expanded: true,
            });
        }
    }
}

fuzz_target!(|data: &[u8]| {
    let bits = Bits::from_bits(
        data.iter()
            .flat_map(|byte| (0..8).map(move |shift| byte >> shift & 1 == 1)),
    );
    if let Ok(message) = decode(&bits)
        && let Said::Target { mmsi, report } = said(&message, false, Talker::ECDIS)
    {
        write(RelayRecord::Station {
            mmsi,
            report: &report,
        });
    }
    let message = Message {
        pgn: 129_808,
        priority: 4,
        source: 1,
        destination: None,
        time: Default::default(),
        data: data.to_vec(),
    };
    if let Some(news) = dsc::said_n2k(&message) {
        call(&[news]);
    }
    if let Ok(text) = std::str::from_utf8(data) {
        let framed = format!("$CVDSC,{text}*{:02X}", checksum(&format!("CVDSC,{text}")));
        if let Ok(Sentence::Dsc(sentence)) = parse(&framed) {
            let mut assembler = DscAssembler::default();
            call(&dsc::news(assembler.push_call(Duration::ZERO, sentence)));
        }
    }
});
