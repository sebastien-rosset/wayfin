//! Tests for SPEC-0073.

use engine_api::{Key, Monotonic};
use navcore::store::Report;
use navcore::store::Store;
use proptest::prelude::*;

use super::*;
use crate::mapping::{Origin, entries, store_config};
use crate::nmea0183::checksum;
use crate::nmea0183::parse::parse;

/// The measured paths as the spec lists them, not as the code does.
const MEASURED_PATHS: [&str; 5] = [
    "navigation.position",
    "navigation.speedOverGround",
    "navigation.courseOverGroundTrue",
    "navigation.courseOverGroundMagnetic",
    "navigation.gnss.antennaAltitude",
];

/// Without a mode, as before NMEA 2.3.
const RMC: &str = "GPRMC,123519,A,4807.038,N,01131.000,E,022.4,084.4,230394,003.1,W";
const GLL: &str = "GPGLL,4807.038,N,01131.000,E,123519,A";
const VTG: &str = "GPVTG,054.7,T,034.4,M,005.5,N,010.2,K";

fn gga(talker: &str, quality: &str) -> String {
    format!("{talker}GGA,123519,4807.038,N,01131.000,E,{quality},08,0.9,545.4,M,46.9,M,,")
}

fn sentence(body: &str) -> Sentence {
    let line = format!("${body}*{:02X}", checksum(body));
    parse(&line).unwrap_or_else(|e| panic!("{line}: {e:?}"))
}

struct Connection {
    origin: Origin,
    state: Measuring,
}

impl Connection {
    fn new(name: &str) -> Self {
        let origin = Origin::new(name);
        Self {
            state: Measuring::new(),
            origin,
        }
    }

    fn say(&mut self, seconds: u64, body: &str) -> Vec<Entry> {
        let sentence = sentence(body);
        let entries = entries(&sentence, &self.origin);
        self.state
            .apply(Duration::from_secs(seconds), &sentence, entries)
    }

    /// What the sentence gives when nothing is held against it.
    fn alone(&self, body: &str) -> Vec<Entry> {
        entries(&sentence(body), &self.origin)
    }
}

fn measured(entry: &Entry) -> bool {
    MEASURED_PATHS
        .iter()
        .any(|path| Key::own(path).is_ok_and(|k| k == entry.key))
}

fn withheld(connection: &Connection, body: &str, got: &[Entry]) -> bool {
    let expected: Vec<Entry> = connection
        .alone(body)
        .into_iter()
        .map(|mut entry| {
            if measured(&entry) {
                entry.report = Report::NoValidData;
            }
            entry
        })
        .collect();
    got.starts_with(&expected)
}

#[test]
fn a_receiver_that_is_not_measuring_withholds_its_other_sentences() {
    for quality in ["0", "6", "7", "8"] {
        let mut gps = Connection::new("gps1");
        gps.say(0, &gga("GP", quality));
        for body in [RMC, GLL, VTG] {
            let got = gps.say(1, body);
            assert!(withheld(&gps, body, &got), "{quality} {body}: {got:?}");
        }
    }
}

#[test]
fn what_was_received_just_before_is_taken_back() {
    let mut gps = Connection::new("gps1");
    let mut store = Store::new(store_config(&[gps.origin.clone()]));
    let position = Key::own("navigation.position").unwrap();
    for (seconds, body) in [(0, RMC.to_owned()), (1, gga("GP", "8"))] {
        let at = Monotonic::from_nanos(seconds * 1_000_000_000);
        for entry in gps.say(seconds, &body) {
            store.apply(at, &entry.key, &entry.source, entry.report);
        }
        store.tick(at);
    }
    let snapshot = store.cell().load();
    let now = Monotonic::from_nanos(1_000_000_000);
    assert_eq!(snapshot.get(&position, now), None);
}

#[test]
fn a_gga_that_no_longer_says_so_ends_it() {
    for quality in ["1", "2", "3", "4", "5", "9", ""] {
        let mut gps = Connection::new("gps1");
        gps.say(0, &gga("GP", "8"));
        gps.say(1, &gga("GP", quality));
        assert_eq!(gps.say(2, RMC), gps.alone(RMC), "{quality:?}");
    }
}

#[test]
fn an_unknown_quality_says_nothing_about_other_sentences() {
    for quality in ["3", "9", ""] {
        let mut gps = Connection::new("gps1");
        gps.say(0, &gga("GP", quality));
        assert_eq!(gps.say(1, RMC), gps.alone(RMC), "{quality:?}");
    }
}

