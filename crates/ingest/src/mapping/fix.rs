//! What a receiver says about itself in one sentence, held against its others (SPEC-0073).

use std::time::Duration;

use engine_api::{Key, SourceId};
use navcore::store::Report;

use super::Entry;
use crate::nmea0183::parse::{FixQuality, Sentence};

/// The paths that a receiver measures, and that are withheld while it says it does not.
pub const MEASURED: [&str; 5] = [
    "navigation.position",
    "navigation.speedOverGround",
    "navigation.courseOverGroundTrue",
    "navigation.courseOverGroundMagnetic",
    "navigation.gnss.antennaAltitude",
];

/// How long a talker is held to what its last GGA said.
pub const HOLD: Duration = Duration::from_secs(30);

/// The most talkers remembered on a connection.
pub const MAX_TALKERS: usize = 32;

/// The most sources remembered on a connection.
pub const MAX_SOURCES: usize = 64;

/// Whether the receivers on one connection are measuring.
#[derive(Debug, Clone, Default)]
pub struct Measuring {
    /// The talkers whose last GGA said they are not measuring, and when.
    talkers: Vec<(String, Duration)>,
    /// What has given a measured path on the connection, the one heard last at the end.
    sources: Vec<(Key, SourceId)>,
}

impl Measuring {
    /// The state of one connection, on which nothing was said yet.
    pub fn new() -> Self {
        Self {
            talkers: Vec::new(),
            sources: Vec::new(),
        }
    }

    /// The entries of `sentence`, read at `at`, as the store is to be told them: those of its own,
    /// and, when a talker begins not to be measuring, "no valid data" for the sources that have given
    /// a measured path.
    pub fn apply(
        &mut self,
        at: Duration,
        sentence: &Sentence,
        mut entries: Vec<Entry>,
    ) -> Vec<Entry> {
        self.talkers
            .retain(|(_, said)| at.saturating_sub(*said) <= HOLD);
        if let Sentence::Gga(gga) = sentence {
            let talker = gga.talker.as_str();
            let was = self.talkers.iter().position(|(t, _)| t == talker);
            if let Some(index) = was {
                self.talkers.remove(index);
            }
            if says_not_measuring(gga.quality) {
                make_room(&mut self.talkers, MAX_TALKERS);
                self.talkers.push((talker.to_owned(), at));
                if was.is_none() {
                    self.take_back(&mut entries);
                }
            }
        }
        // A GGA judges itself (SPEC-0031), but is taken back like the others when another talker
        // says it is not measuring.
        let withhold = !matches!(sentence, Sentence::Gga(_)) && !self.talkers.is_empty();
        for entry in &mut entries {
            if !is_measured(&entry.key) {
                continue;
            }
            self.remember(&entry.key, &entry.source);
            if withhold {
                entry.report = Report::NoValidData;
            }
        }
        entries
    }

    /// How many talkers and sources are remembered.
    pub fn remembered(&self) -> (usize, usize) {
        (self.talkers.len(), self.sources.len())
    }

    fn remember(&mut self, key: &Key, source: &SourceId) {
        let known = self
            .sources
            .iter()
            .position(|(k, s)| k == key && s == source);
        let pair = match known {
            Some(index) => self.sources.remove(index),
            None => {
                make_room(&mut self.sources, MAX_SOURCES);
                (key.clone(), source.clone())
            }
        };
        self.sources.push(pair);
    }

    /// Adds "no valid data" for what was given before, so that it does not stay on the screen. A
    /// source that the GGA itself speaks for is left to it.
    fn take_back(&self, entries: &mut Vec<Entry>) {
        for (key, source) in &self.sources {
            if entries.iter().any(|e| e.key == *key && e.source == *source) {
                continue;
            }
            entries.push(Entry {
                key: key.clone(),
                source: source.clone(),
                report: Report::NoValidData,
            });
        }
    }
}

/// Drops the oldest until there is room for one more.
fn make_room<T>(list: &mut Vec<T>, most: usize) {
    while list.len() >= most {
        list.remove(0);
    }
}

fn says_not_measuring(quality: Option<FixQuality>) -> bool {
    matches!(
        quality,
        Some(
            FixQuality::NoFix | FixQuality::Estimated | FixQuality::Manual | FixQuality::Simulation
        )
    )
}

fn is_measured(key: &Key) -> bool {
    MEASURED.contains(&key.path.as_str())
}

#[cfg(test)]
mod tests;
