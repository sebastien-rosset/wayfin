//! SPEC-0323, criteria 1 to 3.

#![allow(clippy::unwrap_used)]

use super::super::instructions::Plane;
use super::*;
use crate::tiles::{Area, Line};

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
