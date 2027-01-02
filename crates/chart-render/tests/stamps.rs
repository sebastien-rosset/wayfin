//! SPEC-0350, criteria 2 to 4. Needs a graphics adapter.

#![allow(clippy::unwrap_used)]

use chart_render::Renderer;
use engine_api::{
    ChartMesh, ChartMeshCorner, ChartMeshLevel, ChartMeshPattern, ChartMeshShape, ChartMeshStamp,
    ChartMeshSymbol, ChartMeshText, ChartView, TextAcross, TextDown, TextFace,
};

/// A square of 10 pixels about the pivot, covering what is east of it twice as wide.
fn symbol() -> ChartMeshSymbol {
    let ring = [
        [-5.0, -5.0],
        [10.0, -5.0],
        [10.0, 5.0],
        [-5.0, 5.0],
        [-5.0, -5.0],
    ];
    ChartMeshSymbol {
        shapes: vec![ChartMeshShape {
            runs: vec![ring.to_vec()],
            width: 0.0,
            colour: 0,
        }],
        text: None,
    }
}

/// A green area over the south half, of rank 1, and stamps at these places.
fn mesh(stamps: &[([f32; 2], f32, u16)]) -> ChartMesh {
    let corners = [
        [0.0, 2048.0],
        [4096.0, 2048.0],
        [4096.0, 4096.0],
        [0.0, 4096.0],
    ]
    .map(|at| ChartMeshCorner {
        at,
        colour: 1,
        rank: 1,
        from_pixels: 0.0,
    })
    .to_vec();
    ChartMesh {
        background: [255, 255, 255],
        colours: vec![[255, 0, 0, 255], [0, 255, 0, 255]],
        levels: vec![ChartMeshLevel {
            corners,
            opaque: vec![0, 1, 2, 0, 2, 3],
            ..ChartMeshLevel::default()
        }],
        symbols: vec![symbol()],
        stamps: stamps
            .iter()
            .map(|&(at, turn, rank)| ChartMeshStamp {
                at,
                offset: [0.0, 0.0],
                turn,
                symbol: 0,
                rank,
                from_pixels: 0.0,
            })
            .collect(),
        bounds: [0.0, 0.0, 1.0, 1.0],
        ..ChartMesh::default()
    }
}

fn view(pixels: f64) -> ChartView {
    ChartView {
        origin: [0.0, 0.0],
        pixels,
        width: 100,
        height: 100,
    }
}

const RED: [u8; 3] = [255, 0, 0];
const GREEN: [u8; 3] = [0, 255, 0];
const WHITE: [u8; 3] = [255, 255, 255];

/// SPEC-0350, criteria 2 to 4.
#[test]
fn symbols_keep_their_size_their_order_and_take_the_colours() {
    let renderer = Renderer::new().unwrap();
    // One over the white, one turned half round, one under the area and one over it.
    let stamps = [
        ([0.2, 0.2], 0.0, 2),
        ([0.6, 0.2], 180.0, 2),
        ([0.2, 0.7], 0.0, 0),
        ([0.6, 0.7], 0.0, 2),
    ];
    let mut scene = renderer.scene(&mesh(&stamps)).unwrap();
    let pixels = renderer.view_pixels(&scene, &view(100.0)).unwrap();
    let at = |pixels: &[[u8; 3]], x: usize, y: usize| pixels[y * 100 + x];
    assert_eq!(at(&pixels, 28, 20), RED);
    assert_eq!(at(&pixels, 12, 20), WHITE);
    // Turned, it reaches west instead.
    assert_eq!(at(&pixels, 52, 20), RED);
    assert_eq!(at(&pixels, 68, 20), WHITE);
    assert_eq!(at(&pixels, 20, 70), GREEN);
    assert_eq!(at(&pixels, 60, 70), RED);
    // Twice as near: on the same place, at the same size.
    let near = renderer.view_pixels(&scene, &view(200.0)).unwrap();
    assert_eq!(at(&near, 48, 40), RED);
    assert_eq!(at(&near, 52, 40), WHITE);
    assert_eq!(at(&near, 40, 47), WHITE);
    let night = [[9, 0, 0, 255], [0, 9, 0, 255]];
    renderer.set_colours(&mut scene, [1, 1, 1], &night).unwrap();
    let dark = renderer.view_pixels(&scene, &view(100.0)).unwrap();
    assert_eq!(at(&dark, 20, 20), [9, 0, 0]);
}

