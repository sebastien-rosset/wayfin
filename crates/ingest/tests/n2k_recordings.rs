//! The NMEA 2000 decoders over public recordings, committed in `third-party-data/nmea2000/` (see its
//! README). Every file is either read, or listed here as being in a form that is not read yet.
//!
//! Yacht Devices RAW, Actisense N2K ASCII, iKonvert and `candump` lines go through the product's
//! parsers. The canboat "plain" form, PCAN-View traces, SocketCAN `pcap` captures, the CSV tables of
//! Garmin's diagnostics and the weather station's log have no product reader, so this test converts
//! them.
//!
//! The normal test run reads the start of each file, which keeps it quick (it also runs once for each
//! mutant of the mutation tests). The nightly workflow reads every line:
//! `cargo test --release -p ingest --test n2k_recordings -- --ignored`.

#![allow(clippy::expect_used, clippy::panic)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use engine_api::Monotonic;
use ingest::mapping::Origin;
use ingest::mapping::n2k::Mapper;
use ingest::n2k::candump::{CandumpLine, parse_candump};
use ingest::n2k::fast::{FastPacketAssembler, Limits, Reassembled};
use ingest::n2k::gateway::parse_actisense_ascii;
use ingest::n2k::pgn::{decode, is_fast};
use ingest::n2k::stream::{GatewayFormat, GatewayReader};
use ingest::n2k::typed::{Typed, typed};
use ingest::n2k::{CanId, Frame, Message};
use navcore::contract;
use navcore::store::Report;

fn hex(text: &str) -> Option<u8> {
    u8::from_str_radix(text, 16).ok()
}

/// `time,priority,pgn,source,destination,length,b0,b1,...`
fn plain(line: &str) -> Option<Message> {
    let mut fields = line.trim_end().split(',');
    let _time = fields.next()?;
    let priority: u8 = fields.next()?.parse().ok()?;
    let pgn: u32 = fields.next()?.parse().ok()?;
    let source: u8 = fields.next()?.parse().ok()?;
    let destination: u8 = fields.next()?.parse().ok()?;
    let length: usize = fields.next()?.parse().ok()?;
    let data: Vec<u8> = fields.map(hex).collect::<Option<_>>()?;
    (data.len() == length && !data.is_empty()).then(|| Message {
        pgn,
        priority,
        source,
        destination: (destination != 255).then_some(destination),
        time: None,
        data,
    })
}

/// A frame from its 29-bit identifier.
fn frame_of(id: u32, data: &[u8]) -> Option<Frame> {
    Frame::new(CanId::new(id)?, data)
}

/// PCAN-View: `number) milliseconds Rx identifier length b0 b1 ...`
fn pcan(line: &str) -> Option<Frame> {
    let mut fields = line.split_whitespace();
    fields.next()?.strip_suffix(')')?;
    let _time = fields.next()?;
    fields.next().filter(|way| matches!(*way, "Rx" | "Tx"))?;
    let id = u32::from_str_radix(fields.next()?, 16).ok()?;
    let length: usize = fields.next()?.parse().ok()?;
    let data: Vec<u8> = fields.map(hex).collect::<Option<_>>()?;
    frame_of(id, data.get(..length)?)
}

/// The weather station's log: `time: -> pgn identifier data`.
fn station(line: &str) -> Option<Frame> {
    let mut fields = line.split_whitespace();
    let _time = fields.next()?;
    fields.next().filter(|way| matches!(*way, "->" | "<-"))?;
    let _pgn = fields.next()?;
    let id = u32::from_str_radix(fields.next()?, 16).ok()?;
    frame_of(id, &hex_string(fields.next()?)?)
}

fn hex_string(text: &str) -> Option<Vec<u8>> {
    (0..text.len())
        .step_by(2)
        .map(|at| text.get(at..at + 2).and_then(hex))
        .collect()
}

/// Garmin's diagnostic tables: whole messages, the columns named by the first line.
fn garmin(text: &str) -> Vec<Message> {
    let mut lines = text.lines();
    let columns: Vec<&str> = lines.next().unwrap_or_default().split(',').collect();
    let column = |name: &str| columns.iter().position(|known| *known == name);
    let (Some(pgn), Some(source), Some(priority), Some(packet)) = (
        column("PGN"),
        column("Remote Address"),
        column("Priority"),
        column("Packet"),
    ) else {
        return Vec::new();
    };
    lines
        .filter_map(|line| {
            let fields: Vec<&str> = line.split(',').collect();
            Some(Message {
                pgn: fields.get(pgn)?.parse().ok()?,
                priority: fields.get(priority)?.parse().ok()?,
                source: fields.get(source)?.parse().ok()?,
                destination: None,
                time: None,
                data: hex_string(fields.get(packet)?.trim().strip_prefix("0x")?)?,
            })
        })
        .collect()
}

