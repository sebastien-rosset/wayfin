//! Arrival estimates of a running engine (SPEC-0173). The engine's thread takes what the estimate is
//! made from; the zones are looked up on the caller's.

use std::time::Duration;

use engine_api::{
    ArrivalTimes, Arrivals, ArrivalsRefused, CourseRefused, Engine, Id, LocalTimes, Monotonic,
    Pace, Path, Route, Saved, Value,
};
use navcore::arrivals::{average, estimate, in_order, usable};

use super::{Ask, Handle, Running};

/// How far back the average speed over ground goes.
const AVERAGED: Duration = Duration::from_secs(600);

impl ArrivalTimes for Handle {
    fn course_arrivals(&self, speed: Option<f64>) -> Result<Arrivals, ArrivalsRefused> {
        if speed.is_some_and(|speed| !usable(speed)) {
            return Err(ArrivalsRefused::Speed);
        }
        let found = self
            .question(|reply| Ask::CourseArrivals(speed, reply))
            .unwrap_or(Err(ArrivalsRefused::EngineStopped))?;
        Ok(self.with_local_times(found))
    }

    fn route_arrivals(
        &self,
        route: &Id,
        reversed: bool,
        departure: Option<i64>,
        speed: f64,
    ) -> Result<Arrivals, ArrivalsRefused> {
        if !usable(speed) {
            return Err(ArrivalsRefused::Speed);
        }
        let saved = self
            .question(|reply| Ask::Route(route.clone(), reply))
            .unwrap_or(Err(ArrivalsRefused::EngineStopped))?;
        let points = in_order(&saved.data, reversed);
        let start = departure.or_else(|| Engine::read(self).date().millis);
        let pace = Pace::Given(speed);
        Ok(self.with_local_times(Arrivals {
            pace,
            points: estimate(&points, Some(0.0), pace, start),
        }))
    }
}

impl Handle {
    fn with_local_times(&self, mut found: Arrivals) -> Arrivals {
        for point in &mut found.points {
            point.local = point
                .at
                .and_then(|at| self.local_time(point.position, at).ok());
        }
        found
    }
}

impl Running {
    pub(super) fn saved_route(&mut self, id: &Id) -> Result<Saved<Route>, ArrivalsRefused> {
        self.keeper.route(id).map_err(|why| match why {
            CourseRefused::NotSaved(why) => ArrivalsRefused::Library(why),
            _ => ArrivalsRefused::UnknownRoute,
        })
    }

    pub(super) fn course_arrivals(
        &mut self,
        speed: Option<f64>,
    ) -> Result<Arrivals, ArrivalsRefused> {
        let (saved, active) = self.inputs.course();
        let (saved, active) = saved.zip(active).ok_or(ArrivalsRefused::NoCourse)?;
        let now = self.inputs.now();
        // A course that has arrived has nothing left to estimate, at any speed.
        let pace = match speed {
            _ if saved.arrived => Pace::UnderWay {
                closing: None,
                average: None,
            },
            Some(speed) => Pace::Given(speed),
            None => Pace::UnderWay {
                closing: active.values.and_then(|values| values.closing_speed),
                average: self.average_speed(now),
            },
        };
        let ahead = saved.points.get(saved.index..).unwrap_or_default();
        let first = active.values.map(|values| values.distance);
        let start = self.inputs.pipeline().date(now).millis;
        Ok(Arrivals {
            pace,
            points: estimate(ahead, first, pace, start),
        })
    }

    /// The average of the own speed over ground that was recorded lately.
    fn average_speed(&self, now: Monotonic) -> Option<f64> {
        let path = Path::new("navigation.speedOverGround").ok()?;
        let since = now.since(Monotonic::from_nanos(0)).saturating_sub(AVERAGED);
        let from = Monotonic::from_nanos(0).plus(since);
        let samples = self.inputs.pipeline().history().values(&path, from, now);
        average(samples.into_iter().filter_map(|sample| match sample.value {
            Value::Number(speed) => Some(speed),
            _ => None,
        }))
    }
}
