//! SPEC-0323, criteria 1 to 3.

#![allow(clippy::unwrap_used)]

use super::super::instructions::Plane;
use super::*;
use crate::tiles::{Area, Line};

mod cell;

fn style(colour: &str, dash: Option<(f64, f64)>) -> LineStyle {
    LineStyle {
        dash,
        width: 0.32,
        colour: colour.to_owned(),
    }
}

fn fill(priority: i32, token: &str, cover: f64) -> Fill {
    let place = Place {
        plane: Plane::UnderRadar,
        priority,
        ..Place::default()
    };
    Fill {
        key: key(place, false),
        token: token.to_owned(),
        cover,
        from_pixels: 0.0,
    }
}

fn palette() -> BTreeMap<String, [u8; 3]> {
    [("A", [1, 0, 0]), ("B", [2, 0, 0]), ("L", [3, 0, 0])]
        .into_iter()
        .map(|(name, colour)| (name.to_owned(), colour))
        .collect()
}

fn area(feature: u32) -> Area {
    Area {
        feature,
        corners: vec![[0, 0], [4096, 0], [0, 4096]],
        triangles: vec![0, 1, 2],
    }
}

fn tiles() -> BTreeMap<Address, Tile> {
    let tile = Tile {
        areas: vec![area(0), area(1), area(2)],
        lines: vec![Line {
            edge: 7,
            along: 100.0,
            places: vec![[0, 0], [300, 400], [300, 500]],
        }],
        marks: Vec::new(),
    };
    let at = |x| Address { zoom: 4, x, y: 5 };
    [(at(3), tile.clone()), (at(4), tile)].into()
}

fn styles() -> Styles {
    let mut styles = Styles::default();
    // The first feature's area lies over the second's; the third lets them through.
    styles.fills.insert(0, vec![fill(9, "A", 1.0)]);
    styles.fills.insert(1, vec![fill(3, "B", 1.0)]);
    styles.fills.insert(2, vec![fill(12, "B", 0.5)]);
    let line = (
        key(
            Place {
                priority: 9,
                ..Place::default()
            },
            true,
        ),
        style("L", Some((1.0, 2.0))),
        0.0,
    );
    styles.edges.insert(7, vec![line]);
    styles
}

/// SPEC-0323, criteria 1 and 2.
#[test]
fn areas_and_edges_take_their_colours_and_their_order() {
    let mesh = built(&tiles(), &styles(), &palette());
    assert_eq!(
        mesh.colours,
        [
            [1, 0, 0, 255],
            [2, 0, 0, 255],
            [2, 0, 0, 128],
            [3, 0, 0, 255]
        ]
    );
    let [level] = mesh.levels.as_slice() else {
        panic!("{:?}", mesh.levels.len());
    };
    // Opaque areas by priority, whatever their place in the tile; the others apart.
    let ranks: Vec<u16> = level
        .opaque
        .iter()
        .map(|&i| level.corners[i as usize].rank)
        .collect();
    assert!(ranks.is_sorted() && ranks.len() == 12, "{ranks:?}");
    assert_eq!(level.translucent.len(), 6);
    // The line of priority 9 lies over the fill of 9 and under the fill of 12.
    let line = level.lines[0];
    assert!(line.rank > ranks[ranks.len() - 1]);
    assert!(line.rank < level.corners[level.translucent[0] as usize].rank);
    // The second part starts where the first ends, along the edge.
    assert!((line.along - 100.0).abs() < 1e-3);
    assert!((level.lines[1].along - 600.0).abs() < 1e-3);
    assert_eq!(line.dash.map(f32::round), [4.0, 8.0]);
    // The second tile is east of the first.
    assert_eq!(level.origin, [3.0 / 16.0, 5.0 / 16.0]);
    assert!(level.corners.iter().any(|corner| corner.at[0] >= 8192.0));
}

