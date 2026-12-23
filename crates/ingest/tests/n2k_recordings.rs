//! The NMEA 2000 decoders over public recordings, committed in `third-party-data/nmea2000/` (see its
//! README). Every file is either read, or listed here as being in a form that is not read yet.
//!
//! Yacht Devices RAW, Actisense N2K ASCII and iKonvert lines go through the product's parsers. The
//! `candump` and canboat "plain" forms have no product reader (#306), so this test converts them.
//!
//! The normal test run reads the start of each file, which keeps it quick (it also runs once for each
//! mutant of the mutation tests). The nightly workflow reads every line:
//! `cargo test --release -p ingest --test n2k_recordings -- --ignored`.

#![allow(clippy::expect_used, clippy::panic)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use ingest::mapping::Origin;
use ingest::mapping::n2k::Mapper;
use ingest::n2k::fast::{FastPacketAssembler, Limits, Reassembled};
use ingest::n2k::gateway::parse_actisense_ascii;
use ingest::n2k::pgn::{decode, is_fast};
use ingest::n2k::stream::{GatewayFormat, GatewayReader};
use ingest::n2k::typed::typed;
use ingest::n2k::{CanId, Frame, Message};
use navcore::store::Monotonic;

/// A line in one of the forms that the product does not read.
enum Converted {
    Frame(Frame),
    /// canboat "plain": a PGN and its data, which is one frame or a whole message.
    Plain(Message),
}

fn hex(text: &str) -> Option<u8> {
    u8::from_str_radix(text, 16).ok()
}

/// `(time) can0 09F8027F#00FC`, or `can0 09F8027F [8] 00 FC` with an optional time before it.
fn candump(line: &str) -> Option<Converted> {
    let mut tokens: Vec<&str> = line.split_whitespace().collect();
    let frame = |id: &str, data: &[u8]| {
        let id = (id.len() == 8).then(|| u32::from_str_radix(id, 16).ok())??;
        Frame::new(CanId::new(id)?, data).map(Converted::Frame)
    };
    if let Some((id, data)) = tokens.last().and_then(|last| last.split_once('#')) {
        let data: Option<Vec<u8>> = (0..data.len())
            .step_by(2)
            .map(|at| hex(data.get(at..at + 2)?))
            .collect();
        return frame(id, &data?);
    }
    let length = tokens
        .iter()
        .position(|token| token.len() == 3 && token.starts_with('[') && token.ends_with(']'))?;
    let data = tokens.split_off(length + 1);
    let data: Option<Vec<u8>> = data.iter().map(|byte| hex(byte)).collect();
    frame(tokens.get(length.checked_sub(1)?)?, &data?)
}

/// `time,priority,pgn,source,destination,length,b0,b1,...`
fn plain(line: &str) -> Option<Converted> {
    let mut fields = line.trim_end().split(',');
    let _time = fields.next()?;
    let priority: u8 = fields.next()?.parse().ok()?;
    let pgn: u32 = fields.next()?.parse().ok()?;
    let source: u8 = fields.next()?.parse().ok()?;
    let destination: u8 = fields.next()?.parse().ok()?;
    let length: usize = fields.next()?.parse().ok()?;
    let data: Vec<u8> = fields.map(hex).collect::<Option<_>>()?;
    (data.len() == length && !data.is_empty()).then(|| {
        Converted::Plain(Message {
            pgn,
            priority,
            source,
            destination: (destination != 255).then_some(destination),
            time: None,
            data,
        })
    })
}

fn gateway_format(line: &str) -> Option<GatewayFormat> {
    let bytes = line.as_bytes();
    if line.starts_with("!PDGY,") {
        Some(GatewayFormat::Ikonvert)
    } else if parse_actisense_ascii(line).is_ok() {
        Some(GatewayFormat::ActisenseAscii)
    } else if bytes.get(2) == Some(&b':') && matches!(bytes.get(12..15), Some(b" R " | b" T ")) {
        Some(GatewayFormat::YachtDevicesRaw)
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
            || matches!(plain(line), Some(Converted::Plain(message))
                if is_fast(message.pgn) && message.data.len() != 8)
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
        if let Some(format) = gateway_format(line) {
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
        } else if let Some(converted) = candump(line).or_else(|| plain(line)) {
            match converted {
                Converted::Frame(frame) => assemble(frame, &mut found),
                Converted::Plain(message) => {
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
        let (messages, refused) = messages(&String::from_utf8_lossy(&bytes[..end]));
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
        }
    }
    found
}

/// Files in a form that nothing here reads.
/// Actisense binary logs (#82), captures and tables of other tools, other sentences that wrap NMEA 2000
/// (#82), and analysed output and other tools' tables (#308).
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
    "canboat/samples/can0-1.pcap",
    "canboat/samples/can0-2.pcap",
    "canboat/samples/can0-3.pcap",
    "canboat/samples/candumpSample1.txt",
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
    "canboat/samples/sample3_GPSMAP4008_NMEA2000_6_21_2015_16_7_59.csv",
    "canboat/samples/sample3_GPSMAP820_NMEA2000_6_21_2015_16_11_8.n2klog.csv",
    "canboat/samples/sample3_PCAN-View.trc",
    "canboat/samples/ydnu-02-raymarine-ev1.dle",
    "go-nmea-client/actisense/testdata/actisense-ngt1-my-debug-20215131-1636.txt",
    "go-nmea-client/actisense/testdata/actisense-serial-ng1-cat-usb-2021-05-14-1005.bin",
    "go-nmea-client/actisense/testdata/actisense_n2kactisense.bin",
    "go-nmea-client/actisense/testdata/actisense_rawactisense_20221028_10s.txt",
    "go-nmea-client/actisense/testdata/actisense_w2k1_bst95.ebl",
    "go-nmea-client/socketcan/testdata/candump-req59904_126996-canboat-analyzed.log",
    "open-ships-n2k/testdata/README.md",
    "openskipper/Nov_08_2009WEATHERSTATION_2000.LOG",
];

/// By source: files read, messages, of a catalogued PGN, read by a typed decoder, values for the store.
type Expected = [(&'static str, [u64; 5])];

fn check(found: &Found, expected: &Expected, refused: u64) {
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
    ("canboat", [214, 80_217, 73_184, 54_801, 69_947]),
    ("go-nmea-client", [18, 3_430, 3_418, 2_998, 4_109]),
    ("open-ships-n2k", [2, 981, 975, 967, 1_212]),
    ("openskipper", [2, 2_192, 2_182, 2_148, 2_408]),
    ("signalk-server", [1, 2_000, 1_439, 1_439, 1_330]),
];

const EVERY: [(&str, [u64; 5]); 5] = [
    ("canboat", [214, 2_106_106, 1_936_407, 1_553_537, 1_796_961]),
    ("go-nmea-client", [18, 5_250, 5_224, 4_543, 6_253]),
    ("open-ships-n2k", [2, 981, 975, 967, 1_212]),
    ("openskipper", [2, 276_505, 276_387, 275_978, 301_792]),
    ("signalk-server", [1, 21_595, 15_668, 15_668, 13_796]),
];

#[test]
fn the_start_of_every_recording_is_read() {
    check(&run(2_000), &QUICK, 5);
}

#[test]
#[ignore = "reads more than two million messages; the nightly workflow runs it in release"]
fn every_line_of_every_recording_is_read() {
    check(&run(usize::MAX), &EVERY, 17);
}
