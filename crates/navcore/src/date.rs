//! Which date the engine uses: the computer's clock, or satellite time where the two differ
//! (SPEC-0153). It has no clock of its own: every time is passed in.

use std::collections::BTreeMap;
use std::time::Duration;

use engine_api::{DateSource, EngineDate, Monotonic};

/// Two reports agree when their times differ by what the monotonic clock measured, within this.
const AGREE: u64 = 2000;
/// The computer's clock is kept while it is this close to satellite time.
pub(crate) const CLOSE: u64 = 2000;
/// How long the source of the date is silent before another may give it.
const SILENT: Duration = Duration::from_secs(10);

/// A satellite time, and when it was said.
#[derive(Debug, Clone, Copy)]
struct Said {
    millis: i64,
    at: Monotonic,
}

impl Said {
    /// What this time has become at `now`.
    fn at(self, now: Monotonic) -> i64 {
        let past = now.since(self.at).as_millis();
        let ahead = self.at.since(now).as_millis();
        let by = |millis| i64::try_from(millis).unwrap_or(i64::MAX);
        self.millis
            .saturating_add(by(past))
            .saturating_sub(by(ahead))
    }
}

/// Keeps the engine's date.
#[derive(Debug, Clone, Default)]
pub struct DateKeeper {
    built: i64,
    /// The last report of each source of each connection.
    last: BTreeMap<(usize, String), Said>,
    /// Which of them gave the accepted time.
    from: Option<(usize, String)>,
    /// The latest accepted time, and whether the computer's clock agreed with it.
    accepted: Option<(Said, bool)>,
    /// A time that can say the receiver has no fix was accepted.
    fix_heard: bool,
}

impl DateKeeper {
    /// Dates before `built`, the time the app was compiled, are impossible. All times of this type
    /// are milliseconds since 1970-01-01 UTC.
    pub fn new(built: i64) -> Self {
        Self {
            built,
            ..Self::default()
        }
    }

    /// Takes the time a satellite receiver on a live connection said at `at`, when the computer's
    /// clock showed `computer`. `zda` marks a time that cannot say that the receiver has no fix.
    pub fn report(
        &mut self,
        connection: usize,
        source: &str,
        zda: bool,
        satellite: i64,
        at: Monotonic,
        computer: Option<i64>,
    ) {
        if satellite < self.built || (zda && self.fix_heard) {
            return;
        }
        let said = Said {
            millis: satellite,
            at,
        };
        let key = (connection, source.to_owned());
        let Some(before) = self.last.get(&key).copied() else {
            self.last.insert(key, said);
            return;
        };
        // The same instant said again, by a duplicate or a stuck receiver.
        if satellite == before.millis {
            return;
        }
        self.last.insert(key.clone(), said);
        if satellite < before.millis || before.at(at).abs_diff(satellite) > AGREE {
            return;
        }
        // The date stays with its source while that is heard, so that two that differ do not
        // take turns. A fix takes over from a ZDA at once.
        let held = self.from.as_ref().is_some_and(|from| {
            *from != key
                && (zda || self.fix_heard)
                && self
                    .last
                    .get(from)
                    .is_some_and(|heard| at.since(heard.at) <= SILENT)
        });
        if held {
            return;
        }
        self.from = Some(key);
        let close = computer.is_some_and(|computer| computer.abs_diff(satellite) <= CLOSE);
        self.accepted = Some((said, close));
        self.fix_heard |= !zda;
    }

    /// Forgets what the sources of a connection last said: its place is free for another.
    pub fn forget(&mut self, connection: usize) {
        self.last.retain(|(of, _), _| *of != connection);
    }

    /// The date at `now`, when the computer's clock shows `computer`.
    pub fn date(&self, now: Monotonic, computer: Option<i64>) -> EngineDate {
        let plausible = computer.filter(|&computer| computer >= self.built);
        let (millis, source) = match self.accepted {
            Some((said, false)) => (Some(said.at(now)), DateSource::Satellites),
            Some((said, true)) => (
                Some(computer.unwrap_or_else(|| said.at(now))),
                DateSource::ComputerChecked,
            ),
            None => match plausible {
                Some(computer) => (Some(computer), DateSource::ComputerUnchecked),
                None => (None, DateSource::Unknown),
            },
        };
        EngineDate {
            millis,
            source,
            computer_ahead: computer
                .zip(millis)
                .map(|(computer, millis)| computer.saturating_sub(millis)),
        }
    }
}

#[cfg(test)]
mod tests;
