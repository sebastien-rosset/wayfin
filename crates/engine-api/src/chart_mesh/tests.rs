//! SPEC-0323, criteria 3 and 7: which level a view is drawn from, and where a view lies.

#![allow(clippy::unwrap_used, clippy::float_cmp)]

use super::*;

fn near(found: f64, expected: f64) {
    assert!((found - expected).abs() < 1e-6, "{found} is not {expected}");
}

/// SPEC-0323, criterion 3.
#[test]
fn a_view_takes_the_coarsest_level_that_is_shown_at_four_times_at_most() {
    let level = |zoom| ChartMeshLevel {
        zoom,
        ..ChartMeshLevel::default()
    };
    let mesh = ChartMesh {
        levels: vec![level(14), level(12), level(10)],
        ..ChartMesh::default()
    };
    let at = |pixels: f64| mesh.level_for(pixels).unwrap().zoom;
    // 256 pixels a tile, four times, of 1024 tiles.
    assert_eq!(at(1_048_576.0), 10);
    assert_eq!(at(1_048_577.0), 12);
    assert_eq!(at(4_194_304.0), 12);
    assert_eq!(at(4_194_305.0), 14);
    assert_eq!(at(1e12), 14);
    assert!(ChartMesh::default().level_for(1.0).is_none());
}

/// SPEC-0323, criterion 7.
#[test]
fn the_whole_of_a_mesh_fits_the_width_and_the_height() {
    let mesh = ChartMesh {
        bounds: [0.25, 0.5, 0.75, 0.625],
        ..ChartMesh::default()
    };
    let wide = mesh.whole(100, 1000);
    assert_eq!(wide.origin, [0.25, 0.5]);
    assert_eq!((wide.pixels, wide.width, wide.height), (200.0, 100, 25));
    let low = mesh.whole(100, 10);
    assert_eq!((low.pixels, low.width, low.height), (80.0, 100, 10));
}

/// SPEC-0323, criterion 7.
#[test]
fn a_view_of_an_area_is_web_mercator() {
    let of = |south, west, north, east, width| {
        let area = Area {
            south,
            west,
            north,
            east,
        };
        ChartView::of(&area, width)
    };
    let view = of(0.0, 0.0, 45.0, 90.0, 100);
    near(view.origin[0], 0.5);
    near(view.origin[1], 0.359_725);
    near(view.pixels, 400.0);
    assert_eq!((view.width, view.height), (100, 56));
    let south = of(-45.0, -90.0, 0.0, 0.0, 100);
    near(south.origin[0], 0.25);
    near(south.origin[1], 0.5);
    assert_eq!(south.height, 56);
    // Across 180°, the short way.
    let across = of(0.0, 170.0, 10.0, -170.0, 100);
    near(across.pixels, 1800.0);
    // No width at all is not the whole world.
    assert!(of(0.0, 10.0, 1.0, 10.0, 100).pixels > 1e100);
    // Higher than any picture is said as one more than the highest.
    assert_eq!(
        of(-80.0, 0.0, 80.0, 1.0, 4096).height,
        MAX_PICTURE_PIXELS + 1
    );
}
