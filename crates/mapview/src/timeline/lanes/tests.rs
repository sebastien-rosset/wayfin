use engine_api::{
    Amount, Area, CurrentDepth, DatasetId, Daylight, Download, EmailRequest, ForecastError,
    ForecastQuality, ForecastRead, ForecastSample, Measure, ModelRun, Position, PrecipitationType,
    Sampled, Source, SunEvent, SunEventKind, SunEvents, TideError, TideEvent, TideEventKind,
    TideEvents, TideKind, TidePrediction, TideRead, TideStation, WaterProduct, WaterRun, When,
};

use super::{Data, Drawing, LaneFace, LaneKind, Lanes, Station, Times, faces, gutter, place, read};
use crate::timeline::{DAY, HOUR, Timeline};

const KNOT: f64 = 1852.0 / 3600.0;
const NOW: i64 = 1_798_804_800_000; // 2027-01-01 12:00 UTC
const FIRST: i64 = NOW - 8 * HOUR;
const LAST: i64 = NOW + 16 * HOUR;
const WIDTH: f64 = 960.0;

fn times() -> Times {
    Times::new(FIRST, LAST, NOW, WIDTH)
}

fn only(kind: LaneKind) -> Lanes {
    let mut lanes = Lanes::new();
    for other in [
        LaneKind::Wind,
        LaneKind::Waves,
        LaneKind::Current,
        LaneKind::Tide,
        LaneKind::Sky,
    ] {
        let shown = lanes.shown().iter().any(|(k, _)| *k == other);
        if shown != (other == kind) {
            lanes.toggle(other);
        }
    }
    lanes
}

fn face(lanes: &Lanes, data: &Data) -> LaneFace {
    let faces = faces(lanes, data, &times(), NOW, WIDTH, &utc);
    assert_eq!(faces.len(), 1);
    faces[0].clone()
}

fn sample(id: u64, run: i64, measure: Measure, amount: Option<Amount>) -> ForecastSample {
    ForecastSample {
        dataset: DatasetId(id),
        source: Source::Model(ModelRun {
            centre: 7,
            process: 96,
            run,
            member: None,
        }),
        age: NOW - run,
        values: vec![Sampled {
            measure,
            quality: if amount.is_some() {
                ForecastQuality::Interpolated
            } else {
                ForecastQuality::Missing
            },
            amount,
        }],
    }
}

/// One dataset whose amount at a time is `at(time)`; `None` is past its horizon.
fn forecast(measure: Measure, at: impl Fn(i64) -> Option<Amount>) -> Data {
    let forecasts = times()
        .all
        .iter()
        .map(|&time| {
            let mut sample = sample(1, NOW - 6 * HOUR, measure, at(time));
            if at(time).is_none() {
                sample.values[0].quality = ForecastQuality::BeyondHorizon;
            }
            vec![sample]
        })
        .collect();
    Data {
        forecasts,
        ..Data::default()
    }
}

fn wind(knots: f64, from: f64) -> Option<Amount> {
    Some(Amount::Wind {
        speed: knots * KNOT,
        from,
    })
}

fn station(at: impl Fn(i64) -> f64) -> Station {
    Station {
        name: "Seattle".to_owned(),
        distance: 3.2,
        flood: 0.0,
        datum: Some("MLLW".to_owned()),
        attribution: None,
        values: times().all.iter().map(|&time| at(time)).collect(),
        events: Vec::new(),
    }
}

/// SPEC-0313, criterion 1.
#[test]
fn the_lanes_start_as_wind_waves_and_tide_and_each_is_there_once() {
    let mut lanes = Lanes::new();
    let kinds = |lanes: &Lanes| lanes.shown().iter().map(|(k, _)| *k).collect::<Vec<_>>();
    use LaneKind::{Current, Tide, Waves, Wind};
    assert_eq!(kinds(&lanes), [Wind, Waves, Tide]);
    lanes.toggle(Waves);
    lanes.toggle(Current);
    assert_eq!(kinds(&lanes), [Wind, Tide, Current]);
    lanes.toggle(Waves);
    assert_eq!(kinds(&lanes), [Wind, Tide, Current, Waves]);
}

/// SPEC-0313, criterion 2.
#[test]
fn symbols_are_at_round_times_and_not_crowded() {
    let times = times();
    assert!(!times.symbols.is_empty());
    assert!(times.symbols.iter().all(|t| t % HOUR == 0));
    // 70 of 960 pixels of a day are 1.75 hours: every 2 hours.
    assert!(times.symbols.windows(2).all(|w| w[1] - w[0] == 2 * HOUR));
    // Moving the ruler a little does not move the times.
    let moved = Times::new(FIRST + HOUR / 2, LAST + HOUR / 2, NOW, WIDTH);
    assert!(
        moved
            .symbols
            .iter()
            .all(|t| times.symbols.contains(t) || *t > LAST)
    );
    assert!(times.all.windows(2).all(|w| w[0] < w[1]));
    assert!(times.all.contains(&NOW));
    assert!(times.all.len() < 400);
    let year = Times::new(NOW - 120 * DAY, NOW + 245 * DAY, NOW, WIDTH);
    assert!(year.symbols.len() <= 14 && year.all.len() < 400);
    assert!(Times::new(FIRST, LAST, NOW, 0.0).symbols.is_empty());
}

/// SPEC-0313, criterion 3.
#[test]
fn wind_is_barbs_towards_where_it_comes_from() {
    let lanes = only(LaneKind::Wind);
    let east = std::f64::consts::FRAC_PI_2;
    let data = forecast(Measure::Wind, |_| wind(65.0, east));
    let barbs = face(&lanes, &data);
    assert_eq!(barbs.drawing, Drawing::Barbs);
    assert_eq!(barbs.value, "65 kn · E");
    assert_eq!(barbs.numbers.len(), times().symbols.len());
    assert!(barbs.numbers.iter().all(|(_, n)| n == "65"));
    assert!(barbs.fills.contains('Z'), "a flag for 50 knots");
    assert!(barbs.curve.is_empty());
    // A shaft, a long tick and a short one: three lines for each symbol.
    let barbs = face(&lanes, &forecast(Measure::Wind, |_| wind(15.0, east)));
    assert_eq!(barbs.lines.matches('M').count(), 3 * times().symbols.len());
    assert!(barbs.fills.is_empty());
    // The first symbol's shaft runs from its station to the east.
    let numbers: Vec<f64> = barbs
        .lines
        .split(['M', 'L', ' '])
        .filter_map(|word| word.parse().ok())
        .take(4)
        .collect();
    assert!(numbers[2] > numbers[0] && (numbers[3] - numbers[1]).abs() < 0.1);
    let calm = face(&lanes, &forecast(Measure::Wind, |_| wind(2.0, east)));
    assert!(calm.lines.contains('A'), "a circle: {}", calm.lines);

    let mut curve = lanes.clone();
    curve.next_drawing(LaneKind::Wind);
    let curve = face(&curve, &data);
    assert_eq!(curve.drawing, Drawing::Curve);
    assert!(curve.curve.starts_with('M') && curve.lines.is_empty());
}

