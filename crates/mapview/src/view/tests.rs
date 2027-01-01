//! SPEC-0290, criterion 6.

#![allow(clippy::unwrap_used)]

use std::cell::Cell;

use engine_api::{Area, Palette, WorldMap, WorldMapError, WorldMapRead};

use super::MapView;

struct Reads {
    reads: Cell<usize>,
    installed: bool,
}

impl WorldMapRead for Reads {
    fn world_map(&self, _: &Area, _: u8) -> Result<Option<WorldMap>, WorldMapError> {
        self.reads.set(self.reads.get() + 1);
        Ok(self.installed.then(|| WorldMap {
            credit: "credit".to_owned(),
            ..WorldMap::default()
        }))
    }
}

/// Criterion 6.
#[test]
fn the_map_is_read_again_only_when_the_view_leaves_what_was_read() {
    let map = Reads {
        reads: Cell::new(0),
        installed: true,
    };
    let mut view = MapView::new(1000, 1000);
    view.camera.zoom(16.0, (500.0, 500.0));
    let drawn = view.draw(&map, Palette::Day, 1.0).unwrap();
    assert_eq!(drawn.credit.as_deref(), Some("credit"));
    view.camera.pan(100.0, 100.0);
    view.draw(&map, Palette::Day, 1.0).unwrap();
    assert_eq!(map.reads.get(), 1);
    view.camera.pan(5000.0, 0.0);
    view.draw(&map, Palette::Day, 1.0).unwrap();
    assert_eq!(map.reads.get(), 2);
    view.camera.zoom(16.0, (500.0, 500.0));
    view.draw(&map, Palette::Day, 1.0).unwrap();
    assert_eq!(map.reads.get(), 3);
}

/// Criterion 6.
#[test]
fn with_no_map_there_is_water_and_no_credit() {
    let map = Reads {
        reads: Cell::new(0),
        installed: false,
    };
    let drawn = MapView::new(100, 100)
        .draw(&map, Palette::Day, 1.0)
        .unwrap();
    assert!(drawn.picture.shapes.is_empty());
    assert_eq!(drawn.credit, None);
}
