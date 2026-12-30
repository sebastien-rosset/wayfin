//! SPEC-0179, criteria 12 to 14: the boat's values in the extensions of a track point.

use std::collections::BTreeMap;

use engine_api::{LoggedPoint, Measured, Path, SourceId, Track, Value};
use geodesy::Position;

use super::super::{Item, PointFix, VALUE_PATHS, with_tracks, write};

fn number(path: &str, value: f64) -> Measured {
    Measured {
        path: Path::new(path).expect("a path"),
        source: SourceId::new("a"),
        value: Value::Number(value),
        selected: true,
    }
}

/// The content of the one point of a track with these values at its time.
fn point(values: &[Measured]) -> String {
    let track = Track {
        name: "T".to_owned(),
        segments: vec![vec![LoggedPoint {
            position: Position::from_degrees(48.0, -4.0).expect("a position"),
            time: Some(0),
        }]],
    };
    let fixes = BTreeMap::from([(0, PointFix::of(values))]);
    let text = with_tracks(
        write(&[], &[]),
        &[(
            Item {
                id: None,
                data: track,
            },
            fixes,
        )],
    );
    assert!(
        text.contains(r#"xmlns:gpxtpx="http://www.garmin.com/xmlschemas/TrackPointExtension/v2""#)
    );
    let start = text.find("<trkpt ").expect("a point");
    let start = start + text[start..].find('>').expect("the end of the tag") + 1;
    text[start..text.find("</trkpt>").expect("the end")].to_owned()
}

fn every_value() -> Vec<Measured> {
    vec![
        number("environment.outside.temperature", 288.15),
        number("environment.water.temperature", 285.65),
        number("environment.depth.belowTransducer", 12.345),
        number("navigation.speedOverGround", 3.087),
        number("navigation.courseOverGroundTrue", std::f64::consts::PI),
        number("navigation.speedThroughWater", 2.5),
        number("navigation.headingTrue", -std::f64::consts::FRAC_PI_2),
        number("navigation.headingMagnetic", 6.2829),
        number("environment.wind.speedApparent", 7.0),
        number("environment.wind.angleApparent", -0.5),
        number("environment.wind.speedTrue", 5.0),
        number("environment.wind.angleTrueWater", 4.0),
        number("navigation.courseRhumbline.crossTrackError", -18.52),
    ]
}

#[test]
fn every_value_is_written_garmins_first_and_converted() {
    let values = every_value();
    let named: Vec<&str> = values.iter().map(|v| v.path.as_str()).collect();
    assert_eq!(named, VALUE_PATHS);
    assert_eq!(
        point(&values),
        "<time>1970-01-01T00:00:00.000Z</time><extensions><gpxtpx:TrackPointExtension>\
         <gpxtpx:atemp>15</gpxtpx:atemp><gpxtpx:wtemp>12.5</gpxtpx:wtemp>\
         <gpxtpx:depth>12.35</gpxtpx:depth><gpxtpx:speed>3.09</gpxtpx:speed>\
         <gpxtpx:course>180</gpxtpx:course></gpxtpx:TrackPointExtension>\
         <x:speedThroughWater>2.5</x:speedThroughWater><x:headingTrue>270</x:headingTrue>\
         <x:headingMagnetic>0</x:headingMagnetic><x:apparentWindSpeed>7</x:apparentWindSpeed>\
         <x:apparentWindAngle>-28.6</x:apparentWindAngle><x:trueWindSpeed>5</x:trueWindSpeed>\
         <x:trueWindAngle>-130.8</x:trueWindAngle><x:crossTrackError>-18.52</x:crossTrackError>\
         </extensions>"
    );
}

#[test]
fn only_what_is_known_is_written() {
    assert!(!point(&[]).contains("extensions"));
    let ours = point(&[number("navigation.speedThroughWater", 1.0)]);
    assert!(ours.contains("<extensions><x:speedThroughWater>1</x:speedThroughWater></extensions>"));
    let mut unselected = every_value();
    for value in &mut unselected {
        value.selected = false;
    }
    assert!(!point(&unselected).contains("extensions"));
}

#[test]
fn what_cannot_be_written_is_left_out() {
    let text = point(&[
        number("navigation.speedOverGround", -1.0),
        number("environment.depth.belowTransducer", f64::NAN),
        number("navigation.courseOverGroundTrue", f64::INFINITY),
        number("environment.water.temperature", f64::MAX),
    ]);
    assert!(!text.contains("speed") && !text.contains("depth") && !text.contains("course"));
}