#[test]
fn a_talker_is_held_to_its_word_for_30_seconds() {
    let mut gps = Connection::new("gps1");
    gps.say(0, &gga("GP", "0"));
    let got = gps.say(30, RMC);
    assert!(withheld(&gps, RMC, &got));
    assert_eq!(gps.say(31, RMC), gps.alone(RMC));
}

#[test]
fn one_talker_that_is_not_measuring_is_enough_and_a_gga_judges_itself() {
    let mut gps = Connection::new("gps1");
    gps.say(0, &gga("GP", "0"));
    let good = gga("GN", "1");
    assert_eq!(gps.say(1, &good), gps.alone(&good));
    let got = gps.say(2, RMC);
    assert!(withheld(&gps, RMC, &got));
    gps.say(3, &gga("GP", "1"));
    assert_eq!(gps.say(4, RMC), gps.alone(RMC));
}

#[test]
fn the_gga_of_another_talker_is_taken_back_too() {
    let mut gps = Connection::new("gps1");
    gps.say(0, &gga("GN", "1"));
    let got = gps.say(1, &gga("GP", "8"));
    for entry in gps.alone(&gga("GN", "1")).into_iter().filter(measured) {
        assert!(
            got.iter().any(|e| e.key == entry.key
                && e.source == entry.source
                && e.report == Report::NoValidData),
            "{entry:?}"
        );
    }
}

#[test]
fn another_connection_is_not_touched_and_takes_over() {
    let mut first = Connection::new("gps1");
    let mut second = Connection::new("gps2");
    first.say(0, &gga("GP", "8"));
    let got = second.say(0, RMC);
    assert_eq!(got, second.alone(RMC));

    let mut store = Store::new(store_config(&[first.origin.clone(), second.origin.clone()]));
    let at = Monotonic::from_nanos(0);
    for entry in first.say(0, RMC).into_iter().chain(got) {
        store.apply(at, &entry.key, &entry.source, entry.report);
    }
    store.tick(at);
    let position = Key::own("navigation.position").unwrap();
    let selected = store.cell().load().selected(&position).cloned();
    assert_eq!(
        selected.map(|s| s.as_str().to_owned()),
        Some("nmea0183:gps2:GPRMC".to_owned())
    );
}

#[test]
fn what_is_not_measured_is_kept() {
    let mut gps = Connection::new("gps1");
    gps.say(0, &gga("GP", "8"));
    let kept: Vec<Entry> = gps
        .say(1, RMC)
        .into_iter()
        .filter(|e| !measured(e))
        .collect();
    let expected: Vec<Entry> = gps
        .alone(RMC)
        .into_iter()
        .filter(|e| !measured(e))
        .collect();
    assert!(!expected.is_empty());
    assert_eq!(kept, expected);
}

#[test]
fn what_is_remembered_is_bounded() {
    let mut gps = Connection::new("gps1");
    let letters = || (b'A'..=b'Z').map(char::from);
    for talker in letters()
        .flat_map(|a| letters().map(move |b| format!("{a}{b}")))
        .filter(|talker| !talker.starts_with('P'))
        .take(100)
    {
        gps.say(0, &gga(&talker, "8"));
        gps.say(0, &format!("{talker}{}", &RMC[2..]));
    }
    assert_eq!(gps.state.remembered(), (MAX_TALKERS, MAX_SOURCES));
}

proptest! {
    #[test]
    fn any_order_never_panics(
        steps in prop::collection::vec((0u64..100, 0usize..3, "[0-9]?"), 0..80)
    ) {
        let mut gps = Connection::new("gps1");
        for (seconds, kind, quality) in steps {
            match kind {
                0 => gps.say(seconds, &gga("GP", &quality)),
                1 => gps.say(seconds, RMC),
                _ => gps.say(seconds, VTG),
            };
            let (talkers, sources) = gps.state.remembered();
            prop_assert!(talkers <= MAX_TALKERS && sources <= MAX_SOURCES);
        }
    }
}

#[test]
fn the_lines_of_a_connection_are_filtered() {
    let mut lines = crate::receive::Sentences::new(Origin::new("gps1"));
    let mut say = |body: &str| -> Vec<Entry> {
        let line = format!("${body}*{:02X}", checksum(body));
        match lines.receive(Duration::ZERO, line.as_bytes()) {
            Ok(crate::receive::Received::Values(said)) => said
                .into_iter()
                .map(crate::mapping::statement::as_entry)
                .collect(),
            other => panic!("{line}: {other:?}"),
        }
    };
    say(&gga("GP", "8"));
    let got = say(RMC);
    assert!(withheld(&Connection::new("gps1"), RMC, &got), "{got:?}");
}