/// SPEC-0313, criterion 4.
#[test]
fn waves_are_a_curve_of_height_with_the_period() {
    let lanes = only(LaneKind::Waves);
    let mut data = forecast(Measure::WaveHeight, |_| Some(Amount::Number(2.84)));
    for at in &mut data.forecasts {
        at[0].values.push(Sampled {
            measure: Measure::PrimaryWaveDirection,
            quality: ForecastQuality::Exact,
            amount: Some(Amount::From(0.0)),
        });
        at[0].values.push(Sampled {
            measure: Measure::PrimaryWavePeriod,
            quality: ForecastQuality::Exact,
            amount: Some(Amount::Number(13.2)),
        });
    }
    let curve = face(&lanes, &data);
    assert_eq!(curve.drawing, Drawing::Curve);
    assert_eq!(curve.value, "2.8 m · 13 s");
    assert!(curve.curve.starts_with('M'));
    let mut arrows = lanes;
    arrows.next_drawing(LaneKind::Waves);
    let arrows = face(&arrows, &data);
    assert_eq!(arrows.drawing, Drawing::Arrows);
    assert_eq!(arrows.numbers.len(), times().symbols.len());
    assert!(!arrows.lines.is_empty() && arrows.curve.is_empty());
}

/// SPEC-0313, criterion 5.
#[test]
fn a_current_is_arrows_where_the_water_goes_from_a_forecast_or_a_station() {
    let lanes = only(LaneKind::Current);
    let data = forecast(Measure::Current, |_| {
        Some(Amount::Current {
            speed: 1.4 * KNOT,
            towards: 0.0,
        })
    });
    let arrows = face(&lanes, &data);
    assert_eq!(arrows.drawing, Drawing::Arrows);
    assert_eq!(arrows.value, "1.4 kn N");
    assert!(arrows.numbers.iter().all(|(_, n)| n == "1.4"));

    let stream = |knots: f64| Data {
        stream: Some(station(move |_| knots * KNOT)),
        ..Data::default()
    };
    assert_eq!(face(&lanes, &stream(2.0)).value, "2.0 kn flood");
    assert_eq!(face(&lanes, &stream(-2.0)).value, "2.0 kn ebb");
    assert_eq!(face(&lanes, &stream(0.1)).value, "slack");
    assert!(
        face(&lanes, &stream(2.0))
            .source
            .ends_with("3 nm · MLLW · Seattle")
    );
    // A forecast wins over a station.
    let mut both = data;
    both.stream = stream(2.0).stream;
    assert_eq!(face(&lanes, &both).value, "1.4 kn N");
    let mut curve = lanes;
    curve.next_drawing(LaneKind::Current);
    assert!(face(&curve, &both).curve.starts_with('M'));
}

/// SPEC-0313, criterion 6.
#[test]
fn a_tide_is_a_curve_that_says_rising_or_falling_and_names_its_station() {
    let lanes = only(LaneKind::Tide);
    let at = |slope: f64| Data {
        #[allow(clippy::cast_precision_loss)]
        tide: Some(station(move |t| {
            1.3 + slope * (t - NOW) as f64 / HOUR as f64
        })),
        ..Data::default()
    };
    let rising = face(&lanes, &at(0.1));
    assert_eq!(rising.value, "1.3 m rising");
    assert_eq!(rising.source, "3 nm · MLLW · Seattle");
    assert!(rising.curve.starts_with('M'));
    assert_eq!(face(&lanes, &at(-0.1)).value, "1.3 m falling");
}

/// SPEC-0313, criterion 7.
#[test]
fn a_lane_takes_one_dataset_the_latest_run_with_a_value_at_the_view_time() {
    let lanes = only(LaneKind::Wind);
    let data = |newer_has_view: bool| Data {
        forecasts: times()
            .all
            .iter()
            .map(|&time| {
                let newer = (newer_has_view || time != NOW)
                    .then(|| wind(20.0, 0.0))
                    .flatten();
                vec![
                    sample(1, NOW - 12 * HOUR, Measure::Wind, wind(10.0, 0.0)),
                    sample(2, NOW - 6 * HOUR, Measure::Wind, newer),
                ]
            })
            .collect(),
        ..Data::default()
    };
    let newer = face(&lanes, &data(true));
    assert_eq!(newer.value, "20 kn · N");
    assert_eq!(newer.source, "NOAA · 6 h old");
    let older = face(&lanes, &data(false));
    assert_eq!(older.value, "10 kn · N");
    assert!(older.numbers.iter().all(|(_, n)| n == "10"));
}

/// SPEC-0313, criteria 8 and 9.
#[test]
fn past_the_horizon_is_hatched_and_no_data_is_said() {
    let lanes = only(LaneKind::Wind);
    let end = NOW + 4 * HOUR;
    let data = forecast(Measure::Wind, |t| {
        (t <= end).then(|| wind(10.0, 0.0)).flatten()
    });
    let wind_face = face(&lanes, &data);
    assert_eq!(wind_face.hatched.len(), 1);
    let (from, to) = wind_face.hatched[0];
    assert!((from - WIDTH * 12.0 / 24.0).abs() < 20.0, "{from}");
    assert!((to - WIDTH).abs() < 0.1);
    assert!(wind_face.numbers.iter().all(|(x, _)| *x < from + 1.0));
    let past = forecast(Measure::Wind, |_| None);
    assert_eq!(face(&lanes, &past).value, "past the forecast");

    let none = face(&lanes, &Data::default());
    assert_eq!(none.value, "no forecast here");
    assert!(none.lines.is_empty() && none.hatched.is_empty() && none.source.is_empty());
    assert_eq!(
        face(&only(LaneKind::Tide), &Data::default()).value,
        "no station within 20 nm"
    );
    let unread = Data {
        tides_unread: Some("damaged".to_owned()),
        ..Data::default()
    };
    assert_eq!(face(&only(LaneKind::Tide), &unread).value, "cannot be read");

    // The credit that a licence requires.
    let mut ecmwf = forecast(Measure::Wind, |_| wind(10.0, 0.0));
    for at in &mut ecmwf.forecasts {
        at[0].source = Source::Model(ModelRun {
            centre: 98,
            process: 1,
            run: NOW,
            member: None,
        });
    }
    let ecmwf = face(&lanes, &ecmwf);
    assert!(ecmwf.credit.contains("ECMWF"), "{}", ecmwf.credit);
}

