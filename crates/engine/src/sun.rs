//! The light of the sun at a place (SPEC-0304).

use std::path::{Path, PathBuf};

use engine_api::{
    Daylight, LightArea, NightBegins, Position, SunError, SunEvent, SunEventKind, SunEvents,
    SunTimes, When,
};
use geodesy::Angle;
use geodesy::sun::{below, crossings, elevation};

/// The longest span one request asks for, as for tide events (SPEC-0300).
const LONGEST: i64 = 366 * 86_400_000;

/// A height of the sun at which the light changes.
struct Level {
    /// The height, as the night of a route names it (SPEC-0197).
    below: NightBegins,
    /// How light it is from this height up to the next.
    above: Daylight,
    rising: SunEventKind,
    setting: SunEventKind,
}

/// The highest first.
const LEVELS: [Level; 4] = [
    Level {
        below: NightBegins::Sunset,
        above: Daylight::Day,
        rising: SunEventKind::Sunrise,
        setting: SunEventKind::Sunset,
    },
    Level {
        below: NightBegins::CivilTwilight,
        above: Daylight::CivilTwilight,
        rising: SunEventKind::CivilDawn,
        setting: SunEventKind::CivilDusk,
    },
    Level {
        below: NightBegins::NauticalTwilight,
        above: Daylight::NauticalTwilight,
        rising: SunEventKind::NauticalDawn,
        setting: SunEventKind::NauticalDusk,
    },
    Level {
        below: NightBegins::AstronomicalTwilight,
        above: Daylight::AstronomicalTwilight,
        rising: SunEventKind::AstronomicalDawn,
        setting: SunEventKind::AstronomicalDusk,
    },
];

#[derive(Debug)]
pub(crate) struct Sun {
    data: PathBuf,
}

impl Sun {
    pub(crate) fn new(data: &Path) -> Self {
        Self {
            data: data.to_owned(),
        }
    }
}

impl SunTimes for Sun {
    fn sun_events(
        &self,
        position: Position,
        from: &When,
        to: &When,
    ) -> Result<SunEvents, SunError> {
        let resolve = crate::local_time::resolver(&self.data);
        let from = resolve("from", from.clone()).map_err(SunError::Time)?;
        let to = resolve("to", to.clone()).map_err(SunError::Time)?;
        if !to
            .checked_sub(from)
            .is_some_and(|span| (0..=LONGEST).contains(&span))
        {
            return Err(SunError::BadRequest(
                "a span goes forwards and is 366 days at most".to_owned(),
            ));
        }
        let now = elevation(position, from).degrees();
        let at_start = LEVELS
            .iter()
            .find(|level| now >= level.below.sun_elevation_degrees())
            .map_or(Daylight::Night, |level| level.above);
        let mut events: Vec<SunEvent> = LEVELS
            .iter()
            .flat_map(|level| {
                let degrees = level.below.sun_elevation_degrees();
                let height = Angle::from_radians(degrees.to_radians());
                crossings(position, from, to, height)
                    .into_iter()
                    .map(|crossing| SunEvent {
                        time: crossing.millis,
                        kind: if crossing.rising {
                            level.rising
                        } else {
                            level.setting
                        },
                    })
            })
            .collect();
        events.sort_by_key(|event| event.time);
        Ok(SunEvents { at_start, events })
    }

    fn light_areas(&self, when: &When) -> Result<Vec<LightArea>, SunError> {
        let resolve = crate::local_time::resolver(&self.data);
        let at = resolve("when", when.clone()).map_err(SunError::Time)?;
        // Each level is the edge of the darkness inside it: the light below the one above.
        let inside = [
            Daylight::CivilTwilight,
            Daylight::NauticalTwilight,
            Daylight::AstronomicalTwilight,
            Daylight::Night,
        ];
        Ok(LEVELS
            .iter()
            .zip(inside)
            .map(|(level, inside)| {
                let degrees = level.below.sun_elevation_degrees();
                let dark = below(at, Angle::from_radians(degrees.to_radians()));
                LightArea {
                    inside,
                    rings: dark.rings,
                    dusk: dark.dusk,
                    dawn: dark.dawn,
                }
            })
            .collect())
    }
}
