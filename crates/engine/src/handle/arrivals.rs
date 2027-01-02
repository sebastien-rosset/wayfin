//! Arrival estimates of a running engine (SPEC-0173). The engine's thread takes what the estimate is
//! made from; the zones are looked up on the caller's.

use engine_api::{
    ArrivalTimes, Arrivals, ArrivalsRefused, CourseRefused, Engine, Id, LocalTimes, MOST_TIMES,
    Monotonic, Pace, Path, PlaceAtTime, Position, Positions, Route, RoutePoint, Saved, TimeRefused,
    Value, When, Whereabouts, Zone,
};
use navcore::arrivals::{average, estimate, in_order, places, usable};

use super::{Ask, Handle, Running};

/// The way ahead of the active course, as the engine has it.
pub(super) struct CourseWay {
    ahead: Vec<RoutePoint>,
    found: Arrivals,
    from: Option<Position>,
}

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
        departure: Option<&When>,
        speed: f64,
    ) -> Result<Arrivals, ArrivalsRefused> {
        if !usable(speed) {
            return Err(ArrivalsRefused::Speed);
        }
        let (start, points) = self.saved_points(route, reversed, departure)?;
        let pace = Pace::Given(speed);
        Ok(self.with_local_times(Arrivals {
            pace,
            points: estimate(&points, Some(0.0), pace, start),
        }))
    }

    fn course_positions(
        &self,
        times: &[When],
        speed: Option<f64>,
    ) -> Result<Positions, ArrivalsRefused> {
        if speed.is_some_and(|speed| !usable(speed)) {
            return Err(ArrivalsRefused::Speed);
        }
        let (start, times) = self.instants(times, None)?;
        let way = self
            .question(|reply| Ask::CourseWay(speed, start, reply))
            .unwrap_or(Err(ArrivalsRefused::EngineStopped))?;
        // Worked out here, on the caller's thread: the engine's only copies what it knows.
        let places = match way.from {
            Some(from) => places(&way.ahead, from, &way.found.points, start, &times),
            None => times
                .iter()
                .map(|&time| PlaceAtTime {
                    time,
                    whereabouts: Whereabouts::Unknown,
                })
                .collect(),
        };
        Ok(Positions {
            pace: way.found.pace,
            places,
        })
    }

    fn route_positions(
        &self,
        route: &Id,
        reversed: bool,
        departure: Option<&When>,
        speed: f64,
        times: &[When],
    ) -> Result<Positions, ArrivalsRefused> {
        if !usable(speed) {
            return Err(ArrivalsRefused::Speed);
        }
        let (start, times) = self.instants(times, departure)?;
        let points = self.points_of(route, reversed)?;
        let pace = Pace::Given(speed);
        let arrivals = estimate(&points, Some(0.0), pace, start);
        let places = points.first().map_or_else(Vec::new, |first| {
            places(&points, first.position, &arrivals, start, &times)
        });
        Ok(Positions { pace, places })
    }
}

impl Handle {
    /// The start and the points of a saved route, for a question about it.
    fn saved_points(
        &self,
        route: &Id,
        reversed: bool,
        departure: Option<&When>,
    ) -> Result<(Option<i64>, Vec<RoutePoint>), ArrivalsRefused> {
        let start = match departure {
            Some(when) => Some(self.instant(when).map_err(|why| {
                ArrivalsRefused::Time(TimeRefused {
                    what: "departure".to_owned(),
                    why,
                })
            })?),
            None => Engine::read(self).date().millis,
        };
        Ok((start, self.points_of(route, reversed)?))
    }

    /// The points of a saved route, in the order they are sailed.
    fn points_of(&self, route: &Id, reversed: bool) -> Result<Vec<RoutePoint>, ArrivalsRefused> {
        let saved = self
            .question(|reply| Ask::Route(route.clone(), reply))
            .unwrap_or(Err(ArrivalsRefused::EngineStopped))?;
        Ok(in_order(&saved.data, reversed))
    }
}