/// SPEC-0351, criterion 2.
#[test]
fn a_text_keeps_its_size_and_takes_the_colours() {
    let renderer = Renderer::new().unwrap();
    let mut with = mesh(&[([0.2, 0.2], 0.0, 2)]);
    with.symbols = vec![ChartMeshSymbol {
        shapes: Vec::new(),
        text: Some(ChartMeshText {
            text: "HHHH".to_owned(),
            size: 20.0,
            colour: 0,
            across: TextAcross::Start,
            down: TextDown::Top,
            face: TextFace::Regular,
        }),
    }];
    let mut scene = renderer.scene(&with).unwrap();
    // The pixels of a colour in the box to the right of and below a place.
    let inked = |pixels: &[[u8; 3]], (x, y): (usize, usize), colour: [u8; 3]| {
        (0..30)
            .flat_map(|down| (0..60).map(move |across| (x + across, y + down)))
            .filter(|&(x, y)| pixels[y * 100 + x] == colour)
            .count()
    };
    let far = renderer.view_pixels(&scene, &view(100.0)).unwrap();
    let near = renderer.view_pixels(&scene, &view(200.0)).unwrap();
    let ink = inked(&far, (20, 20), RED);
    assert!(ink > 20, "{ink}");
    assert_eq!(inked(&near, (40, 40), RED), ink);
    renderer
        .set_colours(
            &mut scene,
            [255, 255, 255],
            &[[0, 0, 255, 255], [0, 255, 0, 255]],
        )
        .unwrap();
    let blue = renderer.view_pixels(&scene, &view(100.0)).unwrap();
    assert_eq!(inked(&blue, (20, 20), [0, 0, 255]), ink);
}

/// SPEC-0352, criteria 1 to 3.
#[test]
fn a_pattern_repeats_inside_its_area_only() {
    let renderer = Renderer::new().unwrap();
    let mut with = mesh(&[]);
    // A square of 10 pixels about the pivot every 20.
    let ring = [
        [-5.0, -5.0],
        [5.0, -5.0],
        [5.0, 5.0],
        [-5.0, 5.0],
        [-5.0, -5.0],
    ];
    with.symbols[0].shapes[0].runs = vec![ring.to_vec()];
    with.patterns = vec![ChartMeshPattern {
        symbol: 0,
        v1: [20.0, 0.0],
        v2: [0.0, 20.0],
    }];
    // The pattern over the green of the south half, which is under it.
    let level = &mut with.levels[0];
    level.patterned = level
        .opaque
        .iter()
        .map(|&i| ChartMeshCorner {
            colour: 0,
            rank: 2,
            ..level.corners[i as usize]
        })
        .collect();
    let mut scene = renderer.scene(&with).unwrap();
    let pixels = renderer.view_pixels(&scene, &view(100.0)).unwrap();
    let at = |pixels: &[[u8; 3]], x: usize, y: usize| pixels[y * 100 + x];
    // The lattice starts at the level's origin.
    assert_eq!(at(&pixels, 40, 60), RED);
    assert_eq!(at(&pixels, 50, 60), GREEN);
    assert_eq!(at(&pixels, 62, 78), RED);
    assert_eq!(at(&pixels, 40, 40), WHITE);
    // Twice as near, at the same spacing.
    let near = renderer.view_pixels(&scene, &view(200.0)).unwrap();
    assert_eq!(at(&near, 40, 99), WHITE);
    let near = ChartView {
        origin: [0.0, 0.25],
        ..view(200.0)
    };
    let near = renderer.view_pixels(&scene, &near).unwrap();
    assert_eq!(at(&near, 40, 50), RED);
    assert_eq!(at(&near, 50, 50), GREEN);
    renderer
        .set_colours(&mut scene, [1, 1, 1], &[[9, 0, 0, 255], [0, 9, 0, 255]])
        .unwrap();
    let dark = renderer.view_pixels(&scene, &view(100.0)).unwrap();
    assert_eq!(at(&dark, 40, 60), [9, 0, 0]);
}

/// SPEC-0353, criterion 1.
#[test]
fn what_has_a_scale_minimum_leaves_a_view_of_a_smaller_scale() {
    let renderer = Renderer::new().unwrap();
    let mut with = mesh(&[([0.2, 0.2], 0.0, 2)]);
    with.stamps[0].from_pixels = 150.0;
    for corner in &mut with.levels[0].corners {
        corner.from_pixels = 150.0;
    }
    let scene = renderer.scene(&with).unwrap();
    let far = renderer.view_pixels(&scene, &view(100.0)).unwrap();
    assert_eq!((far[20 * 100 + 20], far[70 * 100 + 20]), (WHITE, WHITE));
    let near = renderer.view_pixels(&scene, &view(200.0)).unwrap();
    assert_eq!(near[40 * 100 + 40], RED);
    let south = ChartView {
        origin: [0.0, 0.25],
        ..view(200.0)
    };
    let south = renderer.view_pixels(&scene, &south).unwrap();
    assert_eq!(south[90 * 100 + 20], GREEN);
}
