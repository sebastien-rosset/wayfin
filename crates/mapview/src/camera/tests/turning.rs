//! SPEC-0320, criteria 1 and 2.

use engine_api::{Palette, PictureShape, WorldMap};
use proptest::prelude::*;

use super::super::Camera;
use super::{near, place};
use crate::world_picture;

fn zoomed() -> Camera {
    let mut camera = Camera::new(1000, 600);
    camera.zoom(8.0, (500.0, 300.0));
    camera
}

/// Criterion 1.
#[test]
fn a_turn_takes_north_round_and_holds_its_point() {
    let mut camera = zoomed();
    let north = place(1.0, 0.0);
    assert_eq!(camera.bearing(), 0.0);
    assert!(camera.screen(north).1 < 300.0);
    // The map goes a quarter turn clockwise: north is to the right and west is up.
    camera.turn(90.0, (500.0, 300.0));
    assert!((camera.bearing() - 270.0).abs() < 1e-9);
    let at = camera.screen(north);
    assert!(at.0 > 500.0 && (at.1 - 300.0).abs() < 1e-6, "{at:?}");
    let under = camera.position((700.0, 100.0)).unwrap();
    camera.turn(37.0, (700.0, 100.0));
    assert!(near(camera.screen(under), (700.0, 100.0)));
    camera.zoom(3.0, (700.0, 100.0));
    assert!(near(camera.screen(under), (700.0, 100.0)));
    camera.pan(-20.0, 30.0);
    assert!(near(camera.screen(under), (680.0, 130.0)));
    let before = camera.clone();
    camera.turn(f64::NAN, (0.0, 0.0));
    camera.turn(10.0, (f64::INFINITY, 0.0));
    assert_eq!(camera, before);
}

/// Criterion 2.
#[test]
fn a_turned_map_has_no_blank_beyond_a_pole() {
    let mut camera = Camera::new(1000, 600);
    assert_eq!(camera.size(), 1000.0);
    camera.turn(90.0, (500.0, 300.0));
    // The screen's long side now lies from pole to pole.
    assert!((camera.size() - 1000.0).abs() < 1e-9);
    camera.turn(-45.0, (500.0, 300.0));
    let across = 1600.0 / 2.0_f64.sqrt();
    assert!((camera.size() - across).abs() < 1e-9, "{}", camera.size());
    camera.pan(0.0, 1e6);
    camera.pan(1e6, 0.0);
    for corner in [(0.0, 0.0), (1000.0, 0.0), (0.0, 600.0), (1000.0, 600.0)] {
        let inside = (corner.0 * 0.999 + 0.5, corner.1 * 0.999 + 0.3);
        assert!(camera.position(inside).is_some(), "{corner:?}");
    }
}

/// Criterion 2.
#[test]
fn land_that_only_the_turned_screen_shows_is_drawn() {
    let mut camera = zoomed();
    // A quarter turn: the screen is now 600 across the world and 1000 from north to south.
    camera.turn(90.0, (500.0, 300.0));
    let south = camera.position((950.0, 300.0)).unwrap();
    assert!(south.latitude_degrees() < -10.0, "{south:?}");
    let (latitude, longitude) = (south.latitude_degrees(), south.longitude_degrees());
    let map = WorldMap {
        land: vec![vec![
            place(latitude, longitude),
            place(latitude, longitude + 1.0),
            place(latitude + 1.0, longitude + 1.0),
        ]],
        ..WorldMap::default()
    };
    let picture = world_picture(&map, &camera, Palette::Day, 1.0);
    assert!(matches!(
        picture.shapes.as_slice(),
        [PictureShape::Fill { .. }]
    ));
}

proptest! {
    /// Criteria 1 and 2.
    #[test]
    fn the_area_holds_every_point_of_a_turned_screen(
        degrees in -720.0..720.0_f64, x in 0.0..800.0_f64, y in 0.0..600.0_f64,
    ) {
        let mut camera = Camera::new(800, 600);
        camera.zoom(12.0, (400.0, 300.0));
        camera.turn(degrees, (400.0, 300.0));
        prop_assert!((0.0..360.0).contains(&camera.bearing()));
        let area = camera.area();
        let here = camera.position((x, y)).unwrap();
        prop_assert!(here.latitude_degrees() <= area.north + 1e-6);
        prop_assert!(here.latitude_degrees() >= area.south - 1e-6);
        prop_assert!(here.longitude_degrees() >= area.west - 1e-6);
        prop_assert!(here.longitude_degrees() <= area.east + 1e-6);
    }
}
