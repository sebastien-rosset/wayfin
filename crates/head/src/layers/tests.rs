//! SPEC-0318, criteria 1, 2, 6, 7 and 9.

#![allow(clippy::unwrap_used)]

use std::rc::Rc;

use engine_api::ChartPicture;
use mapview::Camera;

use super::*;

/// 2027-01-15T12:00:00Z.
const NOON: i64 = 1_800_014_400_000;

fn layers(name: &str) -> (Layers, Clock) {
    let data = std::env::temp_dir().join(format!("layers-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    std::fs::create_dir_all(&data).unwrap();
    let clock = Clock(Rc::new(engine::local_times(&data).unwrap()));
    (Layers::new(&data, Some(clock.clone())), clock)
}

/// A screen over the English Channel.
fn channel() -> Camera {
    let mut camera = Camera::new(800, 600);
    let middle = camera.screen(Position::from_degrees(50.0, -1.0).unwrap());
    camera.zoom(40.0, middle);
    camera.pan(
        400.0 - camera.screen(Position::from_degrees(50.0, -1.0).unwrap()).0,
        300.0 - camera.screen(Position::from_degrees(50.0, -1.0).unwrap()).1,
    );
    camera
}

#[test]
fn the_layers_are_off_at_start_and_then_nothing_is_added() {
    let (mut layers, _) = layers("off");
    assert!(!layers.zones && !layers.light);
    let camera = channel();
    layers.read(&camera.area(), Some(NOON));
    let mut picture = ChartPicture::default();
    layers.draw(&mut picture, &camera, 1.0);
    assert_eq!(picture, ChartPicture::default());
    assert_eq!((layers.note(&camera).as_str(), layers.credit()), ("", ""));
}

#[test]
fn a_layer_that_is_on_follows_the_view_time_and_says_why_without_a_date() {
    let (mut layers, _) = layers("time");
    let camera = channel();
    layers.zones = true;
    layers.light = true;
    assert!(!layers.read(&camera.area(), None));
    assert_eq!(layers.note(&camera), "The date is not known");
    let mut picture = ChartPicture::default();
    layers.draw(&mut picture, &camera, 1.0);
    assert!(picture.shapes.is_empty());

    assert!(layers.read(&camera.area(), Some(NOON)));
    layers.draw(&mut picture, &camera, 1.0);
    let noon = picture.shapes.clone();
    assert!(!noon.is_empty());
    assert!(layers.credit().contains("ODbL"));
    // Nothing changes within a minute of the view time; the next one is written anew.
    assert!(!layers.read(&camera.area(), Some(NOON + 1_000)));
    assert!(layers.read(&camera.area(), Some(NOON + 60_000)));
    // At midnight there is another picture.
    assert!(layers.read(&camera.area(), Some(NOON + 12 * 3_600_000)));
    let mut picture = ChartPicture::default();
    layers.draw(&mut picture, &camera, 1.0);
    assert_ne!(picture.shapes, noon);
}

#[test]
fn a_tapped_place_has_a_card_whose_zone_can_be_the_boats_clock() {
    let (mut layers, clock) = layers("card");
    let camera = channel();
    layers.zones = true;
    layers.light = true;
    layers.read(&camera.area(), Some(NOON));
    assert_eq!(layers.card(), Card::default());
    layers.tap(Some(Position::from_degrees(48.38, -4.49).unwrap()));
    let card = layers.card();
    assert_eq!(card.zone.as_deref(), Some("Europe/Paris"));
    assert!(
        card.lines
            .iter()
            .any(|line| line.starts_with("13:00 · UTC+1")),
        "{card:?}"
    );
    assert!(card.lines.iter().any(|line| line == "Day"), "{card:?}");
    clock.set_display_zone("Europe/Paris").unwrap();
    assert_eq!(clock.display_zone().zone.as_deref(), Some("Europe/Paris"));
    assert!(
        layers
            .card()
            .lines
            .iter()
            .any(|line| line.ends_with("as the boat"))
    );
}
