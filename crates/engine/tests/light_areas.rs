//! SPEC-0316: the day, twilight and night areas, through `engine` and `engine-api` alone.

#![allow(clippy::expect_used)]

use engine_api::{Daylight, LightArea, Position, SunTimes as _, When};
use geodesy::sun::elevation;

/// Equinox and solstices of 2027, and an ordinary day, at various hours.
const TIMES: [i64; 4] = [
    // 2027-03-20T20:00:00Z
    1_805_572_800_000,
    // 2027-06-21T12:00:00Z
    1_813_579_200_000,
    // 2027-12-22T00:00:00Z
    1_829_433_600_000,
    // 2027-01-15T07:30:00Z
    1_799_998_200_000,
];

const KINDS: [(Daylight, f64); 4] = [
    (Daylight::CivilTwilight, -0.833),
    (Daylight::NauticalTwilight, -6.0),
    (Daylight::AstronomicalTwilight, -12.0),
    (Daylight::Night, -18.0),
];

fn areas(at: i64) -> Vec<LightArea> {
    let data = std::env::temp_dir().join(format!("light-areas-{}", std::process::id()));
    engine::sun_times(&data)
        .light_areas(&When::Utc(at))
        .expect("answered")
}

fn inside(rings: &[Vec<Position>], latitude: f64, longitude: f64) -> bool {
    let mut inside = false;
    for ring in rings {
        let mut last = ring.last().copied();
        for &b in ring {
            if let Some(a) = last {
                let (ax, ay) = (a.longitude_degrees(), a.latitude_degrees());
                let (bx, by) = (b.longitude_degrees(), b.latitude_degrees());
                // A longitude of 180 may be read back as -180.
                assert!((bx - ax).abs() <= 180.0, "an edge crosses the meridian");
                if (ay > latitude) != (by > latitude)
                    && longitude < ax + (bx - ax) * (latitude - ay) / (by - ay)
                {
                    inside = !inside;
                }
            }
            last = Some(b);
        }
    }
    inside
}

/// Criteria 1, 2 and 3.
#[test]
fn a_place_is_in_an_area_when_it_is_that_dark() {
    for time in TIMES {
        let areas = areas(time);
        let kinds: Vec<Daylight> = areas.iter().map(|area| area.inside).collect();
        assert_eq!(kinds, KINDS.map(|(kind, _)| kind));
        for (area, (_, height)) in areas.iter().zip(KINDS) {
            let mut wrong = Vec::new();
            for row in 0..72 {
                for column in 0..144 {
                    let latitude = -89.0 + f64::from(row) * 2.5;
                    let longitude = -178.7 + f64::from(column) * 2.5;
                    let place = Position::from_degrees(latitude, longitude).expect("position");
                    let sun = elevation(place, time).degrees();
                    if (sun - height).abs() < 0.5 {
                        continue;
                    }
                    if inside(&area.rings, latitude, longitude) != (sun < height) {
                        wrong.push((latitude, longitude, sun));
                    }
                }
            }
            assert!(
                wrong.is_empty(),
                "{time} {height}: {} wrong, {:?}",
                wrong.len(),
                &wrong[..wrong.len().min(5)]
            );
        }
    }
}

/// Criterion 4, and the budget.
#[test]
fn a_boundary_is_marked_dusk_or_dawn() {
    for time in TIMES {
        for (area, (_, height)) in areas(time).iter().zip(KINDS) {
            let total: usize = area.rings.iter().map(Vec::len).sum();
            assert!(total <= 2_000, "{total}");
            assert!(!area.dusk.is_empty() && !area.dawn.is_empty());
            for (lines, evening) in [(&area.dusk, true), (&area.dawn, false)] {
                for line in lines {
                    assert!(line.windows(2).all(|pair| {
                        (pair[1].longitude_degrees() - pair[0].longitude_degrees()).abs() <= 180.0
                    }));
                    for &place in line {
                        let now = elevation(place, time).degrees();
                        assert!((now - height).abs() < 0.3, "{now} for {height}");
                        // Ten minutes later the sun is lower in the evening.
                        let later = elevation(place, time + 600_000).degrees();
                        if place.latitude_degrees().abs() < 60.0 && (later - now).abs() > 0.2 {
                            assert_eq!(later < now, evening, "{place:?} at {time}");
                        }
                    }
                }
            }
        }
    }
}

/// Criterion 5.
#[test]
fn a_time_that_names_no_instant_is_refused() {
    let data = std::env::temp_dir().join(format!("light-areas-no-{}", std::process::id()));
    let refused = engine::sun_times(&data).light_areas(&When::Local {
        clock: 0,
        zone: engine_api::Zone::Named("Mars/Olympus".to_owned()),
    });
    assert!(refused.is_err());
}
