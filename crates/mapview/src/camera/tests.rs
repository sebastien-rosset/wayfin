//! SPEC-0290, criteria 1 to 3.

#![allow(clippy::unwrap_used, clippy::float_cmp)]

use engine_api::Position;
use proptest::prelude::*;

use super::Camera;

fn place(latitude: f64, longitude: f64) -> Position {
    Position::from_degrees(latitude, longitude).unwrap()
}

fn near(a: (f64, f64), b: (f64, f64)) -> bool {
    (a.0 - b.0).abs() < 1e-6 && (a.1 - b.1).abs() < 1e-6
}

/// Criterion 1.
#[test]
fn a_new_camera_fills_the_screen_and_goes_no_further_out() {
    let mut camera = Camera::new(400, 800);
    assert_eq!(camera.size(), 800.0);
    camera.zoom(0.01, (200.0, 400.0));
    assert_eq!(camera.size(), 800.0);
    camera.pan(0.0, 5000.0);
    // The top of the world is at the top of the screen.
    assert!(near(
        camera.screen(place(85.051_128_779_806_59, 0.0)),
        (200.0, 0.0)
    ));
    camera.zoom(1e12, (200.0, 400.0));
    assert_eq!(camera.size(), Camera::CLOSEST);
    let before = camera.clone();
    camera.pan(f64::NAN, 1.0);
    camera.zoom(f64::INFINITY, (0.0, 0.0));
    camera.zoom(2.0, (f64::NAN, 0.0));
    camera.zoom(-1.0, (0.0, 0.0));
    assert_eq!(camera, before);
}

/// Criterion 1.
#[test]
fn a_new_size_keeps_the_middle_and_stays_full() {
    let mut camera = Camera::new(400, 800);
    // Away from where a new camera starts.
    camera.zoom(8.0, (200.0, 400.0));
    camera.pan(300.0, 100.0);
    let middle = camera.position((200.0, 400.0)).unwrap();
    camera.resize(1600, 900);
    assert!(near(camera.screen(middle), (800.0, 450.0)));
    // A screen wider than the world is across makes it wider.
    let mut camera = Camera::new(400, 800);
    camera.resize(1600, 900);
    assert_eq!(camera.size(), 1600.0);
}

/// Criterion 2.
#[test]
fn a_drag_takes_the_map_with_it_around_the_world() {
    let mut camera = Camera::new(1000, 1000);
    camera.zoom(4.0, (500.0, 500.0));
    camera.pan(100.0, 0.0);
    assert!(near(camera.screen(place(0.0, 0.0)), (600.0, 500.0)));
    // A whole turn of the world comes back.
    let before = camera.screen(place(10.0, 20.0));
    camera.pan(camera.size(), 0.0);
    assert!(near(camera.screen(place(10.0, 20.0)), before));
}

/// Criterion 3.
#[test]
fn the_area_holds_the_screen_across_180_degrees() {
    let mut camera = Camera::new(1000, 1000);
    camera.zoom(8.0, (500.0, 500.0));
    // Half a turn: 180° is in the middle.
    camera.pan(camera.size() / 2.0, 0.0);
    let area = camera.area();
    assert!((area.west - 157.5).abs() < 1e-9, "{area:?}");
    assert!((area.east + 157.5).abs() < 1e-9, "{area:?}");
    assert!(area.south < 0.0 && area.north > 0.0);
    let whole = Camera::new(800, 400).area();
    assert_eq!((whole.west, whole.east), (-180.0, 180.0));
}

/// Criterion 3.
#[test]
fn the_level_is_the_coarsest_whose_coast_is_within_a_pixel() {
    let mut camera = Camera::new(900, 900);
    for (size, level) in [
        (900.0, 0),
        (7200.0, 0),
        (7300.0, 1),
        (72_000.0, 1),
        (73_000.0, 2),
    ] {
        camera.zoom(size / camera.size(), (450.0, 450.0));
        assert_eq!(camera.level(), level, "{size}");
    }
}

proptest! {
    /// Criterion 2.
    #[test]
    fn a_zoom_keeps_the_place_under_its_point(
        x in 0.0..800.0_f64, y in 0.0..600.0_f64, factor in 1.0..50.0_f64,
    ) {
        let mut camera = Camera::new(800, 600);
        camera.zoom(3.0, (400.0, 300.0));
        let under = camera.position((x, y)).unwrap();
        camera.zoom(factor, (x, y));
        let now = camera.screen(under);
        prop_assert!((now.0 - x).abs() < 1e-3 && (now.1 - y).abs() < 1e-3, "{now:?}");
    }
}

mod turning;