struct Kept(Vec<TideStation>);

impl TideRead for Kept {
    fn events(&self, id: &str, _: &When, _: &When) -> Result<TideEvents, TideError> {
        Err(TideError::NotFound(id.to_owned()))
    }
    fn stations(&self, _: Area) -> Result<Vec<TideStation>, TideError> {
        Ok(self.0.clone())
    }
    fn predict(&self, id: &str, times: &[When]) -> Result<TidePrediction, TideError> {
        let station = self.0.iter().find(|s| s.id == id).cloned();
        let station = station.ok_or_else(|| TideError::NotFound(id.to_owned()))?;
        Ok(TidePrediction {
            station,
            values: vec![1.0; times.len()],
        })
    }
}

struct NoForecasts;

impl ForecastRead for NoForecasts {
    fn datasets(&self) -> Result<Vec<engine_api::DatasetSummary>, ForecastError> {
        Ok(Vec::new())
    }
    fn sample(&self, at: &[(Position, When)]) -> Result<Vec<Vec<ForecastSample>>, ForecastError> {
        Ok(at.iter().map(|_| Vec::new()).collect())
    }
    fn email_request(&self, _: &Download, _: f64) -> Result<EmailRequest, ForecastError> {
        Err(ForecastError::BadRequest(String::new()))
    }
}

/// SPEC-0313, criteria 5 and 6.
#[test]
fn the_nearest_station_of_each_kind_within_twenty_miles_is_read() {
    let station = |id: &str, latitude: f64, kind| TideStation {
        reference: None,
        id: id.to_owned(),
        name: id.to_owned(),
        position: Position::from_degrees(latitude, -122.0).expect("a position"),
        kind,
        datum: None,
        attribution: None,
    };
    let stream = TideKind::Stream {
        flood: 0.0,
        depth: None,
    };
    let stations = Kept(vec![
        station("far", 48.2, TideKind::Height),
        station("near", 48.1, TideKind::Height),
        station("stream", 48.5, stream),
    ]);
    let here = Position::from_degrees(48.0, -122.0).expect("a position");
    let data = read(&NoForecasts, &stations, here, &times());
    let tide = data.tide.expect("a station");
    assert_eq!(tide.name, "near");
    assert!((tide.distance - 6.0).abs() < 0.1);
    assert_eq!(tide.values.len(), times().all.len());
    assert!(data.stream.is_none(), "30 nm away");
}

/// SPEC-0342, criterion 7.
#[test]
fn a_subordinate_station_is_passed_over_for_the_curve() {
    let station = |id: &str, latitude: f64, reference: Option<&str>| TideStation {
        reference: reference.map(str::to_owned),
        id: id.to_owned(),
        name: id.to_owned(),
        position: Position::from_degrees(latitude, -122.0).expect("a position"),
        kind: TideKind::Height,
        datum: None,
        attribution: None,
    };
    let stations = Kept(vec![
        station("subordinate", 48.01, Some("gauge")),
        station("gauge", 48.1, None),
    ]);
    let here = Position::from_degrees(48.0, -122.0).expect("a position");
    let data = read(&NoForecasts, &stations, here, &times());
    assert_eq!(data.tide.expect("a station").name, "gauge");
}

/// SPEC-0313, criteria 6 and 11.
#[test]
fn a_long_span_draws_no_tide_and_no_date_reads_nothing() {
    let mut timeline = Timeline::new();
    assert_eq!(timeline.times(WIDTH, None), None);
    let day = timeline.times(WIDTH, Some(NOW)).expect("times");
    assert_eq!(
        (day.first, day.view, day.last),
        (NOW - 8 * HOUR, NOW, NOW + 16 * HOUR)
    );
    for _ in 0..3 {
        timeline.zoom_out();
    }
    let year = timeline.times(WIDTH, Some(NOW)).expect("times");
    let data = Data {
        tide: Some(Station {
            values: vec![1.0; year.all.len()],
            ..station(|_| 1.0)
        }),
        ..Data::default()
    };
    let faces = faces(&only(LaneKind::Tide), &data, &year, NOW, WIDTH, &utc);
    assert!(faces[0].curve.is_empty());
    assert_eq!(faces[0].source, "3 nm · MLLW · Seattle");
}

/// SPEC-0313, criteria 10 and 12.
#[test]
fn the_place_is_written_and_a_wide_window_has_a_column_for_names() {
    let here = Position::from_degrees(48.5, -122.7).expect("a position");
    assert_eq!(place(here), "Map centre 48.50° N 122.70° W");
    let there = Position::from_degrees(-33.856, 151.2).expect("a position");
    assert_eq!(place(there), "Map centre 33.86° S 151.20° E");
    assert!((gutter(1280.0) - 188.0).abs() < f64::EPSILON);
    assert!((gutter(899.0)).abs() < f64::EPSILON);
}

/// SPEC-0313, criterion 5.
#[test]
fn arrows_too_far_apart_to_show_each_turn_give_way_to_a_curve() {
    let three_days = Times::new(NOW - DAY, NOW + 2 * DAY, NOW, WIDTH);
    let forecasts = three_days
        .all
        .iter()
        .map(|_| {
            let current = Amount::Current {
                speed: KNOT,
                towards: 0.0,
            };
            vec![sample(1, NOW, Measure::Current, Some(current))]
        })
        .collect();
    let forecast = Data {
        forecasts,
        ..Data::default()
    };
    let stream = Data {
        stream: Some(Station {
            values: vec![KNOT; three_days.all.len()],
            ..station(|_| 0.0)
        }),
        ..Data::default()
    };
    for data in [forecast, stream] {
        let face = faces(
            &only(LaneKind::Current),
            &data,
            &three_days,
            NOW,
            WIDTH,
            &utc,
        );
        assert!(face[0].curve.starts_with('M'), "{:?}", face[0]);
        assert!(face[0].lines.is_empty() && face[0].numbers.is_empty());
    }
}

fn water(id: u64, issued: i64, depth: f64, amount: Option<Amount>) -> ForecastSample {
    ForecastSample {
        source: Source::Water(WaterRun {
            product: WaterProduct::Current {
                depth,
                kind: CurrentDepth::BelowSurface,
            },
            area: "Puget Sound".to_owned(),
            start: issued,
            issued,
        }),
        ..sample(id, issued, Measure::Current, amount)
    }
}

