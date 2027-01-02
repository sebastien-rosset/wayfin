//! SPEC-0354, criteria 1 to 3.

#![allow(clippy::unwrap_used)]

use super::*;

/// SPEC-0354, criterion 1.
#[test]
fn a_leg_on_the_screen_is_cut_into_its_dashes_and_ends_where_it_says() {
    let leg = Augmented::Ray {
        bearing: 90.0,
        length: Length::Millimetres(10.0),
    };
    let (right, up) = end(&leg).unwrap();
    assert!((right - 10.0).abs() < 1e-9 && up.abs() < 1e-9);
    let dashes = dashed(&figure_of(&leg), Some((2.0, 4.0)), 0.3);
    assert_eq!(dashes.len(), 3);
    assert!((dashes[2][0].0 - 8.0).abs() < 1e-6 && (dashes[2][1].0 - 10.0).abs() < 1e-6);
    // An arc from north to east about the light.
    let arc = figure_of(&Augmented::Arc {
        centre: (0.0, 0.0),
        radius: 20.0,
        start: 0.0,
        sweep: 90.0,
    });
    let (first, last) = (arc[0], arc[arc.len() - 1]);
    assert!(first.0.abs() < 1e-9 && (first.1 + 20.0).abs() < 1e-9);
    assert!((last.0 - 20.0).abs() < 1e-9 && last.1.abs() < 1e-9);
    // A leg on the ground has no end on the screen.
    let ground = Augmented::Ray {
        bearing: 0.0,
        length: Length::Metres(1000.0),
    };
    assert_eq!(end(&ground), None);
}

/// SPEC-0354, criteria 2 and 3.
#[test]
fn a_leg_on_the_ground_and_a_line_style_are_put_in_each_level() {
    let level = |zoom| ChartMeshLevel {
        zoom,
        origin: [0.5, 0.25],
        ..ChartMeshLevel::default()
    };
    let mut mesh = ChartMesh {
        levels: vec![level(12), level(10)],
        bounds: [0.5, 0.25, 0.6, 0.3],
        ..ChartMesh::default()
    };
    let key = (0, 1, 2);
    let solid = LineStyle {
        dash: None,
        width: 0.32,
        colour: "C".to_owned(),
    };
    // A symbol every 10 mm along a line of 1/1024 of the world: 512 pixels at level 10.
    let style = Style {
        interval: 10.0,
        width: 0.32,
        colour: "C".to_owned(),
        dashes: Vec::new(),
        symbols: vec![("S".to_owned(), 5.0)],
    };
    let line = vec![(0.5, 0.25), (0.5 + 1.0 / 1024.0, 0.25)];
    let styles = Styles {
        rays: vec![Ray {
            key,
            style: solid,
            ends: [(0.5, 0.25), (0.5 + 1.0 / 4096.0, 0.25)],
            from_pixels: 0.0,
        }],
        styled: vec![Styled {
            key,
            style,
            lines: vec![line],
            from_pixels: 7.0,
            symbols: [("S".to_owned(), 4)].into(),
        }],
        ..Styles::default()
    };
    let palette = [("C".to_owned(), [1, 2, 3])].into();
    let mut table = Table {
        palette: &palette,
        colours: Vec::new(),
        places: HashMap::new(),
    };
    build(&mut mesh, &styles, &[(key, 5)].into(), &mut table);
    // One world, whatever the units of the level: a quarter of a tile of level 10.
    assert_eq!(mesh.levels[1].lines[0].to, [1024.0, 0.0]);
    assert_eq!(mesh.levels[0].lines[0].to, [4096.0, 0.0]);
    let (fine, coarse) = (&mesh.levels[0].stamps, &mesh.levels[1].stamps);
    assert_eq!((coarse.len(), fine.len()), (14, 54));
    assert_eq!(
        (coarse[0].symbol, coarse[0].rank, coarse[0].turn),
        (4, 5, 0.0)
    );
    assert_eq!(coarse[0].from_pixels, 7.0);
}
