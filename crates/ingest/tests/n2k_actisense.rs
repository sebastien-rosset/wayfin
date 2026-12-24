//! SPEC-0096 criterion 4 and SPEC-0107 criterion 8: recordings of Actisense gateways' binary
//! streams are read whole and give positions.

#![allow(clippy::expect_used)] // A helper outside a test reads the recording.

use std::time::Duration;

use engine_api::Value;
use ingest::mapping::Origin;
use ingest::n2k::fast::Limits;
use ingest::n2k::pgn::is_fast;
use ingest::n2k::stream::{GatewayFormat, GatewayReader};
use ingest::receive::{Gateway, Received, Rejection};
use ingest::stream::frame::{Framing, LineFramer};
use navcore::store::Report;

const RECORDINGS: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../third-party-data/nmea2000/go-nmea-client/actisense/testdata/",
);

/// The frames, the invalid ones and the positions of a recording.
fn read(name: &str) -> (usize, usize, usize) {
    let bytes = std::fs::read(format!("{RECORDINGS}{name}")).expect("the recording");
    let mut framer = LineFramer::with_framing(Framing::ActisenseBinary);
    let mut gateway = Gateway::new(Origin::new("gw"), GatewayFormat::ActisenseBinary);
    let (mut frames, mut invalid, mut positions) = (0, 0, 0);
    for (number, chunk) in bytes.chunks(64).enumerate() {
        let at = Duration::from_millis(number as u64);
        framer.push(chunk, |frame| {
            frames += 1;
            match gateway.receive(at, frame) {
                Err(Rejection::Invalid) => invalid += 1,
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
    (frames, invalid, positions)
}

#[test]
fn a_recording_of_an_ngt1_has_positions() {
    let (frames, invalid, positions) = read("actisense-serial-ng1-cat-usb-2021-05-14-1005.bin");
    assert!(frames > 1000, "{frames}");
    assert_eq!(invalid, 0);
    assert!(positions > 100, "{positions}");
}

#[test]
fn a_recording_of_raw_frames_has_positions() {
    let (frames, invalid, positions) = read("actisense_rawactisense_20221028_10s.txt");
    assert_eq!((frames, invalid), (4760, 0));
    assert!(positions > 50, "{positions}");
}

#[test]
fn a_recording_of_n2k_frames_has_positions() {
    let (frames, invalid, positions) = read("actisense_n2kactisense.bin");
    assert_eq!((frames, invalid), (2022, 0));
    assert!(positions > 50, "{positions}");
}

/// SPEC-0108 criterion 8: the messages and the invalid frames of a file.
fn read_log(path: &str) -> (usize, usize) {
    let root = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../third-party-data/nmea2000/"
    );
    let bytes = std::fs::read(format!("{root}{path}")).expect("the recording");
    let mut framer = LineFramer::with_framing(Framing::ActisenseLog);
    let mut reader = GatewayReader::new(GatewayFormat::ActisenseBinary, Limits::default(), is_fast);
    let mut messages = 0;
    framer.push(&bytes, |frame| {
        messages += usize::from(reader.line(Duration::ZERO, frame).is_some());
    });
    (
        messages,
        usize::try_from(reader.counters().invalid).expect("small"),
    )
}

#[test]
fn the_ebl_and_dle_recordings_give_messages() {
    // (file, at least this many messages, invalid frames: a checksum that is wrong in the file)
    for (path, least, invalid) in [
        ("canboat/samples/actisense-523.rx.ebl", 384, 1),
        ("canboat/samples/actisense1.ebl", 13, 1),
        ("canboat/samples/pgn1.ebl", 1, 0),
        ("canboat/samples/ydnu-02-raymarine-ev1.dle", 23_535, 0),
        (
            "go-nmea-client/actisense/testdata/actisense_w2k1_bst95.ebl",
            15,
            0,
        ),
    ] {
        let (messages, bad) = read_log(path);
        assert!(messages >= least, "{path}: {messages}");
        assert_eq!(bad, invalid, "{path}");
    }
}