/// SPEC-0313, criterion 5.
#[test]
fn a_current_forecast_without_a_value_on_the_ruler_gives_way_to_a_station() {
    let mut data = Data {
        forecasts: times()
            .all
            .iter()
            .map(|_| vec![water(1, NOW - 30 * HOUR, 0.0, None)])
            .collect(),
        stream: Some(station(|_| 2.0 * KNOT)),
        ..Data::default()
    };
    let face_with_station = face(&only(LaneKind::Current), &data);
    assert_eq!(face_with_station.value, "2.0 kn flood");
    assert!(face_with_station.hatched.is_empty());
    assert!(face_with_station.source.ends_with("Seattle"));
    data.stream = None;
    assert_eq!(face(&only(LaneKind::Current), &data).value, "no data here");
}

/// SPEC-0313, criteria 7 and 9.
#[test]
fn the_shallowest_current_is_taken_and_its_age_comes_first() {
    let current = |knots: f64| {
        Some(Amount::Current {
            speed: knots * KNOT,
            towards: 0.0,
        })
    };
    let data = Data {
        forecasts: times()
            .all
            .iter()
            .map(|_| {
                vec![
                    water(1, NOW - 30 * HOUR, 1.0, current(1.0)),
                    water(2, NOW - HOUR, 20.0, current(3.0)),
                ]
            })
            .collect(),
        ..Data::default()
    };
    let face = face(&only(LaneKind::Current), &data);
    assert_eq!(face.value, "1.0 kn N");
    assert_eq!(face.source, "30 h old · Puget Sound");
}

/// SPEC-0313, criterion 3.
#[test]
fn barbs_are_feathered_on_the_other_side_south_of_the_equator() {
    let north = forecast(Measure::Wind, |_| wind(10.0, 0.0));
    let south = Data {
        south: true,
        ..north.clone()
    };
    let lanes = only(LaneKind::Wind);
    // The tick's end is east of a shaft from the north, and west of it in the south.
    let tick = |data: &Data| {
        let words: Vec<f64> = face(&lanes, data)
            .lines
            .split(['M', 'L', ' '])
            .filter_map(|word| word.parse().ok())
            .take(8)
            .collect();
        words[6] - words[4]
    };
    assert!(tick(&north) > 0.0 && tick(&south) < 0.0);
}

/// SPEC-0313, criterion 2: each round step, from a second to two months.
#[test]
fn symbols_take_the_least_round_step_that_keeps_them_apart() {
    const MINUTES: [i64; 17] = [
        1, 2, 5, 10, 15, 30, 60, 120, 180, 360, 720, 1440, 2880, 7200, 14_400, 43_200, 86_400,
    ];
    for minutes in MINUTES {
        let step = minutes * 60_000;
        // 70 of 700 pixels are a tenth of the span: exactly the step.
        let times = Times::new(0, 10 * step, 0, 700.0);
        assert_eq!(times.symbols.first(), Some(&0), "{minutes}");
        assert_eq!(times.symbols.get(1), Some(&step), "{minutes}");
        assert_eq!(times.symbols.len(), 11, "{minutes}");
    }
}

/// SPEC-0313, criteria 3 to 5.
#[test]
fn lanes_and_drawings_are_named() {
    let names: Vec<_> = LaneKind::ALL.iter().map(|kind| kind.name()).collect();
    assert_eq!(names, ["Wind", "Waves", "Current", "Tide", "Sky"]);
    let drawings = [
        Drawing::Barbs,
        Drawing::Curve,
        Drawing::Arrows,
        Drawing::Icons,
    ];
    assert_eq!(
        drawings.map(Drawing::name),
        ["Barbs", "Curve", "Arrows", "Icons"]
    );
}

/// Remembers the area asked about.
struct Asked(std::cell::RefCell<Vec<Area>>);

impl TideRead for Asked {
    fn events(&self, id: &str, _: &When, _: &When) -> Result<TideEvents, TideError> {
        Err(TideError::NotFound(id.to_owned()))
    }
    fn stations(&self, area: Area) -> Result<Vec<TideStation>, TideError> {
        self.0.borrow_mut().push(area);
        Ok(Vec::new())
    }
    fn predict(&self, id: &str, _: &[When]) -> Result<TidePrediction, TideError> {
        Err(TideError::NotFound(id.to_owned()))
    }
}

/// SPEC-0313, criteria 3 and 6.
#[test]
fn stations_are_looked_for_around_the_place_and_the_hemisphere_is_kept() {
    let asked = Asked(std::cell::RefCell::default());
    let read_at = |latitude: f64, longitude: f64| {
        let at = Position::from_degrees(latitude, longitude).expect("a position");
        let data = read(&NoForecasts, &asked, at, &times());
        let area = asked.0.borrow().last().copied().expect("an area");
        (data.south, area)
    };
    let close = |a: f64, b: f64| assert!((a - b).abs() < 1e-3, "{a} {b}");
    // 20 miles and a tenth more: 0.3667 degrees down, and twice that across at 60 degrees.
    let (south, area) = read_at(60.0, 179.9);
    assert!(!south);
    close(area.south, 59.6333);
    close(area.north, 60.3667);
    close(area.west, 179.1667);
    close(area.east, -179.3667);
    let (south, area) = read_at(-60.0, -179.9);
    assert!(south);
    close(area.west, 179.3667);
    close(area.east, -179.1667);
    assert!(!read_at(0.0, 0.0).0);
}

fn words(commands: &str) -> Vec<f64> {
    commands
        .split(['M', 'L', ' '])
        .filter_map(|word| word.parse().ok())
        .collect()
}

/// SPEC-0313, criteria 3 to 5: a curve is as high as its value.
#[test]
fn a_curve_is_as_high_as_its_value_on_the_lanes_scale() {
    // Heights: 4 to 40 of the lane's 44 pixels, from the scale's top to its bottom.
    let curve_of = |kind: LaneKind, data: &Data| {
        let mut lanes = only(kind);
        if kind != LaneKind::Waves {
            lanes.next_drawing(kind);
        }
        words(&face(&lanes, data).curve)
    };
    let winds = |knots: f64| forecast(Measure::Wind, move |_| wind(knots, 0.0));
    let points = curve_of(LaneKind::Wind, &winds(10.0));
    let step = times().all[1] - FIRST;
    #[allow(clippy::cast_precision_loss)]
    let second_x = step as f64 / (LAST - FIRST) as f64 * WIDTH;
    assert!(points[0].abs() < 0.05 && (points[2] - second_x).abs() < 0.05);
    assert!((points[1] - 22.0).abs() < 0.05, "{}", points[1]);
    assert!((curve_of(LaneKind::Wind, &winds(5.0))[1] - 31.0).abs() < 0.05);
    assert!((curve_of(LaneKind::Wind, &winds(40.0))[1] - 4.0).abs() < 0.05);
    let waves = forecast(Measure::WaveHeight, |_| Some(Amount::Number(0.5)));
    assert!((curve_of(LaneKind::Waves, &waves)[1] - 31.0).abs() < 0.05);
    let current = forecast(Measure::Current, |_| {
        Some(Amount::Current {
            speed: 0.25 * KNOT,
            towards: 0.0,
        })
    });
    assert!((curve_of(LaneKind::Current, &current)[1] - 31.0).abs() < 0.05);
    // A stream has the middle of the lane for slack, and one knot at least each way.
    let stream = Data {
        stream: Some(station(|_| 0.5 * KNOT)),
        ..Data::default()
    };
    assert!((curve_of(LaneKind::Current, &stream)[1] - 13.0).abs() < 0.05);
    let ebb = Data {
        stream: Some(station(|_| -4.0 * KNOT)),
        ..Data::default()
    };
    assert!((curve_of(LaneKind::Current, &ebb)[1] - 40.0).abs() < 0.05);
}

