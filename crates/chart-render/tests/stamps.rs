//! SPEC-0350, criteria 2 to 4. Needs a graphics adapter.

#![allow(clippy::unwrap_used)]

use chart_render::Renderer;
use engine_api::{
    ChartMesh, ChartMeshCorner, ChartMeshLevel, ChartMeshShape, ChartMeshStamp, ChartMeshSymbol,
    ChartMeshText, ChartView, TextAcross, TextDown, TextFace,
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
