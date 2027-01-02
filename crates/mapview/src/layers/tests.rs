//! SPEC-0318.

use engine_api::{
    ChartPicture, Daylight, LightArea, Palette, PictureShape, Position, SunEventKind, TextDown,
    ZoneChange, ZoneLabel, ZoneMap,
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

/// A screen that shows 22.5 degrees of longitude on each side of the meridian of Greenwich.
fn close() -> Camera {
    let mut camera = Camera::new(800, 600);
    camera.zoom(8.0, (400.0, 300.0));
    camera
}

fn one_line(from: Position, to: Position) -> ZoneMap {
    ZoneMap {
        lines: vec![vec![from, to]],
        ..ZoneMap::default()
    }
}

fn said(at: Position) -> ZoneWords {
    ZoneWords {
        at,
        time: "13:00".to_owned(),
        offset: "UTC+1".to_owned(),
    }
}

/// Criterion 3: what is off the screen is not drawn.
#[test]
fn only_the_lines_and_labels_on_the_screen_are_drawn() {
    let camera = close();
    for (from, to) in [
        // Right of it, left of it, above it and below it.
        (at(0.0, 30.0), at(1.0, 31.0)),
        (at(0.0, -31.0), at(1.0, -30.0)),
        (at(40.0, 0.0), at(41.0, 1.0)),
        (at(-41.0, 0.0), at(-40.0, 1.0)),
    ] {
        let map = one_line(from, to);
        let words = [said(from)];
        let shapes = zone_shapes(&camera, &map, &words, &[], Palette::Day, 1.0);
        assert_eq!(shapes, Vec::new(), "{from:?}");
    }
    let (from, to) = (at(0.0, 0.0), at(5.0, 30.0));
    let shapes = zone_shapes(&camera, &one_line(from, to), &[], &[], Palette::Day, 2.0);
    let [
        PictureShape::Stroke {
            segments, width, ..
        },
    ] = shapes.as_slice()
    else {
        panic!("{shapes:?}");
    };
    assert_eq!(*width, 3.0);
    assert_eq!(segments, &[[camera.screen(from), camera.screen(to)]]);
    let map = ZoneMap {
        labels: vec![ZoneLabel {
            at: from,
            zone: "Etc/GMT".to_owned(),
            offset: 0,
            sea: true,
        }],
        ..one_line(from, to)
    };
    // A line in view: no note.
    assert_eq!(everywhere(&camera, &map), None);
}

/// Criterion 3: two offsets in view are not one note.
#[test]
fn two_offsets_are_not_said_as_one() {
    let label = |offset| ZoneLabel {
        at: at(0.0, 0.0),
        zone: "Etc/GMT".to_owned(),
        offset,
        sea: true,
    };
    let map = ZoneMap {
        labels: vec![label(0), label(3600)],
        ..ZoneMap::default()
    };
    assert_eq!(everywhere(&close(), &map), None);
}

/// Criterion 3: where the words of a label are, and how they make room.
#[test]
fn a_label_makes_room_down_then_up() {
    let camera = close();
    let here = camera.screen(at(0.0, 0.0));
    let placed_at = |names: &[(f64, f64)]| {
        let words = [said(at(0.0, 0.0))];
        let shapes = zone_shapes(
            &camera,
            &ZoneMap::default(),
            &words,
            names,
            Palette::Day,
            2.0,
        );
        match shapes.as_slice() {
            [
                PictureShape::Text { at, size, down, .. },
                PictureShape::Text {
                    at: below,
                    size: small,
                    down: other,
                    ..
                },
            ] => {
                assert_eq!((*size, *small), (30.0, 22.0));
                assert_eq!((*down, *other), (TextDown::Bottom, TextDown::Top));
                assert_eq!(at, below);
                Some((at.0 - here.0, at.1 - here.1))
            }
            [] => None,
            other => panic!("{other:?}"),
        }
    };
    let name = |x: f64, y: f64| (here.0 + x, here.1 + y);
    assert_eq!(placed_at(&[]), Some((0.0, 0.0)));
    // Near across and down, on either side.
    for (x, y) in [(179.0, 0.0), (-179.0, 0.0), (0.0, 59.0), (0.0, -59.0)] {
        assert_ne!(placed_at(&[name(x, y)]), Some((0.0, 0.0)), "{x} {y}");
    }
    for (x, y) in [(181.0, 0.0), (-181.0, 0.0), (0.0, 61.0), (0.0, -61.0)] {
        assert_eq!(placed_at(&[name(x, y)]), Some((0.0, 0.0)), "{x} {y}");
    }
    let mut names = vec![name(0.0, 0.0)];
    for down in [72.0, -72.0, 144.0, -144.0] {
        assert_eq!(placed_at(&names), Some((0.0, down)));
        names.push(name(0.0, down));
    }
    assert_eq!(placed_at(&names), None);
}

/// Criterion 4: the boundary's name is at its own height, and nothing is drawn of no boundary.
#[test]
fn a_boundary_is_named_at_its_height_of_the_screen() {
    let camera = close();
    let upright = |x: f64| -> Vec<Position> {
        (0..=60)
            .map(|row| {
                camera
                    .position((x, f64::from(row) * 10.0))
                    .expect("on the world")
            })
            .collect()
    };
    let area = |dusk: f64, dawn: Option<f64>| LightArea {
        inside: Daylight::Night,
        rings: Vec::new(),
        dusk: vec![upright(dusk)],
        dawn: dawn.map(upright).into_iter().collect(),
    };
    let shapes = light_shapes(
        &camera,
        &[area(100.0, None), area(200.0, Some(300.0))],
        Palette::Day,
        2.0,
    );
    let names: Vec<(&str, f64, f64, f64)> = shapes
        .iter()
        .filter_map(|shape| match shape {
            PictureShape::Text { text, at, size, .. } => {
                Some((text.as_str(), at.0.round(), at.1.round(), *size))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        names,
        [
            ("dusk", 100.0, 150.0, 22.0),
            ("dusk", 200.0, 240.0, 22.0),
            ("dawn", 300.0, 240.0, 22.0),
        ]
    );
    let strokes: Vec<f64> = shapes
        .iter()
        .filter_map(|shape| match shape {
            PictureShape::Stroke { width, .. } => Some(*width),
            _ => None,
        })
        .collect();
    assert_eq!(strokes, [2.0, 2.0, 2.0]);
    assert!(
        !shapes
            .iter()
            .any(|shape| matches!(shape, PictureShape::Fill { .. }))
    );
}

#[test]
fn a_point_is_inside_a_slanted_ring_or_not() {
    // From (100, 50): 400 across the top, then down to a point at (100, 450).
    let ring = vec![(100.0, 50.0), (500.0, 50.0), (100.0, 450.0), (100.0, 50.0)];
    let hole = vec![
        (150.0, 100.0),
        (200.0, 100.0),
        (200.0, 150.0),
        (150.0, 150.0),
        (150.0, 100.0),
    ];
    let rings = [ring, hole];
    for row in 0..50 {
        for column in 0..60 {
            let (x, y) = (f64::from(column) * 10.0 + 3.0, f64::from(row) * 10.0 + 4.0);
            let in_triangle = x > 100.0 && y > 50.0 && x + y < 550.0;
            let in_hole = (150.0..200.0).contains(&x) && (100.0..150.0).contains(&y);
            assert_eq!(inside(&rings, (x, y)), in_triangle && !in_hole, "{x} {y}");
        }
    }
}

/// Criterion 4: darkness anywhere on the screen, or a boundary across it.
#[test]
fn any_darkness_in_view_is_not_all_day() {
    let camera = close();
    let spot = |x: f64, y: f64| -> Vec<Position> {
        [
            (x - 9.0, y - 9.0),
            (x + 9.0, y - 9.0),
            (x + 9.0, y + 9.0),
            (x - 9.0, y + 9.0),
            (x - 9.0, y - 9.0),
        ]
        .into_iter()
        .map(|point| camera.position(point).expect("on the world"))
        .collect()
    };
    let area = |ring: Vec<Position>| {
        [LightArea {
            inside: Daylight::CivilTwilight,
            rings: vec![ring],
            dusk: Vec::new(),
            dawn: Vec::new(),
        }]
    };
    for (x, y) in [
        (300.0, 225.0),
        (700.0, 525.0),
        (100.0, 75.0),
        (500.0, 450.0),
    ] {
        assert!(!all_day(&camera, &area(spot(x, y))), "{x} {y}");
    }
    // Between the places that are looked at.
    assert!(all_day(&camera, &area(spot(350.0, 262.0))));
    let lined = [LightArea {
        inside: Daylight::CivilTwilight,
        rings: Vec::new(),
        dusk: Vec::new(),
        dawn: vec![vec![at(0.0, 0.0), at(5.0, 5.0)]],
    }];
    assert!(!all_day(&camera, &lined));
}

#[test]
fn the_places_of_the_words_of_a_picture() {
    let picture = ChartPicture {
        shapes: vec![
            PictureShape::Stroke {
                segments: Vec::new(),
                width: 1.0,
                colour: [0, 0, 0],
            },
            text((3.0, 4.0), "Brest", 13.0, [0, 0, 0], TextDown::Centre),
        ],
        ..ChartPicture::default()
    };
    assert_eq!(written(&picture), [(3.0, 4.0)]);
}
