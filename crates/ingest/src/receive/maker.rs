//! What one sentence of a maker says about the values of another (SPEC-0183). Pure.

use std::time::Duration;

use navcore::store::Report;

use crate::mapping::Entry;
use crate::nmea0183::parse::{Psxn20, Sentence};

/// How long a quality said by a PSXN `20` covers the values that follow.
const QUALITY_FOR: Duration = Duration::from_secs(5);
/// The quality code of values that are not to be used.
const INVALID: u8 = 2;

/// The last PSXN `20` heard.
#[derive(Debug, Default)]
pub(super) struct Quality(Option<(Duration, Psxn20)>);

impl Quality {
    /// Notes a quality that is said.
    pub(super) fn hear(&mut self, at: Duration, sentence: &Sentence) {
        if let Sentence::Psxn20(said) = sentence {
            self.0 = Some((at, said.clone()));
        }
    }

    /// Voids the values of a `23` that the last quality says are not to be used.
    pub(super) fn apply(
        &self,
        at: Duration,
        sentence: &Sentence,
        mut entries: Vec<Entry>,
    ) -> Vec<Entry> {
        let (Sentence::Psxn23(_), Some((heard, said))) = (sentence, &self.0) else {
            return entries;
        };
        if at.saturating_sub(*heard) > QUALITY_FOR {
            return entries;
        }
        for entry in &mut entries {
            let code = match entry.key.path.as_str() {
                "navigation.headingTrue" => said.heading_quality,
                "environment.heave" => said.height_quality,
                _ => said.attitude_quality,
            };
            if code == Some(INVALID) {
                entry.report = Report::NoValidData;
            }
        }
        entries
    }
}
