//! SPEC-0272, criteria 3 to 5: lines along the edges that areas share.

use engine_api::Palette;

use super::{Made, colours, depth_area, made, request, square};
use crate::model::{Class, Value, Values};
use crate::pieces::{EdgeRef, Topology};
use crate::portray::draw;
use crate::portray::instructions::{self, Draw};
use crate::query::Stored;

/// The edge between the two squares, from south to north.
const SHARED: u32 = 1;
/// The rest of the western square and of the eastern.
const WEST: u32 = 2;
const EAST: u32 = 3;

fn used(edge: u32, reversed: bool) -> EdgeRef {
    EdgeRef {
        edge,
        reversed,
        data_limit: false,
        masked: false,
    }
}

/// Squares from 0 to 1 and from 1 to 2 degrees of longitude, sharing an edge.
fn two_squares() -> Topology {
    let line = |at: &[(f64, f64)]| at.iter().map(|&(x, y)| super::point(x, y)).collect();
    let mut topology = Topology::default();
    topology
        .edges
        .insert(SHARED, line(&[(1.0, 0.0), (1.0, 1.0)]));
    topology.edges.insert(
        WEST,
        line(&[(1.0, 1.0), (0.0, 1.0), (0.0, 0.0), (1.0, 0.0)]),
    );
    topology.edges.insert(
        EAST,
        line(&[(1.0, 0.0), (2.0, 0.0), (2.0, 1.0), (1.0, 1.0)]),
    );
    topology
        .features
        .insert(0, vec![vec![used(WEST, false), used(SHARED, false)]]);
    topology
        .features
        .insert(1, vec![vec![used(EAST, false), used(SHARED, true)]]);
    topology
}

/// The pixels of one column or row that have a colour.
struct Drawn(Vec<[u8; 3]>, u32);

fn picture(features: &[Made], topology: &Topology) -> Drawn {
    let stored: Vec<Stored<'_>> = features
        .iter()
        .enumerate()
        .map(|(place, one)| Stored {
            cell: "TEST",
            place,
            class: one.class,
            record: &one.record,
            pieces: &one.pieces,
        })
        .collect();
    let picture = draw(&stored, topology, &request())
        .map(super::Painted::of)
        .unwrap();
    assert!(!picture.left_out.contains_key("AreaBoundary"));
    // Each row starts with its filter byte.
    let pixels = super::rows(&picture)
        .chunks(picture.width as usize * 3 + 1)
        .flat_map(|row| row[1..].as_chunks::<3>().0)
        .copied()
        .collect();
    Drawn(pixels, picture.width)
}

impl Drawn {
    fn at(&self, x: u32, y: u32) -> [u8; 3] {
        self.0[(y * self.1 + x) as usize]
    }

    /// Whether the column near `x` differs from the fill somewhere: a thin dashed line is a mix
    /// of its colour and the fill.
    fn lined(&self, x: u32) -> bool {
        let fill = self.at(25, 50);
        (10..90).any(|y| (x.saturating_sub(1)..=x + 1).any(|x| self.at(x, y) != fill))
    }

    /// Whether the column near `x` has the colour somewhere between the top and bottom.
    fn column(&self, x: u32, colour: [u8; 3]) -> bool {
        (10..90).any(|y| (x.saturating_sub(1)..=x + 1).any(|x| self.at(x, y) == colour))
    }
}

fn contour() -> [u8; 3] {
    colours(Palette::Day).0["DEPSC"]
}

/// SPEC-0272, criterion 3.
#[test]
fn the_safety_contour_runs_between_safe_and_unsafe_water_only() {
    let unsafe_and_safe = [depth_area(0.0, 0.0, 2.0), depth_area(1.0, 10.0, 20.0)];
    let drawn = picture(&unsafe_and_safe, &two_squares());
    assert!(drawn.column(100, contour()));
    assert!(!drawn.column(1, contour()) && !drawn.column(198, contour()));
    for same in [(10.0, 20.0), (0.0, 2.0)] {
        let both = [
            depth_area(0.0, same.0, same.1),
            depth_area(1.0, same.0, same.1),
        ];
        assert!(!picture(&both, &two_squares()).column(100, contour()));
    }
}

/// A dredged area, whose outline the rules ask for.
fn dredged(west: f64) -> Made {
    let values = Values {
        depth_from: Value::Given(10.0),
        ..Values::default()
    };
    made(
        Class::DredgedArea,
        "DredgedArea",
        square(west, west + 1.0),
        values,
    )
}

/// SPEC-0272, criteria 4 and 5.
#[test]
fn outlines_follow_the_edges_but_not_the_masked_or_the_limit_of_the_data() {
    let mut features = [dredged(0.0)];
    // Its pieces are cut in the middle.
    let mut second = dredged(0.0).pieces;
    features[0].pieces[0].shape = square(0.0, 0.5);
    second[0].shape = square(0.5, 1.0);
    features[0].pieces.append(&mut second);
    let mut topology = two_squares();
    topology.features.remove(&1);
    let drawn = picture(&features, &topology);
    assert!(drawn.lined(98), "no outline along the shared edge");
    assert!(!drawn.lined(50), "a line along the cut");
    for (masked, data_limit) in [(true, false), (false, true)] {
        let runs = topology.features.get_mut(&0).unwrap();
        runs[0][1].masked = masked;
        runs[0][1].data_limit = data_limit;
        let drawn = picture(&features, &topology);
        assert!(!drawn.lined(98));
        assert!(drawn.lined(1));
    }
}

/// SPEC-0272, criterion 3: the edges that the rules name are the ones drawn.
#[test]
fn a_spatial_reference_names_the_edges_of_a_line() {
    let read = instructions::read(
        "LineStyle:_simple_,0,0.64,DEPSC;SpatialReference:Curve/e7;\
         SpatialReference:Curve/e9,false;LineInstruction:_simple_;ClearGeometry;\
         LineInstruction:_simple_",
    );
    let [Draw::Edges(_, _, edges), Draw::Line(..)] = &read.draws[..] else {
        panic!("{read:?}");
    };
    assert_eq!(edges, &[7, 9]);
}
