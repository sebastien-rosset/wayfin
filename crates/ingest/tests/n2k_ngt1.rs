//! SPEC-0096 criterion 4: the serial output of a real Actisense NGT-1 gives positions.

use std::time::Duration;

use engine_api::Value;
use ingest::mapping::Origin;
use ingest::n2k::stream::GatewayFormat;
use ingest::receive::{Gateway, Received};
use ingest::stream::frame::{Framing, LineFramer};
use navcore::store::Report;

const RECORDING: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../third-party-data/nmea2000/go-nmea-client/actisense/testdata/",
    "actisense-serial-ng1-cat-usb-2021-05-14-1005.bin"
);

#[test]
fn a_recording_of_an_ngt1_has_positions() {
    let bytes = std::fs::read(RECORDING).expect("the recording");
    let mut framer = LineFramer::with_framing(Framing::Ngt1);
    let mut gateway = Gateway::new(Origin::new("ngt"), GatewayFormat::Ngt1);
    let (mut frames, mut invalid, mut positions) = (0, 0, 0);
    for (number, chunk) in bytes.chunks(64).enumerate() {
        let at = Duration::from_millis(number as u64);
        framer.push(chunk, |frame| {
            frames += 1;
            match gateway.receive(at, frame) {
                Err(ingest::receive::Rejection::Invalid) => invalid += 1,
                Ok(Received::Values(entries)) => {
                    positions += entries
                        .iter()
                        .filter(|e| {
                            matches!(
                                e.report,
                                Report::Value {
                                    value: Value::Position(_),
                                    ..
                                }
                            )
                        })
                        .count();
                }
                _ => {}
            }
        });
    }
    assert!(frames > 1000, "{frames}");
    assert_eq!(invalid, 0);
    assert!(positions > 100, "{positions}");
}