/// The first `records` frames of a `pcap` file of SocketCAN frames (link type 227): each record
/// holds the identifier in network order, the length, three bytes of padding and the data.
fn pcap(bytes: &[u8], records: usize) -> Vec<Frame> {
    let little = |at: usize| {
        let field = bytes.get(at..at.checked_add(4)?)?;
        Some(u32::from_le_bytes(field.try_into().ok()?))
    };
    assert_eq!(little(0), Some(0xa1b2_c3d4), "a little-endian pcap");
    assert_eq!(little(20), Some(227), "SocketCAN frames");
    let mut found = Vec::new();
    let mut at = 24;
    while found.len() < records {
        let Some(length) = little(at + 8).and_then(|n| usize::try_from(n).ok()) else {
            break;
        };
        let Some(record) = bytes.get(at + 16..at + 16 + length) else {
            break;
        };
        at += 16 + length;
        let frame = record.first_chunk::<4>().and_then(|id| {
            let id = u32::from_be_bytes(*id);
            // Only data frames with an extended identifier are NMEA 2000.
            let extended = id & 0xE000_0000 == 0x8000_0000;
            let length = usize::from(*record.get(4)?);
            let data = record.get(8..8 + length)?;
            extended.then(|| frame_of(id & 0x1FFF_FFFF, data)).flatten()
        });
        found.extend(frame);
    }
    found
}

/// The messages that frames make.
fn assembled(frames: impl IntoIterator<Item = Frame>) -> Vec<Message> {
    let mut assembler = FastPacketAssembler::new(Limits::default(), is_fast);
    frames
        .into_iter()
        .filter_map(|frame| match assembler.push(Duration::ZERO, frame) {
            Reassembled::Message(message) => Some(message),
            _ => None,
        })
        .collect()
}

fn gateway_format(line: &str) -> Option<GatewayFormat> {
    let bytes = line.as_bytes();
    if line.starts_with("!PDGY,") {
        Some(GatewayFormat::Ikonvert)
    } else if parse_actisense_ascii(line).is_ok() {
        Some(GatewayFormat::ActisenseAscii)
    } else if bytes.get(2) == Some(&b':') && matches!(bytes.get(12..15), Some(b" R " | b" T ")) {
        Some(GatewayFormat::YachtDevicesRaw)
    } else if matches!(parse_candump(line), Ok(CandumpLine::Frame(_))) {
        Some(GatewayFormat::Candump)
    } else {
        None
    }
}

/// The messages of one file, and the gateway lines the product's parsers refused.
///
/// A canboat plain file holds either frames or whole messages, and only sometimes says which. A fast
/// packet's frames are all eight bytes long, so another length means whole messages; a file that gives
/// nothing when read as frames holds whole messages of eight bytes.
fn messages(text: &str) -> (Vec<Message>, Vec<String>) {
    let says_whole = text.lines().any(|line| {
        line.starts_with("# format=FAST")
            || plain(line).is_some_and(|message| is_fast(message.pgn) && message.data.len() != 8)
    });
    let found = read(text, says_whole);
    if found.0.is_empty() && !says_whole {
        read(text, true)
    } else {
        found
    }
}

fn read(text: &str, whole_messages: bool) -> (Vec<Message>, Vec<String>) {
    let mut refused = Vec::new();
    let mut found = Vec::new();
    let mut readers: Vec<(GatewayFormat, GatewayReader)> = Vec::new();
    let mut assembler = FastPacketAssembler::new(Limits::default(), is_fast);
    let mut assemble = |frame: Frame, found: &mut Vec<Message>| {
        if let Reassembled::Message(message) = assembler.push(Duration::ZERO, frame) {
            found.push(message);
        }
    };
    for line in text.lines() {
        if let Some(frame) = pcan(line).or_else(|| station(line)) {
            assemble(frame, &mut found);
        } else if let Some(format) = gateway_format(line) {
            if !readers.iter().any(|(known, _)| *known == format) {
                readers.push((
                    format,
                    GatewayReader::new(format, Limits::default(), is_fast),
                ));
            }
            for (_, reader) in readers.iter_mut().filter(|(known, _)| *known == format) {
                let count = |reader: &GatewayReader| {
                    let counters = reader.counters();
                    counters.invalid + counters.not_this_format + counters.too_long
                };
                let before = count(reader);
                found.extend(reader.line(Duration::ZERO, line.as_bytes()));
                if count(reader) > before {
                    refused.push(line.to_owned());
                }
            }
        } else if let Some(message) = plain(line) {
            let frame = CanId::from_parts(
                message.priority,
                message.pgn,
                message.source,
                message.destination,
            )
            .and_then(|id| Frame::new(id, &message.data));
            match frame {
                Some(frame) if !whole_messages && is_fast(message.pgn) => {
                    assemble(frame, &mut found);
                }
                _ => found.push(message),
            }
        }
    }
    (found, refused)
}