/// SPEC-0313, criterion 6.
#[test]
fn a_tide_fills_the_lane_from_low_to_high_and_still_water_looks_still() {
    let curve = |low: f64, high: f64| {
        let data = Data {
            tide: Some(station(move |t| if t == FIRST { high } else { low })),
            ..Data::default()
        };
        words(&face(&only(LaneKind::Tide), &data).curve)
    };
    let tide = curve(1.0, 3.0);
    assert!((tide[1] - 4.0).abs() < 0.05 && (tide[3] - 40.0).abs() < 0.05);
    // 0.1 m of half a metre: 0.2 m added above and below.
    let still = curve(1.0, 1.1);
    assert!((still[1] - 18.4).abs() < 0.05, "{}", still[1]);
    assert!((still[3] - 25.6).abs() < 0.05, "{}", still[3]);
    // At the longest step that shows each tide there is still a curve.
    let long = Times::new(0, 120 * 3 * HOUR, 0, 960.0);
    assert!(long.all.contains(&(3 * HOUR)) && !long.all.contains(&HOUR));
    let data = Data {
        tide: Some(Station {
            values: vec![1.0; long.all.len()],
            ..station(|_| 1.0)
        }),
        stream: Some(Station {
            values: vec![KNOT; long.all.len()],
            ..station(|_| 0.0)
        }),
        ..Data::default()
    };
    for kind in [LaneKind::Tide, LaneKind::Current] {
        let face = faces(&only(kind), &data, &long, NOW, WIDTH, &utc);
        assert!(face[0].curve.starts_with('M'), "{kind:?}");
    }
}

/// SPEC-0313, criteria 7 and 9.
#[test]
fn ages_are_in_hours_for_two_days_and_the_depth_is_told_to_ten_centimetres() {
    let run = |hours: i64| {
        let mut data = forecast(Measure::Wind, |_| wind(10.0, 0.0));
        for at in &mut data.forecasts {
            at[0].source = Source::Model(ModelRun {
                centre: 7,
                process: 96,
                run: NOW - hours * HOUR,
                member: None,
            });
        }
        face(&only(LaneKind::Wind), &data).source
    };
    assert_eq!(run(47), "NOAA · 47 h old");
    assert_eq!(run(48), "NOAA · 2 d old");
    assert_eq!(run(72), "NOAA · 3 d old");

    let current = |knots: f64| {
        Some(Amount::Current {
            speed: knots * KNOT,
            towards: 0.0,
        })
    };
    let data = Data {
        forecasts: times()
            .all
            .iter()
            .map(|_| {
                vec![
                    water(1, NOW - 2 * HOUR, 1.0, current(1.0)),
                    water(2, NOW - HOUR, 1.4, current(3.0)),
                ]
            })
            .collect(),
        ..Data::default()
    };
    assert_eq!(face(&only(LaneKind::Current), &data).value, "1.0 kn N");
}

/// SPEC-0313, criteria 4 and 5: arrows, and where slack ends.
#[test]
fn arrows_point_where_the_water_and_waves_go_and_slack_ends_at_a_fifth() {
    let mut waves = forecast(Measure::WaveHeight, |_| Some(Amount::Number(1.0)));
    for at in &mut waves.forecasts {
        at[0].values.push(Sampled {
            measure: Measure::MeanWaveDirection,
            quality: ForecastQuality::Exact,
            amount: Some(Amount::From(0.0)),
        });
    }
    let mut lanes = only(LaneKind::Waves);
    lanes.next_drawing(LaneKind::Waves);
    // Waves from the north travel south: down the screen.
    let shaft = words(&face(&lanes, &waves).lines);
    assert!(shaft[3] > shaft[1], "{shaft:?}");

    let current = |knots: f64| {
        forecast(Measure::Current, move |_| {
            Some(Amount::Current {
                speed: knots * KNOT,
                towards: 0.0,
            })
        })
    };
    let lanes = only(LaneKind::Current);
    let slack = face(&lanes, &current(0.19));
    assert_eq!(slack.value, "slack");
    assert!(slack.numbers.iter().all(|(_, n)| n == "slack"));
    let slow = face(&lanes, &current(0.21));
    assert_eq!(slow.value, "0.2 kn N");
    assert!(slow.numbers.iter().all(|(_, n)| n == "0.2"));

    let stream = |knots: f64| Data {
        stream: Some(station(move |_| knots * KNOT)),
        ..Data::default()
    };
    // The station floods to the north: an ebb points down.
    let flood = words(&face(&lanes, &stream(1.0)).lines);
    let ebb = words(&face(&lanes, &stream(-1.0)).lines);
    assert!(flood[3] < flood[1] && ebb[3] > ebb[1]);
    assert_eq!(face(&lanes, &stream(0.19)).value, "slack");
    assert_eq!(face(&lanes, &stream(0.21)).value, "0.2 kn flood");
}

/// SPEC-0313, criterion 8.
#[test]
fn hatching_runs_from_the_first_time_past_the_end_to_the_ruler_end() {
    let lanes = only(LaneKind::Wind);
    let gap = |from: i64, to: i64| {
        forecast(Measure::Wind, move |t| {
            (!(from..to).contains(&t))
                .then(|| wind(10.0, 0.0))
                .flatten()
        })
    };
    let x = |t: i64| {
        #[allow(clippy::cast_precision_loss)]
        let part = (t - FIRST) as f64 / (LAST - FIRST) as f64;
        part * WIDTH
    };
    let hatched = face(&lanes, &gap(FIRST, NOW)).hatched;
    assert_eq!(hatched.len(), 1);
    assert!(hatched[0].0.abs() < 0.1 && (hatched[0].1 - x(NOW)).abs() < 0.1);
    let hatched = face(&lanes, &gap(NOW, NOW + 2 * HOUR)).hatched;
    assert!((hatched[0].0 - x(NOW)).abs() < 0.1);
    assert!((hatched[0].1 - x(NOW + 2 * HOUR)).abs() < 0.1);
}

