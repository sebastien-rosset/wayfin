//! SPEC-0179, criteria 4, 6, 7 and 9: what a track point says about its fix.

use std::borrow::Cow;
use std::collections::BTreeMap;

use proptest::prelude::*;

use super::super::{Item, PointFix, with_tracks, write};
use super::at;
use engine_api::{LoggedPoint, Measured, Path, SourceId, Track, Value};

fn measured(path: &str, value: Value) -> Measured {
    Measured {
        path: Path::new(path).expect("a path"),
        source: SourceId::new("gps1"),
        value,
        selected: true,
    }
}

fn number(path: &str, value: f64) -> Measured {
    measured(path, Value::Number(value))
}

fn code(path: &str, word: &str) -> Measured {
    measured(path, Value::Code(Cow::Owned(word.to_owned())))
}

fn every_value() -> Vec<Measured> {
    vec![
        number("navigation.gnss.antennaAltitude", 12.5),
        number("navigation.magneticVariation", -3.0_f64.to_radians()),
        number("navigation.gnss.geoidalSeparation", -20.0),
        code("navigation.gnss.methodQuality", "GNSS Fix"),
        code("navigation.gnss.fixDimension", "3D"),
        number("navigation.gnss.satellites", 9.0),
        number("navigation.gnss.horizontalDilution", 0.8),
        number("navigation.gnss.verticalDilution", 1.1),
        number("navigation.gnss.positionDilution", 1.4),
        number("navigation.gnss.differentialAge", 2.5),
        number("navigation.gnss.differentialReference", 120.0),
    ]
}

/// The document of a track of one point with these values at its time.
fn document(values: &[Measured]) -> String {
    let track = Track {
        name: "T".to_owned(),
        segments: vec![vec![LoggedPoint {
            position: at(48.0, -4.0),
            time: Some(0),
        }]],
    };
    let fixes = BTreeMap::from([(0, PointFix::of(values))]);
    with_tracks(
        write(&[], &[]),
        &[(
            Item {
                id: None,
                data: track,
            },
            fixes,
        )],
    )
}

/// What is between the tags of the track point.
fn inside(text: &str) -> &str {
    let start = text.find("<trkpt ").expect("a point");
    let start = start + text[start..].find('>').expect("the end of the tag") + 1;
    &text[start..text.find("</trkpt>").expect("the end of the point")]
}

/// The text of an element of the point, if it is there.
fn element<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let body = inside(text).split_once(&format!("<{name}>"))?.1;
    Some(body.split_once(&format!("</{name}>"))?.0)
}

#[test]
fn every_element_is_written_in_the_order_of_gpx() {
    let text = document(&every_value());
    let names: Vec<&str> = inside(&text)
        .split("</")
        .skip(1)
        .filter_map(|part| part.split('>').next())
        .collect();
    assert_eq!(
        names,
        [
            "ele",
            "time",
            "magvar",
            "geoidheight",
            "fix",
            "sat",
            "hdop",
            "vdop",
            "pdop",
            "ageofdgpsdata",
            "dgpsid"
        ]
    );
    for (name, expected) in [
        ("ele", "12.5"),
        ("geoidheight", "-20"),
        ("fix", "3d"),
        ("sat", "9"),
        ("hdop", "0.8"),
        ("vdop", "1.1"),
        ("pdop", "1.4"),
        ("ageofdgpsdata", "2.5"),
        ("dgpsid", "120"),
    ] {
        assert_eq!(element(&text, name), Some(expected), "{name}");
    }
    let magvar: f64 = element(&text, "magvar")
        .expect("magvar")
        .parse()
        .expect("a number");
    assert!((magvar - 357.0).abs() < 1e-9, "{magvar}");
}

#[test]
fn a_point_with_nothing_known_has_its_time_only() {
    let text = document(&[]);
    assert_eq!(inside(&text), "<time>1970-01-01T00:00:00.000Z</time>");
}

// Criterion 6.
#[test]
fn the_fix_is_what_the_method_and_the_dimension_say() {
    let cases: [(&str, [Option<&str>; 3]); 11] = [
        ("no GPS", [Some("none"); 3]),
        ("GNSS Fix", [None, Some("2d"), Some("3d")]),
        ("DGNSS fix", [Some("dgps"); 3]),
        ("RTK fixed integer", [Some("dgps"); 3]),
        ("RTK float", [Some("dgps"); 3]),
        ("Precise GNSS", [Some("pps"); 3]),
        ("Estimated (DR) mode", [None; 3]),
        ("Manual input", [None; 3]),
        ("Simulator mode", [None; 3]),
        ("Error", [None; 3]),
        ("another word", [None; 3]),
    ];
    for (word, expected) in cases {
        for (dimension, expected) in [None, Some("2D"), Some("3D")].into_iter().zip(expected) {
            let mut values = vec![code("navigation.gnss.methodQuality", word)];
            values.extend(dimension.map(|d| code("navigation.gnss.fixDimension", d)));
            let text = document(&values);
            assert_eq!(element(&text, "fix"), expected, "{word} {dimension:?}");
        }
    }
    let text = document(&[code("navigation.gnss.fixDimension", "3D")]);
    assert_eq!(element(&text, "fix"), None, "a dimension alone");
}

// Criterion 7.
#[test]
fn a_value_that_was_not_selected_is_not_written() {
    let mut values = every_value();
    for value in &mut values {
        value.selected = false;
    }
    assert_eq!(PointFix::of(&values), PointFix::default());
    // The selected one wins, wherever it is in the list.
    values.push(number("navigation.gnss.satellites", 7.0));
    assert_eq!(element(&document(&values), "sat"), Some("7"));
}

// Criterion 9.
#[test]
fn a_value_that_gpx_cannot_hold_is_left_out() {
    for (path, name, value) in [
        ("navigation.gnss.antennaAltitude", "ele", f64::NAN),
        (
            "navigation.gnss.geoidalSeparation",
            "geoidheight",
            f64::INFINITY,
        ),
        ("navigation.magneticVariation", "magvar", f64::NAN),
        ("navigation.gnss.horizontalDilution", "hdop", f64::INFINITY),
        ("navigation.gnss.satellites", "sat", 7.5),
        ("navigation.gnss.satellites", "sat", -1.0),
        ("navigation.gnss.differentialReference", "dgpsid", 1024.0),
        ("navigation.gnss.differentialReference", "dgpsid", -1.0),
        ("navigation.gnss.differentialReference", "dgpsid", 1.5),
    ] {
        let text = document(&[number(path, value)]);
        assert_eq!(element(&text, name), None, "{path} {value}");
    }
    let text = document(&[number("navigation.gnss.differentialReference", 1023.0)]);
    assert_eq!(element(&text, "dgpsid"), Some("1023"));
}

proptest! {
    // Criteria 4 and 9: whatever was kept, the numbers that GPX restricts are within its limits.
    #[test]
    fn any_variation_is_written_within_the_degrees_of_gpx(radians in any::<f64>()) {
        let text = document(&[number("navigation.magneticVariation", radians)]);
        if let Some(written) = element(&text, "magvar") {
            let degrees: f64 = written.parse().expect("a number");
            prop_assert!((0.0..360.0).contains(&degrees), "{}", written);
            prop_assert!(!written.contains('e'), "{}", written);
        }
    }
}
