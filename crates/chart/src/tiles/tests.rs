//! SPEC-0322, criteria 1 to 6 and 8.

#![allow(clippy::unwrap_used)]

use geodesy::Position;
use proptest::prelude::*;

use super::*;
use crate::model::{
    Cell, Class, Code, Edge, EdgeUse, Feature, FeatureId, Geometry, Header, Node, Quality,
    Sounding, SoundingGroup, Value, Values,
};

fn at([latitude, longitude]: [f64; 2]) -> Position {
    Position::from_degrees(latitude, longitude).unwrap()
}

fn feature(geometry: Geometry) -> Feature {
    Feature {
        id: FeatureId {
            agency: 550,
            number: 1,
            subdivision: 1,
        },
        class: Class::DepthArea,
        source: Code::Number(42),
        name: "".into(),
        geometry,
        values: Values::default(),
        attributes: Vec::new(),
        written: Vec::new(),
        links: Vec::new(),
    }
}

/// A cell of 1:12,000 with one edge for each list of positions, from its first to its last.
fn cell(
    edges: &[&[[f64; 2]]],
    soundings: &[[f64; 2]],
    features: impl FnOnce(usize) -> Vec<Geometry>,
) -> Cell {
    let header = Header {
        name: "XX5TEST1".into(),
        agency: 550,
        edition: 1,
        update: 0,
        issued: (2026, 12, 1),
        behind: None,
        usage: Value::Given(5),
        scale: Value::Given(12_000),
        vertical_datum: Value::Given(16),
        sounding_datum: Value::Given(12),
        signing: Default::default(),
    };
    let mut nodes: Vec<Node> = Vec::new();
    let mut node = |place: [f64; 2]| {
        let position = at(place);
        nodes
            .iter()
            .position(|one| one.position == position)
            .unwrap_or_else(|| {
                nodes.push(Node {
                    position,
                    quality: Quality::default(),
                });
                nodes.len() - 1
            })
    };
    let edges: Vec<Edge> = edges
        .iter()
        .map(|line| Edge {
            start: node(line[0]),
            end: node(line[line.len() - 1]),
            between: line[1..line.len() - 1].iter().map(|&p| at(p)).collect(),
            quality: Quality::default(),
        })
        .collect();
    let mut groups = Vec::new();
    if !soundings.is_empty() {
        groups.push(SoundingGroup {
            soundings: soundings
                .iter()
                .map(|&place| Sounding {
                    position: at(place),
                    depth: 4.5,
                })
                .collect(),
            quality: Quality::default(),
        });
    }
    let features = features(nodes.len()).into_iter().map(feature).collect();
    Cell::new(header, nodes, edges, groups, features).unwrap()
}

fn along(edge: usize) -> EdgeUse {
    EdgeUse {
        edge,
        reversed: false,
        data_limit: false,
        masked: false,
    }
}

/// A triangle of the first three corners: these tests look at what is cut, not how it is filled.
fn one(_: &[Place], _: &[usize]) -> Vec<u32> {
    vec![0, 1, 2]
}

/// A square of about 1.1 km at the equator, as one edge.
const SQUARE: &[[f64; 2]] = &[
    [0.0, 0.0],
    [0.0, 0.01],
    [0.01, 0.01],
    [0.01, 0.0],
    [0.0, 0.0],
];

fn square() -> Cell {
    cell(&[SQUARE], &[], |_| {
        vec![Geometry::Area {
            outer: vec![along(0)],
            holes: Vec::new(),
        }]
    })
}

fn zooms(tiles: &std::collections::BTreeMap<Address, Tile>) -> Vec<u8> {
    let mut zooms: Vec<u8> = tiles.keys().map(|one| one.zoom).collect();
    zooms.dedup();
    zooms
}