fn event(time: i64, kind: TideEventKind) -> TideEvent {
    TideEvent {
        time,
        kind,
        value: 0.0,
    }
}

/// A tide or stream that swings around zero with a period of twelve hours, highest now.
fn swing(amplitude: f64) -> impl Fn(i64) -> f64 {
    move |t| {
        #[allow(clippy::cast_precision_loss)]
        let turns = (t - NOW) as f64 / (12 * HOUR) as f64;
        amplitude * (turns * std::f64::consts::TAU).cos()
    }
}

fn x_of(time: i64) -> f64 {
    #[allow(clippy::cast_precision_loss)]
    let part = (time - FIRST) as f64 / (LAST - FIRST) as f64;
    part * WIDTH
}

/// SPEC-0315, criteria 1 and 2.
#[test]
fn a_rising_and_a_falling_tide_differ_and_the_turns_are_marked() {
    use TideEventKind::{High, Low};
    let data = Data {
        tide: Some(Station {
            events: vec![
                event(NOW - 6 * HOUR, Low),
                event(NOW, High),
                event(NOW + 6 * HOUR, Low),
            ],
            ..station(swing(1.5))
        }),
        ..Data::default()
    };
    let tide = face(&only(LaneKind::Tide), &data);
    // The first point of each part: the water rises from six hours ago and falls from now.
    let rises = words(&tide.up);
    let falls = words(&tide.down);
    assert!(rises.contains(&((x_of(NOW - 6 * HOUR) * 10.0).round() / 10.0)));
    assert!((falls[0] - x_of(FIRST)).abs() < 0.1, "falling at the start");
    assert!(tide.up_fill.contains('Z') && tide.down_fill.contains('Z'));
    let marks: Vec<_> = tide
        .marks
        .iter()
        .map(|(_, text, down)| (text.as_str(), *down > 16.0))
        .collect();
    assert_eq!(
        marks,
        [("▼ 06:00", false), ("▲ 12:00", true), ("▼ 18:00", false)]
    );
    assert!((tide.marks[1].0 - x_of(NOW)).abs() < 0.1);
    assert_eq!(tide.value, "1.5 m falling · low 18:00");
    assert!(tide.weak.is_empty());
}

/// SPEC-0315, criterion 2: marks keep apart.
#[test]
fn marks_closer_than_fifty_pixels_are_left_out() {
    use TideEventKind::{High, Low};
    let data = Data {
        tide: Some(Station {
            events: vec![event(NOW, High), event(NOW + HOUR, Low)],
            ..station(swing(1.0))
        }),
        ..Data::default()
    };
    // An hour is 40 pixels here.
    assert_eq!(face(&only(LaneKind::Tide), &data).marks.len(), 1);
}

/// SPEC-0315, criteria 3 and 4.
#[test]
fn a_stream_is_coloured_by_flood_and_ebb_marks_slack_and_shades_weak_water() {
    use TideEventKind::Slack;
    let data = Data {
        stream: Some(Station {
            events: vec![event(NOW - 3 * HOUR, Slack), event(NOW + 3 * HOUR, Slack)],
            ..station(swing(2.0 * KNOT))
        }),
        ..Data::default()
    };
    let lanes = only(LaneKind::Current);
    let arrows = face(&lanes, &data);
    assert!(!arrows.up.is_empty() && !arrows.down.is_empty());
    let marks: Vec<_> = arrows
        .marks
        .iter()
        .map(|(_, text, _)| text.as_str())
        .collect();
    assert_eq!(marks, ["◆ 09:00", "◆ 15:00"]);
    assert_eq!(arrows.value, "2.0 kn flood ◆ 15:00");
    // No speed crosses a mark, and every arrow stays.
    for (mark, ..) in &arrows.marks {
        assert!(arrows.numbers.iter().all(|(x, _)| (x - mark).abs() >= 35.0));
    }
    assert_eq!(
        arrows.lines.matches('M').count(),
        arrows.up.matches('M').count()
            + arrows.down.matches('M').count()
            + arrows.lines.matches('Z').count()
    );
    let flood = swing(1.0);
    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
    let at = |x: f64| flood(FIRST + (x / WIDTH * (LAST - FIRST) as f64) as i64);
    for x in starts(&arrows.up) {
        assert!(at(x) > -0.1, "a flood arrow at {x}");
    }
    for x in starts(&arrows.down) {
        assert!(at(x) < 0.1, "an ebb arrow at {x}");
    }
    // 0.5 of 2 knots is 29 minutes either side of each slack, and slacks are every six hours.
    assert_eq!(arrows.weak.len(), 4);
    let (from, to) = arrows.weak[0];
    assert!(
        (from - x_of(NOW - 3 * HOUR - 29 * 60_000)).abs() < 10.0,
        "{from}"
    );
    assert!(
        (to - x_of(NOW - 3 * HOUR + 29 * 60_000)).abs() < 10.0,
        "{to}"
    );
    let mut curve = lanes;
    curve.next_drawing(LaneKind::Current);
    let curve = face(&curve, &data);
    assert!(curve.up_fill.contains('Z') && curve.down_fill.contains('Z'));
}

/// SPEC-0315, criterion 5.
#[test]
fn a_long_span_has_no_colours_marks_or_shade() {
    let year = Times::new(NOW - 120 * DAY, NOW + 245 * DAY, NOW, WIDTH);
    let long = |kind: LaneKind| {
        let station = Station {
            values: vec![0.1; year.all.len()],
            events: vec![event(NOW, TideEventKind::Slack)],
            ..station(|_| 0.0)
        };
        let data = Data {
            tide: Some(station.clone()),
            stream: Some(station),
            ..Data::default()
        };
        faces(&only(kind), &data, &year, NOW, WIDTH, &utc)[0].clone()
    };
    for kind in [LaneKind::Tide, LaneKind::Current] {
        let face = long(kind);
        assert!(face.up.is_empty() && face.down.is_empty(), "{kind:?}");
        assert!(face.marks.is_empty() && face.weak.is_empty(), "{kind:?}");
    }
}

fn utc(_: i64) -> i32 {
    0
}

/// Where each part of a drawing begins, across.
fn starts(commands: &str) -> Vec<f64> {
    commands
        .split('M')
        .filter_map(|part| part.split_whitespace().next()?.parse().ok())
        .collect()
}