/// SPEC-0323, criterion 3.
#[test]
fn a_view_is_drawn_from_the_coarsest_level_that_is_sharp_enough() {
    let level = |zoom| ChartMeshLevel {
        zoom,
        ..ChartMeshLevel::default()
    };
    let mesh = ChartMesh {
        levels: vec![level(14), level(12), level(10)],
        ..ChartMesh::default()
    };
    let at = |pixels: f64| mesh.level_for(pixels).unwrap().zoom;
    let most = |zoom: u8| 1024.0 * f64::from(1_u32 << zoom);
    assert_eq!(at(most(10)), 10);
    assert_eq!(at(most(10) + 1.0), 12);
    assert_eq!(at(most(12) + 1.0), 14);
    assert_eq!(at(most(18)), 14);
    assert_eq!(at(1.0), 10);
}

/// SPEC-0323, criterion 1: the tiles of a level are put side by side, also across 180°.
#[test]
fn tiles_are_placed_from_the_north_western_one() {
    let tile = tiles().into_values().next().unwrap();
    let placed = |at: &[(u32, u32)]| {
        let tiles = at
            .iter()
            .map(|&(x, y)| (Address { zoom: 4, x, y }, tile.clone()))
            .collect();
        built(&tiles, &styles(), &palette())
    };
    let places = |mesh: &ChartMesh| {
        let corners = &mesh.levels[0].corners;
        let mut places: Vec<[f32; 2]> = corners.iter().map(|corner| corner.at).collect();
        places.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
        places.dedup();
        places
    };
    // The last column of the world and the first, a row further south.
    let mesh = placed(&[(15, 5), (0, 6)]);
    assert_eq!(mesh.levels[0].zoom, 4);
    assert_eq!(mesh.levels[0].origin, [15.0 / 16.0, 5.0 / 16.0]);
    assert_eq!(
        places(&mesh),
        [
            [0.0, 0.0],
            [0.0, 4096.0],
            [4096.0, 0.0],
            [4096.0, 4096.0],
            [4096.0, 8192.0],
            [8192.0, 4096.0],
        ]
    );
    assert_eq!(mesh.bounds, [0.9375, 0.3125, 1.0625, 0.4375]);
    // Half the world apart is not across it.
    let mesh = placed(&[(0, 5), (8, 5)]);
    assert_eq!(mesh.levels[0].origin, [0.0, 5.0 / 16.0]);
    assert_eq!(mesh.bounds, [0.0, 0.3125, 0.5625, 0.375]);
    // Across it, the column at the middle stays on the near side.
    let mesh = placed(&[(0, 5), (8, 5), (15, 5)]);
    assert_eq!(mesh.levels[0].origin, [0.5, 5.0 / 16.0]);
    // Lines move with their tiles, and the distance along them is theirs.
    let mesh = placed(&[(3, 5), (4, 6)]);
    let mut ends: Vec<[f32; 4]> = mesh.levels[0]
        .lines
        .iter()
        .map(|line| [line.from[0], line.from[1], line.to[0], line.to[1]])
        .collect();
    ends.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    assert_eq!(
        ends,
        [
            [0.0, 0.0, 300.0, 400.0],
            [300.0, 400.0, 300.0, 500.0],
            [4096.0, 4096.0, 4396.0, 4496.0],
            [4396.0, 4496.0, 4396.0, 4596.0],
        ]
    );
}

/// SPEC-0353, criteria 1 and 2: a scale minimum is the pixels across the world of that scale,
/// and a mark or a danger has none.
#[test]
fn a_scale_minimum_is_a_size_of_the_view() {
    let area = |minimum, shrunk| from_pixels(Class::DepthArea, minimum, shrunk);
    // Half the denominator, twice the pixels; nearer a pole, fewer.
    let whole = area(Some(90_000.0), 1.0);
    assert!((area(Some(45_000.0), 1.0) / whole - 2.0).abs() < 1e-3);
    assert!((area(Some(90_000.0), 0.5) / whole - 0.5).abs() < 1e-3);
    // At 1:90,000 a millimetre is 90 m, and the equator is 40,075 km of 96 dpi pixels.
    assert!((whole / 1_681_000.0 - 1.0).abs() < 2e-2, "{whole}");
    assert_eq!(area(None, 1.0), 0.0);
    for class in [Class::LateralBuoy, Class::Wreck] {
        assert_eq!(from_pixels(class, Some(90_000.0), 1.0), 0.0);
    }
}
