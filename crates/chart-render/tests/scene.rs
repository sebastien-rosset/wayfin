//! SPEC-0323, criteria 2 and 4 to 6. Needs a graphics adapter.

#![allow(clippy::unwrap_used)]

use chart_render::{RenderError, Renderer};
use engine_api::{ChartMesh, ChartMeshCorner, ChartMeshLevel, ChartMeshLine, ChartView};

/// One level of one tile: a red square over the west half, a green one on top of its north, and
/// a dashed blue line along the south.
fn mesh() -> ChartMesh {
    let mut corners = Vec::new();
    let mut opaque = Vec::new();
    // The green is given first, and still lies over the red.
    for (colour, rank, [west, north, east, south]) in [
        (1, 2, [0.0, 0.0, 2048.0, 1024.0]),
        (0, 0, [0.0, 0.0, 2048.0, 4096.0]),
    ] {
        let first = corners.len() as u32;
        corners.extend(
            [[west, north], [east, north], [east, south], [west, south]].map(|at| {
                ChartMeshCorner {
                    at,
                    colour,
                    rank,
                    from_pixels: 0.0,
                }
            }),
        );
        opaque.extend([0, 1, 2, 0, 2, 3].map(|i| first + i));
    }
    let line = ChartMeshLine {
        from: [0.0, 3072.0],
        to: [4096.0, 3072.0],
        along: 0.0,
        width: 3.0,
        dash: [10.0, 20.0],
        colour: 2,
        rank: 1,
        from_pixels: 0.0,
    };
    ChartMesh {
        background: [255, 255, 255],
        colours: vec![[255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255]],
        levels: vec![ChartMeshLevel {
            zoom: 0,
            origin: [0.0, 0.0],
            corners,
            opaque,
            translucent: Vec::new(),
            lines: vec![line],
            ..ChartMeshLevel::default()
        }],
        bounds: [0.0, 0.0, 1.0, 1.0],
        ..ChartMesh::default()
    }
}

/// A view of the whole tile, 100 pixels square, from a place east of its western side.
fn view(east: f64) -> ChartView {
    ChartView {
        origin: [east, 0.0],
        pixels: 100.0,
        width: 100,
        height: 100,
    }
}

const RED: [u8; 3] = [255, 0, 0];
const GREEN: [u8; 3] = [0, 255, 0];
const BLUE: [u8; 3] = [0, 0, 255];
const WHITE: [u8; 3] = [255, 255, 255];

#[test]
fn a_scene_is_drawn_from_any_view_in_any_colours() {
    let renderer = Renderer::new().unwrap();
    let mut scene = renderer.scene(&mesh()).unwrap();
    let pixels = renderer.view_pixels(&scene, &view(0.0)).unwrap();
    let at = |pixels: &[[u8; 3]], x: usize, y: usize| pixels[y * 100 + x];
    assert_eq!(at(&pixels, 10, 10), GREEN);
    assert_eq!(at(&pixels, 10, 50), RED);
    assert_eq!(at(&pixels, 80, 50), WHITE);
    // The line lies over the red, with its gaps: dashes of 10 pixels in every 20.
    assert_eq!(at(&pixels, 5, 75), BLUE);
    assert_eq!(at(&pixels, 16, 75), RED);
    assert_eq!(at(&pixels, 65, 75), BLUE);
    assert_eq!(at(&pixels, 76, 75), WHITE);
    // A quarter of the world east.
    let moved = renderer.view_pixels(&scene, &view(0.25)).unwrap();
    assert_eq!(at(&moved, 10, 50), RED);
    assert_eq!(at(&moved, 30, 50), WHITE);
    // Other colours in the same places.
    let night = [[9, 0, 0, 255], [0, 9, 0, 255], [0, 0, 9, 255]];
    renderer.set_colours(&mut scene, [1, 1, 1], &night).unwrap();
    let dark = renderer.view_pixels(&scene, &view(0.0)).unwrap();
    assert_eq!(at(&dark, 10, 50), [9, 0, 0]);
    assert_eq!(at(&dark, 80, 50), [1, 1, 1]);
    assert_eq!(
        renderer.frame_times(&scene, &view(0.0), 3).unwrap().len(),
        3
    );
}

#[test]
fn a_view_of_no_size_is_refused() {
    let renderer = Renderer::new().unwrap();
    let scene = renderer.scene(&mesh()).unwrap();
    for (width, height) in [(0, 100), (100, 0), (100_000, 100)] {
        let view = ChartView {
            width,
            height,
            ..view(0.0)
        };
        assert_eq!(renderer.view_pixels(&scene, &view), Err(RenderError::Size));
    }
}