fn files(folder: &Path, found: &mut Vec<PathBuf>) {
    let entries =
        std::fs::read_dir(folder).unwrap_or_else(|error| panic!("{}: {error}", folder.display()));
    for entry in entries {
        let path = entry.expect("a readable folder").path();
        if path.is_dir() {
            files(&path, found);
        } else if path.file_name().is_some_and(|name| name != "LICENSE") {
            found.push(path);
        }
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
struct Tally {
    files_read: u64,
    messages: u64,
    /// Messages whose PGN is in the catalogue.
    catalogued: u64,
    /// Messages that a typed decoder reads.
    typed: u64,
    /// Values the mapping gives the store.
    entries: u64,
    refused_lines: u64,
}

/// What a run found in all the files.
#[derive(Debug, Default)]
struct Found {
    tallies: BTreeMap<String, Tally>,
    unread: BTreeSet<String>,
    refused: u64,
    /// Values that their path's contract does not take, by path (SPEC-0138, criterion 8).
    outside: BTreeMap<String, u64>,
    /// What the store is told, by PGN and path, with the engine or tank number as `*` (SPEC-0159).
    updates: BTreeMap<String, u64>,
}

/// Reads at most `lines` lines of each file.
fn run(lines: usize) -> Found {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../third-party-data/nmea2000");
    let mut all = Vec::new();
    files(&root, &mut all);
    all.retain(|path| path.parent() != Some(root.as_path()));
    all.sort();

    let mut found = Found::default();
    for path in all {
        let name = path
            .strip_prefix(&root)
            .expect("inside the folder")
            .to_string_lossy()
            .replace('\\', "/");
        let bytes = std::fs::read(&path).expect("a readable file");
        let end = bytes
            .iter()
            .enumerate()
            .filter(|(_, byte)| **byte == b'\n')
            .nth(lines.saturating_sub(1))
            .map_or(bytes.len(), |(at, _)| at);
        let text = String::from_utf8_lossy(&bytes[..end]);
        let (messages, refused) = if name.ends_with(".pcap") {
            (assembled(pcap(&bytes, lines)), Vec::new())
        } else if text.starts_with("Sequence #,") {
            (garmin(&text), Vec::new())
        } else {
            messages(&text)
        };
        let source = name.split('/').next().unwrap_or_default().to_owned();
        let tally = found.tallies.entry(source).or_default();
        found.refused += u64::try_from(refused.len()).expect("a small number");
        if messages.is_empty() {
            found.unread.insert(name);
            continue;
        }
        tally.files_read += 1;
        let mut mapper = Mapper::new(Origin::new("log"));
        for message in messages {
            tally.messages += 1;
            tally.catalogued += u64::from(decode(message.pgn, &message.data).is_some());
            tally.typed += u64::from(typed(message.pgn, &message.data).is_some());
            let entries = mapper.entries(&message, Monotonic::ZERO);
            tally.entries += u64::try_from(entries.len()).expect("a small number");
            for entry in &entries {
                let path = entry.key.path.as_str();
                *found
                    .updates
                    .entry(format!("{} {}", message.pgn, without_numbers(path)))
                    .or_default() += 1;
                let admitted = contract::of(path).is_some_and(|contract| match &entry.report {
                    Report::Value { value, .. } => contract.admits(value),
                    Report::NoValidData => true,
                });
                if !admitted {
                    *found.outside.entry(path.to_owned()).or_default() += 1;
                }
            }
        }
    }
    found
}

/// A path with each instance as `*`: `propulsion.engine1.x` and `tanks.fuel.0.x` are one kind.
fn without_numbers(path: &str) -> String {
    let parts: Vec<&str> = path
        .split('.')
        .map(|part| {
            if part.ends_with(|c: char| c.is_ascii_digit()) {
                "*"
            } else {
                part
            }
        })
        .collect();
    parts.join(".")
}

/// Holds the file of what the quick run tells the store. Write it again with
/// `N2K_BEHAVIOUR=write cargo test -p ingest --test n2k_recordings`, and say why in the pull request.
fn check_updates(found: &Found) {
    let text: String = found
        .updates
        .iter()
        .map(|(path, count)| format!("{path} {count}\n"))
        .collect();
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/n2k_recording_updates.txt");
    if std::env::var("N2K_BEHAVIOUR").is_ok_and(|v| v == "write") {
        std::fs::write(&file, &text).expect("a writable file");
    }
    let recorded = std::fs::read_to_string(&file).expect("the recorded updates");
    assert_eq!(
        text, recorded,
        "the store is told something else by the recordings"
    );
}

/// Files in a form that nothing here reads, each for one of these reasons:
/// - a product's own format, not read by the engine (#82): Actisense binary logs and command dumps
///   (`.ebl`, `.in`, `.dle`, `.bin`, `actisense-ngt1-*`, `actisense_rawactisense_*`, the W2K-1
///   payloads; a connection reads Actisense's binary streams, see `n2k_actisense.rs`), and NMEA 2000 wrapped in other sentences
///   (`$MXPGN`, `$PCDIN`, which an NMEA 0183 connection reads, see `n2k_in_sentences.rs`, and `$PSMD`);
/// - the decoded output of another tool, which would test its decoder, not ours: canboat's analysed and
///   JSON text (`merrimac-ydwg-2020.txt`, the `analyzed` log, the `ubsan` inputs);
/// - no NMEA 2000 traffic: a script, a README and an 11-bit CAN bus that is not NMEA 2000.
const UNREAD: &[&str] = &[
    "canboat/analyzer/tests/actisense-mxpgn.in",
    "canboat/analyzer/tests/miniplex.in",
    "canboat/analyzer/tests/mxpgn.in",
    "canboat/analyzer/tests/seasmart.in",
    "canboat/analyzer/tests/ubsan-latlon.in",
    "canboat/analyzer/tests/ubsan-repeat.in",
    "canboat/samples/NKpayloadsW2K-1.txt",
    "canboat/samples/actisense-523.rx.ebl",
    "canboat/samples/actisense-523.tx.ebl",
    "canboat/samples/actisense-ngt1-fw2690.txt",
    "canboat/samples/actisense1.ebl",
    "canboat/samples/ebl-65005.in",
    "canboat/samples/ebl.in",
    "canboat/samples/gen-all.awk",
    "canboat/samples/merrimac-ydwg-2020.txt",
    "canboat/samples/miniplex-3wi-n2k-mxpgn.txt",
    "canboat/samples/miniplex-3wi-n2k-nmea0183.txt",
    "canboat/samples/pgn1.ebl",
    "canboat/samples/pgn127504.ebl",
    "canboat/samples/pgn129538.ebl",
    "canboat/samples/pgn129551.ebl",
    "canboat/samples/quick-pcs-windlass-chain-up-down.candump",
    "canboat/samples/ydnu-02-raymarine-ev1.dle",
    "go-nmea-client/actisense/testdata/actisense-ngt1-my-debug-20215131-1636.txt",
    "go-nmea-client/actisense/testdata/actisense-serial-ng1-cat-usb-2021-05-14-1005.bin",
    "go-nmea-client/actisense/testdata/actisense_n2kactisense.bin",
    "go-nmea-client/actisense/testdata/actisense_rawactisense_20221028_10s.txt",
    "go-nmea-client/actisense/testdata/actisense_w2k1_bst95.ebl",
    "go-nmea-client/socketcan/testdata/candump-req59904_126996-canboat-analyzed.log",
    "open-ships-n2k/testdata/README.md",
];

/// By source: files read, messages, of a catalogued PGN, read by a typed decoder, values for the store.
type Expected = [(&'static str, [u64; 5])];

fn check(found: &Found, expected: &Expected, refused: u64) {
    assert_eq!(
        found.outside,
        BTreeMap::new(),
        "values outside their contract"
    );
    let tallies: Vec<(&str, [u64; 5])> = found
        .tallies
        .iter()
        .map(|(source, t)| {
            let counts = [t.files_read, t.messages, t.catalogued, t.typed, t.entries];
            (source.as_str(), counts)
        })
        .collect();
    assert_eq!(
        tallies, expected,
        "a change here says a recording is now read differently: check it, then update the counts"
    );
    let unread: Vec<&str> = found.unread.iter().map(String::as_str).collect();
    assert_eq!(unread, UNREAD);
    // All but two are iKonvert lines cut short or run into the next one in the recording; the two
    // Yacht Devices lines have more than the eight bytes of a CAN frame.
    assert_eq!(found.refused, refused);
}

const QUICK: [(&str, [u64; 5]); 5] = [
    ("canboat", [221, 88_731, 85_887, 84_369, 102_576]),
    ("go-nmea-client", [18, 3_430, 3_419, 3_419, 4_555]),
    ("open-ships-n2k", [2, 981, 981, 981, 1_398]),
    ("openskipper", [3, 4_187, 4_180, 4_180, 5_106]),
    ("signalk-server", [1, 2_000, 1_445, 1_445, 1_793]),
];

const EVERY: [(&str, [u64; 5]); 5] = [
    ("canboat", [221, 2_191_477, 2_125_485, 2_040_411, 2_636_200]),
    ("go-nmea-client", [18, 5_250, 5_226, 5_226, 6_937]),
    ("open-ships-n2k", [2, 981, 981, 981, 1_398]),
    ("openskipper", [3, 316_583, 316_417, 316_417, 367_567]),
    ("signalk-server", [1, 21_595, 15_728, 15_728, 20_393]),
];

#[test]
fn the_start_of_every_recording_is_read() {
    let found = run(2_000);
    check(&found, &QUICK, 5);
    check_updates(&found);
}

#[test]
#[ignore = "reads more than two million messages; the nightly workflow runs it in release"]
fn every_line_of_every_recording_is_read() {
    check(&run(usize::MAX), &EVERY, 17);
}

/// SPEC-0084: the side of a cross track error, checked against where the boat was. In a long
/// recording under way, the position (129025), the leg being steered (129284: the destination and
/// the bearing of the track to it) and the error (129283) are on the bus together, so the side of the
/// track follows from geometry. Recordings of the OpenSkipper project, http://www.openskipper.com.
#[test]
fn a_positive_cross_track_error_is_right_of_the_track() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../third-party-data/nmea2000/openskipper/Kees NMEA2000 Sample.log");
    let bytes = std::fs::read(path).expect("a readable file");
    let (messages, _) = messages(&String::from_utf8_lossy(&bytes));

    let (mut boat, mut leg) = (None, None);
    let (mut agree, mut disagree) = (0, 0);
    for message in messages {
        match typed(message.pgn, &message.data) {
            Some(Typed::PositionRapid(p)) => boat = p.position.or(boat),
            Some(Typed::NavigationData(n)) => {
                leg = n.destination.zip(n.bearing_origin_to_destination);
            }
            Some(Typed::CrossTrackError(e)) => {
                let (Some(boat), Some((destination, track)), Some(error)) = (boat, leg, e.xte)
                else {
                    continue;
                };
                // Metres north and east of the destination: flat is close enough for a side.
                let north = (boat.latitude_degrees() - destination.latitude_degrees()) * 111_195.0;
                let east = (boat.longitude_degrees() - destination.longitude_degrees())
                    * 111_195.0
                    * destination.latitude_degrees().to_radians().cos();
                let right = east * track.radians().cos() - north * track.radians().sin();
                // Where the two sizes agree they are about the same track, and far enough from
                // it for the side to be certain.
                let ratio = (error / right).abs();
                if right.abs() > 10.0 && error.abs() > 10.0 && (0.7..1.4).contains(&ratio) {
                    if (error > 0.0) == (right > 0.0) {
                        agree += 1;
                    } else {
                        disagree += 1;
                    }
                }
            }
            _ => {}
        }
    }
    assert!(agree > 1_000, "{agree}");
    assert_eq!(disagree, 0);
}

/// SPEC-0192, criterion 1: canboat's transport protocol samples. Its large one is 1779 bytes in 255
/// frames, and it gives beside it the message those frames join to.
#[test]
fn the_transport_protocol_samples_are_joined() {
    let read = |name: &str| {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../third-party-data/nmea2000/canboat/analyzer/tests")
            .join(name);
        std::fs::read_to_string(path).expect("a readable file")
    };
    let frames = read("iso-tp-large-payload-test.in");
    let joined = assembled(frames.lines().filter_map(plain).filter_map(|message| {
        let id = CanId::from_parts(
            message.priority,
            message.pgn,
            message.source,
            message.destination,
        )?;
        Frame::new(id, &message.data)
    }));
    let whole = read("iso-tp-preassembled-test.in");
    let whole = whole.lines().find_map(plain).expect("a message");
    let [message] = joined.as_slice() else {
        panic!("{} messages", joined.len());
    };
    assert_eq!((message.pgn, message.source), (whole.pgn, whole.source));
    assert_eq!(message.data, whole.data);
    assert_eq!(message.data.len(), 1779);
}
