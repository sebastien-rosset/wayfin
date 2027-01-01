//! SPEC-0290, criteria 4 and 5.

#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use engine_api::{Palette, PictureShape, PlaceName, Position, WorldMap};

use super::world_picture;
use crate::Camera;

fn place(latitude: f64, longitude: f64) -> Position {
    Position::from_degrees(latitude, longitude).unwrap()
}

fn square(west: f64, south: f64, side: f64) -> Vec<Position> {
    vec![
        place(south, west),
        place(south, west + side),
        place(south + side, west + side),
        place(south + side, west),
    ]
}

fn rings(shape: &PictureShape) -> &[Vec<(f64, f64)>] {
    match shape {
        PictureShape::Fill { rings, .. } => rings,
        other => panic!("not a fill: {other:?}"),
    }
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

fn named(name: &str, latitude: f64, longitude: f64, rank: u8) -> PlaceName {
    PlaceName {
        name: name.to_owned(),
        position: place(latitude, longitude),
        rank,
    }
}

/// Criterion 4.
#[test]
fn land_is_over_the_water_and_lakes_over_the_land() {
    let map = WorldMap {
        land: vec![square(0.0, 0.0, 20.0)],
        lakes: vec![square(5.0, 5.0, 5.0)],
        ..WorldMap::default()
    };
    let camera = Camera::new(720, 720);
    let picture = world_picture(&map, &camera, Palette::Day, 1.0);
    assert_eq!((picture.width, picture.height), (720, 720));
    assert_eq!(picture.shapes.len(), 2);
    assert_eq!(rings(&picture.shapes[0])[0].len(), 4);
    let corner = rings(&picture.shapes[0])[0][0];
    let at = camera.screen(place(0.0, 0.0));
    assert!((corner.0 - at.0).abs() < 1e-9 && (corner.1 - at.1).abs() < 1e-9);
    assert_eq!(rings(&picture.shapes[1]).len(), 1);
    let night = world_picture(&map, &camera, Palette::Night, 1.0);
    assert_ne!(night.background, picture.background);
}

/// Criterion 4.
#[test]
fn both_sides_of_180_degrees_are_drawn_and_what_is_off_the_screen_is_not() {
    let mut camera = Camera::new(1000, 1000);
    camera.zoom(8.0, (500.0, 500.0));
    camera.pan(camera.size() / 2.0, 0.0);
    let map = WorldMap {
        land: vec![
            square(170.0, 0.0, 5.0),
            square(-175.0, 0.0, 5.0),
            square(0.0, 0.0, 5.0),
        ],
        ..WorldMap::default()
    };
    let picture = world_picture(&map, &camera, Palette::Day, 1.0);
    let land = rings(&picture.shapes[0]);
    assert_eq!(land.len(), 2);
    assert!(land[0][0].0 < 500.0 && land[1][0].0 > 500.0, "{land:?}");
}

/// Criterion 5.
#[test]
fn names_are_written_the_important_first_and_never_over_one_another() {
    let map = WorldMap {
        names: vec![
            named("Capital", 10.0, 10.0, 0),
            named("Village", 10.0, 10.1, 5),
            named("Elsewhere", -40.0, -40.0, 3),
        ],
        ..WorldMap::default()
    };
    let picture = world_picture(&map, &Camera::new(720, 720), Palette::Day, 2.0);
    assert_eq!(texts(&picture.shapes), ["Capital", "Elsewhere"]);
    assert!(picture.shapes.iter().all(|shape| match shape {
        PictureShape::Text { size, .. } => *size == 26.0,
        _ => true,
    }));
}