/// SPEC-0315, criterion 4: slack water between two samples that are both strong.
#[test]
fn weak_water_is_shaded_between_two_strong_samples() {
    let long = Times::new(NOW, NOW + 10 * DAY, NOW, WIDTH);
    let data = Data {
        stream: Some(Station {
            // Samples are hours apart here and a 4 knot stream is weak for half an hour.
            values: long.all.iter().map(|&t| swing(4.0 * KNOT)(t)).collect(),
            ..station(|_| 0.0)
        }),
        ..Data::default()
    };
    let face = &faces(&only(LaneKind::Current), &data, &long, NOW, WIDTH, &utc)[0];
    // A slack every six hours, through all ten days.
    assert_eq!(face.weak.len(), 40);
}

/// SPEC-0315, criterion 2: the way the water goes agrees with the turn named.
#[test]
fn just_before_high_water_the_tide_is_still_rising() {
    let view = NOW - 3 * 60_000;
    let times = Times::new(FIRST, LAST, view, WIDTH);
    let data = Data {
        tide: Some(Station {
            values: times.all.iter().map(|&t| swing(1.0)(t)).collect(),
            events: vec![event(NOW, TideEventKind::High)],
            ..station(|_| 0.0)
        }),
        ..Data::default()
    };
    let face = &faces(&only(LaneKind::Tide), &data, &times, view, WIDTH, &utc)[0];
    assert_eq!(face.value, "1.0 m rising · high 12:00");
    assert!(data.turned(view, NOW));
    assert!(!data.turned(view, NOW - 1) && !data.turned(NOW, LAST));
}

/// One dataset with these amounts of each measure at a time.
fn sky(at: impl Fn(i64) -> Vec<(Measure, Amount)>) -> Data {
    let forecasts = times()
        .all
        .iter()
        .map(|&time| {
            let mut sample = sample(1, NOW - 6 * HOUR, Measure::CloudCover, None);
            sample.values = at(time)
                .into_iter()
                .map(|(measure, amount)| Sampled {
                    measure,
                    quality: ForecastQuality::Interpolated,
                    amount: Some(amount),
                })
                .collect();
            vec![sample]
        })
        .collect();
    Data {
        forecasts,
        ..Data::default()
    }
}

/// Total cloud, low, middle, millimetres an hour, type and visibility in metres.
#[derive(Clone, Copy)]
struct Weather {
    cloud: f64,
    low: f64,
    middle: f64,
    rain: f64,
    kind: PrecipitationType,
    seen: f64,
}

const FAIR: Weather = Weather {
    cloud: 0.0,
    low: 0.0,
    middle: 0.0,
    rain: 0.0,
    kind: PrecipitationType::None,
    seen: 20_000.0,
};

impl Weather {
    fn amounts(self) -> Vec<(Measure, Amount)> {
        vec![
            // As the engine gives them: parts of the sky from 0 to 1.
            (Measure::CloudCover, Amount::Number(self.cloud / 100.0)),
            (Measure::LowCloud, Amount::Number(self.low / 100.0)),
            (Measure::MiddleCloud, Amount::Number(self.middle / 100.0)),
            (Measure::Precipitation, Amount::Number(self.rain / 3600.0)),
            (Measure::PrecipitationType, Amount::Precipitation(self.kind)),
            (Measure::Visibility, Amount::Number(self.seen)),
        ]
    }
}

/// The face of a sky lane in the same weather all along.
fn under(weather: Weather) -> LaneFace {
    face(&only(LaneKind::Sky), &sky(|_| weather.amounts()))
}

fn captions(face: &LaneFace) -> Vec<&str> {
    let mut words: Vec<&str> = face.numbers.iter().map(|(_, word)| word.as_str()).collect();
    words.dedup();
    words
}

/// SPEC-0356, criterion 1.
#[test]
fn a_sky_lane_is_added_as_icons_or_a_curve_of_cloud() {
    assert!(!Lanes::new().has(LaneKind::Sky));
    let mut lanes = only(LaneKind::Sky);
    assert_eq!(lanes.shown(), [(LaneKind::Sky, Drawing::Icons)]);
    let cloudy = sky(|_| {
        Weather {
            cloud: 90.0,
            low: 90.0,
            ..FAIR
        }
        .amounts()
    });
    lanes.next_drawing(LaneKind::Sky);
    let curve = face(&lanes, &cloudy);
    assert_eq!(curve.drawing, Drawing::Curve);
    assert!(curve.curve.starts_with('M'), "{}", curve.curve);
    assert!(curve.lines.is_empty() && curve.sun.is_empty() && curve.numbers.is_empty());
    assert_eq!(curve.value, "Cloudy · 90 %");
}

/// SPEC-0356, criteria 2 and 5.
#[test]
fn the_first_rule_that_holds_chooses_the_icon_and_its_words() {
    use PrecipitationType::{FreezingRain, IcePellets, Mixed, Rain, Snow};
    let of = |weather| {
        let face = under(weather);
        let word = captions(&face).join(",");
        (word, face.value.clone())
    };
    let wet = |kind, rain| {
        of(Weather {
            cloud: 100.0,
            rain,
            kind,
            seen: 500.0,
            ..FAIR
        })
    };
    for (kind, word, name) in [
        (FreezingRain, "freezing", "Freezing rain"),
        (Snow, "snow", "Snow"),
        (IcePellets, "pellets", "Ice pellets"),
        (Mixed, "sleet", "Sleet"),
    ] {
        assert_eq!(wet(kind, 2.0), (word.into(), format!("{name} · 2.0 mm/h")));
    }
    assert_eq!(
        wet(Rain, 7.5),
        ("heavy".into(), "Heavy rain · 7.5 mm/h".into())
    );
    assert_eq!(wet(Rain, 0.1), ("rain".into(), "Rain · 0.1 mm/h".into()));
    // Too little to be rain: the fog shows.
    assert_eq!(wet(Rain, 0.05), ("fog".into(), "Fog · 500 m".into()));
    let dry = |cloud, low, middle| {
        of(Weather {
            cloud,
            low,
            middle,
            ..FAIR
        })
    };
    assert_eq!(
        dry(90.0, 10.0, 10.0),
        ("90%".into(), "Veiled sun · 90 %".into())
    );
    assert_eq!(dry(90.0, 30.0, 0.0), ("90%".into(), "Cloudy · 90 %".into()));
    assert_eq!(
        dry(75.0, 0.0, 0.0),
        ("75%".into(), "Partly cloudy · 75 %".into())
    );
    assert_eq!(
        dry(25.0, 0.0, 0.0),
        ("25%".into(), "Partly cloudy · 25 %".into())
    );
    assert_eq!(dry(24.0, 0.0, 0.0), ("24%".into(), "Clear · 24 %".into()));

    // The sun is drawn for itself, water in its own colour.
    let clear = under(FAIR);
    assert!(!clear.sun.is_empty() && clear.lines.is_empty() && clear.wet.is_empty());
    let rain = under(Weather {
        cloud: 100.0,
        rain: 1.0,
        ..FAIR
    });
    assert!(!rain.wet.is_empty() && !rain.lines.is_empty() && rain.sun.is_empty());
    assert_eq!(rain.numbers.len(), times().symbols.len());
    // A type of rain is rain where no amount is published.
    let typed = face(
        &only(LaneKind::Sky),
        &sky(|_| vec![(Measure::PrecipitationType, Amount::Precipitation(Rain))]),
    );
    assert_eq!(captions(&typed), ["rain"]);
}

