use engine_api::{Daylight, SunEvent, SunEventKind, SunEvents};

use super::{LONGEST, Light, Shade, shades};
use crate::timeline::{DAY, HOUR};

const WIDTH: f64 = 960.0;

fn events(at_start: Daylight, events: &[(i64, SunEventKind)]) -> SunEvents {
    SunEvents {
        at_start,
        events: events
            .iter()
            .map(|&(time, kind)| SunEvent { time, kind })
            .collect(),
    }
}

/// The lights and their ends in hours, on a ruler of a day from 0.
fn lights(events: &SunEvents) -> Vec<(Light, f64, f64)> {
    shades(events, 0, DAY, WIDTH)
        .into_iter()
        .map(|shade| (shade.light, shade.from / 40.0, shade.to / 40.0))
        .collect()
}

/// SPEC-0314, criteria 1 and 5.
#[test]
fn a_day_is_night_dawn_day_dusk_and_night() {
    use SunEventKind::{
        AstronomicalDawn, CivilDawn, CivilDusk, NauticalDawn, NauticalDusk, Sunrise, Sunset,
    };
    let day = events(
        Daylight::Night,
        &[
            (5 * HOUR, AstronomicalDawn),
            (6 * HOUR, NauticalDawn),
            (7 * HOUR, CivilDawn),
            (8 * HOUR, Sunrise),
            (16 * HOUR, Sunset),
            (17 * HOUR, CivilDusk),
            (18 * HOUR, NauticalDusk),
        ],
    );
    assert_eq!(
        lights(&day),
        [
            (Light::Night, 0.0, 7.0),
            (Light::Dawn, 7.0, 8.0),
            (Light::Day, 8.0, 16.0),
            (Light::Dusk, 16.0, 17.0),
            (Light::Night, 17.0, 24.0),
        ]
    );
    // Events before the ruler say the light at its start; those after it are not drawn.
    let around = events(
        Daylight::Night,
        &[
            (-2 * HOUR, CivilDawn),
            (-HOUR, Sunrise),
            (30 * HOUR, Sunset),
        ],
    );
    assert_eq!(lights(&around), [(Light::Day, 0.0, 24.0)]);
    assert!(shades(&day, 0, DAY, 0.0).is_empty());
    assert!(shades(&day, DAY, DAY, WIDTH).is_empty());
}

/// SPEC-0314, criterion 2.
#[test]
fn a_high_latitude_has_the_light_that_is_there() {
    use SunEventKind::{CivilDusk, NauticalDusk, Sunrise, Sunset};
    for (at_start, light) in [
        (Daylight::Day, Light::Day),
        (Daylight::CivilTwilight, Light::Twilight),
        (Daylight::NauticalTwilight, Light::Night),
        (Daylight::AstronomicalTwilight, Light::Night),
        (Daylight::Night, Light::Night),
    ] {
        assert_eq!(lights(&events(at_start, &[])), [(light, 0.0, 24.0)]);
    }
    // A twilight at the start is named by how it ends.
    let dawning = events(Daylight::CivilTwilight, &[(6 * HOUR, Sunrise)]);
    assert_eq!(lights(&dawning)[0], (Light::Dawn, 0.0, 6.0));
    let darkening = events(
        Daylight::CivilTwilight,
        &[(6 * HOUR, CivilDusk), (7 * HOUR, NauticalDusk)],
    );
    assert_eq!(
        lights(&darkening),
        [(Light::Dusk, 0.0, 6.0), (Light::Night, 6.0, 24.0)]
    );
    // The sun sets and rises again without the sky getting dark.
    let white = events(Daylight::Day, &[(11 * HOUR, Sunset), (13 * HOUR, Sunrise)]);
    assert_eq!(
        lights(&white),
        [
            (Light::Day, 0.0, 11.0),
            (Light::Twilight, 11.0, 13.0),
            (Light::Day, 13.0, 24.0)
        ]
    );
}

/// SPEC-0314, criterion 2.
#[test]
fn a_polar_night_twilight_is_neither_dawn_nor_dusk() {
    use SunEventKind::{CivilDawn, CivilDusk};
    let noon = events(
        Daylight::Night,
        &[(11 * HOUR, CivilDawn), (13 * HOUR, CivilDusk)],
    );
    assert_eq!(
        lights(&noon),
        [
            (Light::Night, 0.0, 11.0),
            (Light::Twilight, 11.0, 13.0),
            (Light::Night, 13.0, 24.0)
        ]
    );
}

/// SPEC-0314, criteria 3 and 4.
#[test]
fn bands_with_room_are_named_and_a_long_span_is_not_shaded() {
    use SunEventKind::{CivilDawn, Sunrise};
    let morning = events(
        Daylight::Night,
        &[(HOUR, CivilDawn), (HOUR + HOUR / 4 * 5, Sunrise)],
    );
    let names: Vec<_> = shades(&morning, 0, DAY, WIDTH)
        .iter()
        .map(|shade: &Shade| shade.name)
        .collect();
    // The night is 40 pixels, the dawn 50 and the day the rest.
    assert_eq!(names, ["", "Dawn", "Day"]);
    let night = events(Daylight::Night, &[]);
    let whole = shades(&night, 0, LONGEST, WIDTH);
    assert_eq!(whole[0].name, "Night");
    assert!(shades(&night, 0, LONGEST + 1, WIDTH).is_empty());
}
