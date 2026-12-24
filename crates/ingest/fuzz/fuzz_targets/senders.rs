//! SPEC-0115 criterion 12: any lines from any senders at any times: no panic, and no more senders
//! than the limit. Run with `cargo +nightly fuzz run senders` from `crates/ingest` (see ADR-0023).

#![no_main]

use std::net::IpAddr;
use std::time::Duration;

use ingest::mapping::Origin;
use ingest::n2k::stream::GatewayFormat;
use ingest::receive::{Gateway, Sentences};
use ingest::receive::senders::{MAX_SENDERS, Senders};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let mut senders = Senders::new(Origin::new("fuzz"));
    let mut gateways = Senders::new(Origin::new("fuzz"));
    let mut at = Duration::ZERO;
    for line in data.split(|&byte| byte == b'\n') {
        let [who, wait, rest @ ..] = line else {
            continue;
        };
        at += Duration::from_secs(u64::from(*wait % 80));
        let address = IpAddr::from([10, 0, 0, who % 20]);
        if let Some(turn) = senders.turn(at, Some(address), Sentences::new) {
            let _ = turn.reader.receive(at, rest);
        }
        assert!(senders.len() <= MAX_SENDERS);
        let gateway = |origin| Gateway::new(origin, GatewayFormat::YachtDevicesRaw);
        if let Some(turn) = gateways.turn(at, Some(address), gateway) {
            let _ = turn.reader.receive(at, rest);
        }
    }
});
