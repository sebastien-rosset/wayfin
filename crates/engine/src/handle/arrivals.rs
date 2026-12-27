//! Arrival estimates of a running engine (SPEC-0173).

use engine_api::{ArrivalTimes, Arrivals, ArrivalsRefused, Id};

use super::Handle;

impl ArrivalTimes for Handle {
    fn course_arrivals(&self, speed: Option<f64>) -> Result<Arrivals, ArrivalsRefused> {
        let _ = speed;
        Err(ArrivalsRefused::EngineStopped)
    }

    fn route_arrivals(
        &self,
        route: &Id,
        reversed: bool,
        departure: Option<i64>,
        speed: f64,
    ) -> Result<Arrivals, ArrivalsRefused> {
        let _ = (route, reversed, departure, speed);
        Err(ArrivalsRefused::EngineStopped)
    }
}
