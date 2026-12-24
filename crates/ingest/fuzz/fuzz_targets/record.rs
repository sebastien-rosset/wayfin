//! Any line is turned into recorded lines without a panic (SPEC-0095).

#![no_main]

use std::time::Duration;

use ingest::n2k::stream::GatewayFormat;
use ingest::record::{Candump, tagged};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    for format in [
        GatewayFormat::YachtDevicesRaw,
        GatewayFormat::ActisenseAscii,
        GatewayFormat::Ikonvert,
        GatewayFormat::Candump,
        GatewayFormat::ActisenseBinary,
    ] {
        let mut recorder = Candump::new(format, None);
        for line in data.split(|&b| b == b'\n') {
            let _ = recorder.lines(Duration::from_secs(1), "fuzz", line);
        }
    }
    let _ = tagged(Duration::from_secs(1), "fuzz", data);
});
