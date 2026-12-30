//! The variation at the boat, from a model of the Earth's magnetic field (SPEC-0148).

use std::borrow::Cow;

use engine_api::{Details, Identity, Key, Monotonic, Origin, Priority, Quality, Subject, Value};
use geodesy::Distance;
use geodesy::magnetic::{Date, Models};

use crate::alerts::{Alerts, Raise};
use crate::store::Store;
use crate::wind::Output;

/// The source of the computed variation.
pub const SOURCE: &str = "derived:magnetic-model";
/// The kind of the caution that the model is past its years.
pub const OUT_OF_DATE: &str = "magnetic.model-out-of-date";
/// The kind of the caution that a compass cannot be relied on here.
pub const UNRELIABLE: &str = "magnetic.compass-unreliable";
/// Their producer.
pub const ORIGIN: Origin = Origin::Engine(Cow::Borrowed("magnetic"));

/// Computes the variation at the own position, as one more source of its path.
#[derive(Debug, Default)]
pub struct MagneticVariation {
    models: Models,
    output: Output,
}

impl MagneticVariation {
    /// The models in force.
    pub fn set_models(&mut self, models: Models) {
        self.models = models;
    }

    /// Computes what is due at `now`, for `date`, the engine's (SPEC-0153). With none, the date is
    /// the one a receiver sends.
    pub fn update(
        &mut self,
        store: &mut Store,
        alerts: &mut Alerts,
        now: Monotonic,
        date: Option<Date>,
    ) {
        let found = self.compute(store, now, date);
        let marks = [
            (OUT_OF_DATE, found.is_some_and(|(_, v)| v.out_of_date)),
            (UNRELIABLE, found.is_some_and(|(_, v)| v.compass_unreliable)),
        ];
        for (kind, raised) in marks {
            let identity = Identity {
                kind: kind.into(),
                subject: Subject::OwnVessel,
                origin: ORIGIN,
            };
            // With no position or date, a restored caution cannot be judged.
            if found.is_none() && alerts.restored(&identity) {
                continue;
            }
            if raised {
                let raise = Raise {
                    identity,
                    priority: Priority::Caution,
                    details: Details::default(),
                };
                alerts.raise(raise, now);
            } else {
                alerts.end(&identity, now);
            }
        }
        let computed = found.map(|(stamp, v)| (stamp, vec![v.variation.radians()]));
        self.output
            .report(store, SOURCE, &["navigation.magneticVariation"], computed);
    }

    /// The variation at the position that the store has selected, with the time of that position.
    fn compute(
        &self,
        store: &Store,
        now: Monotonic,
        date: Option<Date>,
    ) -> Option<(Monotonic, geodesy::magnetic::Variation)> {
        let read = |path| {
            store
                .current(&Key::own(path).ok()?, now)
                .filter(|reading| reading.quality == Quality::Good)
        };
        let position = read("navigation.position")?;
        let Value::Position(place) = position.value else {
            return None;
        };
        let sent = read("navigation.datetime").and_then(|reading| match reading.value {
            Value::Time(millis) => Some(Date::from_unix_seconds(millis.div_euclid(1000))),
            _ => None,
        });
        let date = date.or(sent)?;
        let found = self
            .models
            .on(date)?
            .variation(place, Distance::ZERO, date)
            .ok()?;
        Some((position.received, found))
    }
}

#[cfg(test)]
mod tests;
