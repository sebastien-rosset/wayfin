//! SPEC-0318.

use engine_api::{
    ChartPicture, Daylight, LightArea, Palette, PictureShape, Position, SunEventKind, ZoneChange,
    ZoneLabel, ZoneMap,
};

use super::*;

fn at(latitude: f64, longitude: f64) -> Position {
    Position::from_degrees(latitude, longitude).expect("position")
}

fn texts(shapes: &[PictureShape]) -> Vec<&str> {
    shapes
        .iter()
        .filter_map(|shape| match shape {
            PictureShape::Text { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

fn box_of(south: f64, north: f64, west: f64, east: f64) -> Vec<Position> {
    vec![
        at(south, west),
        at(south, east),
        at(north, east),
        at(north, west),
        at(south, west),
    ]
}

/// 2027-01-15T12:00:00Z.
const NOON: i64 = 1_800_014_400_000;

/// Criterion 3.
#[test]
fn a_label_gives_the_time_there_the_offset_and_the_difference() {
    let label = ZoneLabel {
        at: at(48.0, 2.0),
        zone: "Europe/Paris".to_owned(),
        offset: 3600,
        sea: false,
    };
    let found = words(&label, NOON, 0);
    assert_eq!(found.time, "13:00");
    assert_eq!(found.offset, "UTC+1 · +1 h");
    assert_eq!(difference(3600, 3600), "as the boat");
    assert_eq!(difference(-1800, 3600), "−1:30");
}

/// Criteria 3 and 8.
#[test]
fn the_zone_layer_draws_lines_sea_and_labels() {
    let camera = Camera::new(800, 600);
    let map = ZoneMap {
        lines: vec![vec![at(0.0, 0.0), at(10.0, 0.0)]],
        sea: vec![vec![box_of(-10.0, 10.0, 20.0, 40.0)]],
        labels: Vec::new(),
        credit: "ODbL".to_owned(),
    };
    let words = [ZoneWords {
        at: at(0.0, 0.0),
        time: "13:00".to_owned(),
        offset: "UTC+1".to_owned(),
    }];
    let shapes = zone_shapes(&camera, &map, &words, &[], Palette::Day, 1.0);
    assert!(
        shapes
            .iter()
            .any(|s| matches!(s, PictureShape::Fill { cover, .. } if *cover < 0.2))
    );
    assert!(
        shapes
            .iter()
            .any(|s| matches!(s, PictureShape::Stroke { segments, .. } if !segments.is_empty()))
    );
    assert_eq!(texts(&shapes), ["13:00", "UTC+1"]);
    assert_eq!(everywhere(&camera, &map), None);
}

/// Criterion 3.
#[test]
fn with_no_line_in_view_one_note_says_the_offset() {
    let camera = Camera::new(800, 600);
    let label = |offset| ZoneLabel {
        at: at(0.0, 0.0),
        zone: "Etc/GMT".to_owned(),
        offset,
        sea: true,
    };
    let map = ZoneMap {
        labels: vec![label(-28_800)],
        ..ZoneMap::default()
    };
    assert_eq!(
        everywhere(&camera, &map).as_deref(),
        Some("UTC-8 everywhere in view")
    );
}

/// Criterion 4.
#[test]
fn darker_light_is_shaded_over_lighter_and_boundaries_are_named() {
    let camera = Camera::new(800, 600);
    let area = |inside, west: f64| LightArea {
        inside,
        rings: vec![box_of(-40.0, 40.0, west, 150.0)],
        dusk: vec![vec![at(-40.0, west), at(40.0, west)]],
        dawn: vec![vec![at(-40.0, 150.0), at(40.0, 150.0)]],
    };
    let areas = [
        area(Daylight::CivilTwilight, 20.0),
        area(Daylight::NauticalTwilight, 60.0),
    ];
    let shapes = light_shapes(&camera, &areas, Palette::Day, 1.0);
    let fills = shapes
        .iter()
        .filter(|s| matches!(s, PictureShape::Fill { cover, .. } if *cover > 0.0 && *cover < 0.5))
        .count();
    assert_eq!(fills, 2);
    let words = texts(&shapes);
    assert!(
        words.contains(&"dusk") && words.contains(&"dawn"),
        "{words:?}"
    );
    assert!(!all_day(&camera, &areas));
    assert!(all_day(&camera, &[]));
}

/// Criteria 2 and 5.
#[test]
fn layers_go_over_land_and_under_names() {
    let fill = PictureShape::Fill {
        rings: Vec::new(),
        colour: [1, 2, 3],
        cover: 1.0,
        soft: false,
    };
    let name = PictureShape::Text {
        at: (0.0, 0.0),
        text: "Brest".to_owned(),
        size: 13.0,
        colour: [0, 0, 0],
        across: engine_api::TextAcross::Centre,
        down: engine_api::TextDown::Centre,
        face: engine_api::TextFace::Regular,
        turn: 0.0,
    };
    let layer = PictureShape::Stroke {
        segments: vec![[(0.0, 0.0), (1.0, 1.0)]],
        width: 1.0,
        colour: [0, 0, 0],
    };
    let mut picture = ChartPicture {
        shapes: vec![fill.clone(), name.clone()],
        ..ChartPicture::default()
    };
    put_over(&mut picture, Vec::new());
    assert_eq!(picture.shapes, [fill.clone(), name.clone()]);
    put_over(&mut picture, vec![layer.clone()]);
    assert_eq!(picture.shapes, [fill, layer, name]);
}

/// Criterion 9.
#[test]
fn a_card_says_the_zone_and_the_light() {
    let change = ZoneChange {
        // 2027-03-28T01:00:00Z.
        time: 1_806_195_600_000,
        before: 3600,
        after: 7200,
    };
    assert_eq!(
        zone_card("Europe/Paris", NOON, 3600, 0, Some(change)),
        [
            "Europe/Paris",
            "13:00 · UTC+1 · +1 h",
            "Changes to UTC+2 on 28 Mar at 02:00",
        ]
    );
    assert_eq!(
        zone_card("Etc/GMT-1", NOON, 3600, 3600, None)[0],
        "Open sea, nautical zone"
    );
    let sunset = |time| Some((SunEventKind::Sunset, time, 3600));
    assert_eq!(
        light_card(Daylight::Day, NOON, 3600, sunset(NOON + 3_600_000)),
        ["Day", "Sunset at 14:00"]
    );
    // Another day is said, and the event has the clock of its own time.
    assert_eq!(
        light_card(Daylight::Day, NOON, 0, sunset(NOON + 86_400_000)),
        ["Day", "Sunset at 13:00 on 16 Jan"]
    );
}

/// Criterion 3: a label does not lie on a name of the map.
#[test]
fn a_label_moves_off_a_name() {
    let camera = Camera::new(800, 600);
    let words = [ZoneWords {
        at: at(0.0, 0.0),
        time: "13:00".to_owned(),
        offset: "UTC+1".to_owned(),
    }];
    let map = ZoneMap::default();
    let name = camera.screen(at(0.0, 0.0));
    let shapes = zone_shapes(&camera, &map, &words, &[name], Palette::Day, 1.0);
    assert!(matches!(shapes.first(), Some(PictureShape::Text { at, .. }) if at.1 > name.1 + 30.0));
}
