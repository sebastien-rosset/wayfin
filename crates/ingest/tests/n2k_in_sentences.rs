//! SPEC-0094 criterion 5: a MiniPlex-3's own recording, read on an NMEA 0183 connection, gives the
//! position its NMEA 0183 sentences give.

use std::time::Duration;

use engine_api::Value;
use ingest::mapping::Origin;
use ingest::receive::{Received, Sentences};
use navcore::store::Report;

const RECORDING: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../third-party-data/nmea2000/canboat/samples/miniplex-3wi-n2k-mxpgn.txt"
);

// The position is that of the RMC sentences in `miniplex-3wi-n2k-nmea0183.txt`, beside the recording.
#[test]
fn a_miniplex_recording_is_where_its_own_rmc_says() {
    let text = std::fs::read(RECORDING).expect("the recording");
    let mut lines = Sentences::new(Origin::new("mux"));
    let mut positions = 0;
    let mut long = 0;
    for (number, line) in text.split(|&b| b == b'\n').enumerate() {
        let at = Duration::from_millis(number as u64);
        let Ok(Received::Values(entries)) = lines.receive(at, line.trim_ascii_end()) else {
            continue;
        };
        for entry in entries {
            // 129029 is a fast packet of several frames.
            long += u32::from(entry.source.as_str().ends_with(":129029"));
            let Report::Value {
                value: Value::Position(p),
                ..
            } = entry.report
            else {
                continue;
            };
            positions += 1;
            assert!((p.latitude_degrees() - 52.35).abs() < 0.01, "{p:?}");
            assert!((p.longitude_degrees() - 5.083).abs() < 0.01, "{p:?}");
        }
    }
    assert!(positions > 150, "{positions}");
    assert!(long > 0);
}