impl Handle {
    /// The start, which is `departure` or now, and the instants of the times asked about. Every
    /// "now" among them is the same instant.
    fn instants(
        &self,
        times: &[When],
        departure: Option<&When>,
    ) -> Result<(Option<i64>, Vec<i64>), ArrivalsRefused> {
        if times.len() > MOST_TIMES {
            return Err(ArrivalsRefused::TooMany);
        }
        let file = self.zones.file();
        let asking = self.asking(&file);
        let start = match departure {
            Some(when) => Some(asking.instant(&file, when).map_err(|why| {
                ArrivalsRefused::Time(TimeRefused {
                    what: "departure".to_owned(),
                    why,
                })
            })?),
            None => asking.instant(&file, &When::Now).ok(),
        };
        let instants = times
            .iter()
            .map(|when| {
                asking.instant(&file, when).map_err(|why| {
                    ArrivalsRefused::Time(TimeRefused {
                        what: "times".to_owned(),
                        why,
                    })
                })
            })
            .collect::<Result<_, _>>()?;
        Ok((start, instants))
    }

    fn with_local_times(&self, mut found: Arrivals) -> Arrivals {
        for point in &mut found.points {
            point.local = point
                .at
                .and_then(|at| self.time_in(&Zone::At(point.position), &When::Utc(at)).ok());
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
        self.course_arrivals_from(speed, None)
    }

    /// The arrivals of a boat that is where it is at `start`, which is now when not given.
    fn course_arrivals_from(
        &mut self,
        speed: Option<f64>,
        start: Option<i64>,
    ) -> Result<Arrivals, ArrivalsRefused> {
        let (saved, active) = self.inputs.course();
        let (saved, active) = saved.zip(active).ok_or(ArrivalsRefused::NoCourse)?;
        let now = self.inputs.now();
        let pace = match speed {
            Some(speed) => Pace::Given(speed),
            None => Pace::UnderWay {
                closing: active.values.and_then(|values| values.closing_speed),
                average: self.average_speed(now),
            },
        };
        let ahead = saved.points.get(saved.index..).unwrap_or_default();
        let first = active.values.map(|values| values.distance);
        let start = start.or_else(|| self.inputs.pipeline().date(now).millis);
        // A course that has arrived has nothing left to estimate, at any speed.
        let used = if saved.arrived {
            Pace::UnderWay {
                closing: None,
                average: None,
            }
        } else {
            pace
        };
        Ok(Arrivals {
            pace,
            points: estimate(ahead, first, used, start),
        })
    }

    /// What says where the boat will be on the active course, as it is at `start`.
    pub(super) fn course_way(
        &mut self,
        speed: Option<f64>,
        start: Option<i64>,
    ) -> Result<CourseWay, ArrivalsRefused> {
        let found = self.course_arrivals_from(speed, start)?;
        let (saved, _) = self.inputs.course();
        let saved = saved.ok_or(ArrivalsRefused::NoCourse)?;
        Ok(CourseWay {
            ahead: saved.points.get(saved.index..).unwrap_or_default().to_vec(),
            found,
            from: self.inputs.fresh_position(),
        })
    }

    /// The average of the own speed over ground that was recorded lately.
    fn average_speed(&self, now: Monotonic) -> Option<f64> {
        let path = Path::new("navigation.speedOverGround").ok()?;
        let history = self.inputs.pipeline().history();
        // Only what `average` looks at is copied out of the history.
        let from = Monotonic::from_nanos(now.as_nanos().saturating_sub(10 * 60 * 1_000_000_000));
        let samples = history.values(&path, from, now);
        let speeds = samples.into_iter().filter_map(|sample| match sample.value {
            Value::Number(speed) => Some((sample.at, speed)),
            _ => None,
        });
        average(speeds, now)
    }
}
