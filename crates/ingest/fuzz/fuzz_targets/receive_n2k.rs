//! Any lines through a gateway connection of each format: no panic.
#![no_main]

use std::time::Duration;

use ingest::mapping::Origin;
use ingest::n2k::stream::GatewayFormat;
use ingest::receive::Gateway;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let [format, rest @ ..] = data else { return };
    let format = [
        GatewayFormat::YachtDevicesRaw,
        GatewayFormat::ActisenseAscii,
        GatewayFormat::Ikonvert,
        GatewayFormat::Candump,
    ][usize::from(*format) % 4];
    let mut gateway = Gateway::new(Origin::new("fuzz"), format);
    for (number, line) in rest.split(|&b| b == b'\n').enumerate() {
        let at = Duration::from_millis(number as u64 * 100);
        let _ = gateway.receive(at, line);
    }
});
