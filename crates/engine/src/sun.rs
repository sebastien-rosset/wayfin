//! The light of the sun at a place (SPEC-0304).

use std::path::{Path, PathBuf};

use engine_api::{
    Daylight, NightBegins, Position, SunError, SunEvent, SunEventKind, SunEvents, SunTimes, When,
};
use geodesy::Angle;
use geodesy::sun::{crossings, elevation};

/// The longest span one request asks for, as for tide events (SPEC-0300).
const LONGEST: i64 = 366 * 86_400_000;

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
        // The heights are those of the night of a route (SPEC-0197).
        let horizon = NightBegins::Sunset.sun_elevation_degrees();
        let civil = NightBegins::CivilTwilight.sun_elevation_degrees();
        let now = elevation(position, from).degrees();
        let at_start = if now >= horizon {
            Daylight::Day
        } else if now >= civil {
            Daylight::Twilight
        } else {
            Daylight::Night
        };
        let passes = |degrees: f64, up, down| {
            let height = Angle::from_radians(degrees.to_radians());
            crossings(position, from, to, height)
                .into_iter()
                .map(move |crossing| SunEvent {
                    time: crossing.millis,
                    kind: if crossing.rising { up } else { down },
                })
        };
        let mut events: Vec<SunEvent> = passes(civil, SunEventKind::Dawn, SunEventKind::Dusk)
            .chain(passes(horizon, SunEventKind::Sunrise, SunEventKind::Sunset))
            .collect();
        events.sort_by_key(|event| event.time);
        Ok(SunEvents { at_start, events })
    }
}