/// SPEC-0356, criterion 3.
#[test]
fn an_icon_has_the_worst_of_its_time_and_the_average_cloud() {
    // Symbols are 2 hours apart: rain, then fog, between two of them.
    let symbol = NOW + 4 * HOUR;
    let data = sky(|time| {
        let mut weather = Weather {
            cloud: if time < symbol { 20.0 } else { 60.0 },
            ..FAIR
        };
        if time == symbol - HOUR / 2 {
            weather.rain = 2.0;
        }
        if time == symbol + 2 * HOUR - HOUR / 2 {
            weather.seen = 200.0;
        }
        weather.amounts()
    });
    let face = face(&only(LaneKind::Sky), &data);
    let at = |time: i64| {
        let symbols = times().symbols;
        let index = symbols.iter().position(|&t| t == time).expect("a symbol");
        face.numbers[index].1.clone()
    };
    assert_eq!(at(symbol), "rain");
    assert_eq!(at(symbol + 2 * HOUR), "fog");
    assert_eq!(at(symbol - 2 * HOUR), "20%");
    assert_eq!(at(symbol + 4 * HOUR), "60%");
}

/// SPEC-0356, criterion 4.
#[test]
fn a_moon_takes_the_suns_place_while_it_is_down() {
    let day = under(FAIR);
    let mut data = sky(|_| FAIR.amounts());
    data.sun = Some(SunEvents {
        at_start: Daylight::Night,
        events: vec![],
    });
    let night = face(&only(LaneKind::Sky), &data);
    assert_ne!(night.sun, day.sun);
    assert_eq!(night.numbers, day.numbers);
    assert_eq!(night.value, "Clear · 0 %");

    data.sun = Some(SunEvents {
        at_start: Daylight::Night,
        events: vec![SunEvent {
            kind: SunEventKind::Sunrise,
            time: FIRST - HOUR,
        }],
    });
    assert_eq!(face(&only(LaneKind::Sky), &data).sun, day.sun);

    let veiled = Weather {
        cloud: 100.0,
        ..FAIR
    };
    let mut data = sky(|_| veiled.amounts());
    data.sun = Some(SunEvents {
        at_start: Daylight::Night,
        events: vec![],
    });
    let night = face(&only(LaneKind::Sky), &data);
    assert_eq!(night.value, "Veiled moon · 100 %");
}

/// SPEC-0356, criteria 6 and 7.
#[test]
fn a_missing_value_is_said_and_never_made_up() {
    let lanes = only(LaneKind::Sky);
    let full = under(FAIR);
    assert_eq!(full.source, "NOAA · 6 h old");
    assert_eq!(full.note, "");
    let blind = face(
        &lanes,
        &sky(|_| vec![(Measure::CloudCover, Amount::Number(0.1))]),
    );
    assert_eq!(blind.source, "NOAA · 6 h old");
    assert_eq!(blind.note, "no rain or fog data");
    assert_eq!(blind.value, "Clear · 10 %");
    // Rain is drawn without cloud cover, and a dry time without it has no icon.
    let wet = face(
        &lanes,
        &sky(|time| {
            let rain = if time < NOW { 1.0 } else { 0.0 };
            vec![(Measure::Precipitation, Amount::Number(rain / 3600.0))]
        }),
    );
    assert_eq!(wet.note, "no fog data");
    assert!(captions(&wet) == ["rain"] && wet.numbers.len() < times().symbols.len());

    let past = face(&lanes, &forecast(Measure::CloudCover, |_| None));
    assert_eq!(past.value, "past the forecast");
    assert!(!past.hatched.is_empty() && past.numbers.is_empty());
    let none = face(&lanes, &Data::default());
    assert_eq!(none.value, "no forecast here");
}

/// SPEC-0356, criterion 3: the cloud of an icon is the mean of its values.
#[test]
fn the_cloud_of_an_icon_is_the_average() {
    let symbol = NOW + 4 * HOUR;
    // Of the eight quarter hours around the symbol, half are covered and half clear.
    let data = sky(|time| {
        Weather {
            cloud: if time < symbol { 0.0 } else { 100.0 },
            ..FAIR
        }
        .amounts()
    });
    let face = face(&only(LaneKind::Sky), &data);
    let index = times().symbols.iter().position(|&t| t == symbol);
    assert_eq!(face.numbers[index.expect("a symbol")].1, "50%");
}

/// SPEC-0356, criterion 7: an icon is only where the forecast is, whatever its neighbours say.
#[test]
fn no_icon_is_drawn_past_the_end_of_the_forecast() {
    // The forecast ends half an hour before a symbol.
    let end = NOW + 4 * HOUR - HOUR / 2;
    let mut data = sky(|_| FAIR.amounts());
    for (at, &time) in data.forecasts.iter_mut().zip(&times().all) {
        if time > end {
            for value in &mut at[0].values {
                (value.quality, value.amount) = (ForecastQuality::BeyondHorizon, None);
            }
        }
    }
    let face = face(&only(LaneKind::Sky), &data);
    let before = times().symbols.iter().filter(|&&t| t <= end).count();
    assert_eq!(face.numbers.len(), before);
    assert!(!face.hatched.is_empty());
}

/// SPEC-0356, criterion 7: a forecast without cloud cover is hatched past its end too.
#[test]
fn a_forecast_of_rain_alone_says_when_it_is_past() {
    let past = face(
        &only(LaneKind::Sky),
        &forecast(Measure::Precipitation, |_| None),
    );
    assert_eq!(past.value, "past the forecast");
    assert!(!past.hatched.is_empty());
}

/// SPEC-0356, criterion 7: the forecast with cloud cover is taken before a later one without.
#[test]
fn the_sky_lane_takes_the_forecast_that_has_cloud_cover() {
    let mut data = sky(|_| {
        Weather {
            cloud: 10.0,
            ..FAIR
        }
        .amounts()
    });
    for at in &mut data.forecasts {
        at.push(sample(
            2,
            NOW - HOUR,
            Measure::Precipitation,
            Some(Amount::Number(1.0 / 3600.0)),
        ));
    }
    let face = face(&only(LaneKind::Sky), &data);
    assert_eq!(face.value, "Clear · 10 %");
}