/// SPEC-0322, criterion 1.
#[test]
fn the_levels_of_a_cell_follow_its_scale_and_size() {
    // 3.6 m on the ground to a 256th of a tile at the finest.
    let across = 1.8 / 65536.0;
    assert_eq!(levels(12_000, 0.0, [across, across]), [16, 14]);
    // Twice the scale's denominator, a level less.
    assert_eq!(levels(24_000, 0.0, [across * 1.5, across * 1.5]), [15, 13]);
    // Half the world at that scale would take too many tiles.
    assert_eq!(levels(12_000, 0.0, [0.5, 0.5]), [6, 4, 2, 0]);
    // A point has one level.
    assert_eq!(levels(12_000, 0.0, [0.0, 0.0]), [16]);
    assert_eq!(zooms(&cut(&square(), one)), [14, 16]);
}

/// SPEC-0322, criterion 2.
#[test]
fn an_area_is_cut_to_each_tile_and_its_margin() {
    let tiles = cut(&square(), one);
    for (address, tile) in &tiles {
        for area in &tile.areas {
            assert_eq!(area.feature, 0);
            for corner in &area.corners {
                for part in corner {
                    let part = i32::from(*part);
                    assert!((-MARGIN..=EXTENT + MARGIN).contains(&part), "{address:?}");
                }
            }
        }
    }
    // North-east of 0°, 0°: east of the middle column, above the middle row. At level 16 the
    // square is 1.82 tiles across, and the margin of the column west of it reaches it.
    let half = 1 << 15;
    let columns: std::collections::BTreeSet<u32> = tiles
        .iter()
        .filter(|(address, tile)| address.zoom == 16 && !tile.areas.is_empty())
        .map(|(address, _)| address.x)
        .collect();
    assert_eq!(columns, [half - 1, half, half + 1].into());
}

/// SPEC-0322, criterion 3.
#[test]
fn an_edge_is_cut_at_each_tile_and_keeps_its_distance() {
    let tiles = cut(&square(), one);
    let mut lines = tiles
        .iter()
        .filter(|(address, _)| address.zoom == 16)
        .flat_map(|(address, tile)| tile.lines.iter().map(move |line| (address, line)))
        .collect::<Vec<_>>();
    assert!(lines.iter().all(|(_, line)| line.edge == 0));
    // The southern side runs east from the start of the edge: its parts by column.
    let half = 1_u32 << 15;
    // Those that begin near the start of the edge, in the tiles of the start and east of it.
    lines
        .retain(|(address, line)| address.y == half - 1 && address.x >= half && line.along < 100.0);
    lines.sort_by_key(|(address, _)| address.x);
    let first: Vec<(u32, f32)> = lines
        .iter()
        .map(|(at, line)| (at.x - half, line.along))
        .collect();
    assert_eq!(first[0], (0, 0.0));
    let next = tiles
        .iter()
        .filter(|(address, _)| (address.zoom, address.x, address.y) == (16, half + 1, half - 1))
        .flat_map(|(_, tile)| &tile.lines)
        .map(|line| line.along)
        .fold(f32::MAX, f32::min);
    // It enters the next column at that column's margin.
    assert_eq!(next.round(), 4096.0 - 64.0);
}

/// SPEC-0322, criterion 4.
#[test]
fn a_level_keeps_shape_within_a_unit_and_drops_no_feature() {
    // Wiggles of a centimetre on a side of 1.1 km, less than a unit of any level.
    let wiggly: Vec<[f64; 2]> = (0..=100)
        .map(|i| [f64::from(i % 2) * 1e-7, f64::from(i) * 1e-4])
        .collect();
    let line = cell(&[&wiggly], &[], |_| {
        vec![Geometry::Lines(vec![vec![along(0)]])]
    });
    let tiles = cut(&line, one);
    assert!(
        tiles
            .values()
            .flat_map(|t| &t.lines)
            .all(|l| l.places.len() == 2)
    );
    // An area of a few centimetres has no triangle, and its outline is still there.
    let speck: &[[f64; 2]] = &[[0.0, 0.0], [0.0, 3e-6], [3e-6, 0.0], [0.0, 0.0]];
    let far = &[[0.01, 0.01], [0.01, 0.02]];
    let cell = cell(&[speck, far], &[], |_| {
        vec![
            Geometry::Area {
                outer: vec![along(0)],
                holes: Vec::new(),
            },
            Geometry::Lines(vec![vec![along(1)]]),
        ]
    });
    let tiles = cut(&cell, one);
    for zoom in zooms(&tiles) {
        let held = |edge| {
            tiles
                .iter()
                .filter(|(address, _)| address.zoom == zoom)
                .any(|(_, tile)| tile.lines.iter().any(|line| line.edge == edge))
        };
        assert!(held(0) && held(1), "{zoom}");
    }
}

