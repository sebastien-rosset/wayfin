//! The way from the boat to the place of an alert (SPEC-0114).

use geodesy::{Angle, Position, rhumb_line};

use crate::{AlertId, Freshness, Key, Quality, SourceHealth, Value, View};

/// Where a place is from the boat, on a rhumb line, as a go to steers it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Way {
    /// The place: that of the alert.
    pub to: Position,
    /// The distance to it, in metres.
    pub distance: f64,
    /// The bearing to it, true, 0 up to 360 degrees.
    pub bearing: Angle,
    /// The same, magnetic, when the variation is fresh.
    pub magnetic_bearing: Option<Angle>,
}

impl View {
    /// The way from the boat to the place of an alert, such as a man overboard. `None` when there is
    /// no such alert, it has no place, or the boat has no fresh position.
    #[must_use]
    pub fn way_to(&self, id: AlertId) -> Option<Way> {
        let alert = self.alerts().iter().find(|alert| alert.id == id)?;
        let to = alert.details.position?;
        let Value::Position(from) = self.live("navigation.position")? else {
            return None;
        };
        let found = rhumb_line::inverse(from, to);
        let turn = |radians: f64| Angle::from_radians(radians.rem_euclid(std::f64::consts::TAU));
        let magnetic_bearing = match self.live("navigation.magneticVariation") {
            Some(Value::Number(variation)) => Some(turn(found.course.radians() - variation)),
            _ => None,
        };
        Some(Way {
            to,
            distance: found.distance.metres(),
            bearing: turn(found.course.radians()),
            magnetic_bearing,
        })
    }

    /// The own vessel's value of `path`, only while it may be shown as live.
    fn live(&self, path: &str) -> Option<Value> {
        let key = Key::own(path).ok()?;
        self.sources(&key)
            .into_iter()
            .find(|source| source.selected && source.health == SourceHealth::Good)?
            .reading
            .filter(|reading| {
                reading.freshness == Freshness::Fresh && reading.quality == Quality::Good
            })
            .map(|reading| reading.value)
    }
}