/// SPEC-0322, criterion 5.
#[test]
fn a_point_and_a_sounding_are_in_one_tile_of_each_level() {
    let far: &[[f64; 2]] = &[[0.0, 0.0], [0.01, 0.01]];
    let cell = cell(&[far], &[[0.005, 0.005]], |_| {
        vec![Geometry::Point(0), Geometry::Soundings(vec![0])]
    });
    let tiles = cut(&cell, one);
    for zoom in zooms(&tiles) {
        let marks: Vec<&Mark> = tiles
            .iter()
            .filter(|(address, _)| address.zoom == zoom)
            .flat_map(|(_, tile)| &tile.marks)
            .collect();
        let depths: Vec<Option<f32>> = marks.iter().map(|mark| mark.depth).collect();
        assert_eq!(depths.len(), 2, "{zoom}");
        assert!(depths.contains(&None) && depths.contains(&Some(4.5)));
    }
}

/// SPEC-0322, criterion 6.
#[test]
fn a_cell_across_the_antimeridian_has_tiles_on_both_sides() {
    let line: &[[f64; 2]] = &[[0.0, 179.995], [0.0, -179.995]];
    let cell = cell(&[line], &[], |_| {
        vec![Geometry::Lines(vec![vec![along(0)]])]
    });
    let tiles = cut(&cell, one);
    assert_eq!(zooms(&tiles), [14, 16]);
    let columns: Vec<u32> = tiles.keys().filter(|a| a.zoom == 16).map(|a| a.x).collect();
    assert!(
        columns.contains(&0) && columns.contains(&65535),
        "{columns:?}"
    );
    assert!(columns.iter().all(|x| !(2..=65533).contains(x)));
}

/// SPEC-0322, criterion 8.
#[test]
fn a_tile_is_read_back_as_it_was_written() {
    let tiles = cut(&square(), one);
    assert!(!tiles.is_empty());
    for tile in tiles.values() {
        assert_eq!(decode(&encode(tile)).as_ref(), Some(tile));
        let bytes = encode(tile);
        assert_eq!(decode(&bytes[..bytes.len() - 1]), None);
    }
}

proptest! {
    /// SPEC-0322, criterion 8.
    #[test]
    fn any_bytes_are_read_without_a_panic(bytes in proptest::collection::vec(any::<u8>(), 0..200)) {
        let _ = decode(&bytes);
        let mut versioned = vec![1];
        versioned.extend(bytes);
        if let Some(tile) = decode(&versioned) {
            for area in &tile.areas {
                prop_assert!(area.triangles.iter().all(|&i| (i as usize) < area.corners.len()));
            }
        }
    }
}

/// SPEC-0322, criterion 8.
#[test]
fn points_and_soundings_are_read_back_and_a_corner_past_the_last_is_refused() {
    let mark = |depth| Mark {
        feature: 7,
        at: [12, -3],
        depth,
    };
    let mut tile = Tile {
        areas: vec![Area {
            feature: 1,
            corners: vec![[0, 0], [5, 0], [5, 5]],
            triangles: vec![0, 1, 2],
        }],
        lines: Vec::new(),
        marks: vec![mark(None), mark(Some(4.5))],
    };
    assert_eq!(decode(&encode(&tile)).as_ref(), Some(&tile));
    tile.areas[0].triangles = vec![0, 1, 3];
    assert_eq!(decode(&encode(&tile)), None);
}
