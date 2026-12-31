//! SPEC-0230, criteria 6 and 7: what turbulence costs a leg.

use chart::model::{Attribute, Code, FeatureId, Values};
use chart::pieces::Piece;
use chart::record::Record;

use super::*;

fn origin() -> Position {
    Position::from_degrees(50.0, 10.0).unwrap()
}

fn record(category: Option<u8>) -> Record {
    Record {
        id: FeatureId {
            agency: 1,
            number: 1,
            subdivision: 0,
        },
        source: Code::Number(1),
        name: "".into(),
        values: Values::default(),
        attributes: category
            .map(|category| Attribute {
                code: Code::Number(69),
                text: category.to_string(),
                national: false,
            })
            .into_iter()
            .collect(),
        written: Vec::new(),
        links: Vec::new(),
        qualities: Vec::new(),
    }
}

/// The extra of a leg 2 km east of the origin, with a point of each category at `north` metres
/// beside its middle.
fn cost(things: &[(Option<u8>, f64)]) -> f64 {
    let plane = Plane::at(origin());
    let records: Vec<Record> = things
        .iter()
        .map(|&(category, _)| record(category))
        .collect();
    let pieces: Vec<Vec<Piece>> = things
        .iter()
        .map(|&(_, north)| {
            vec![Piece {
                shape: Shape::Point(plane.point(Xy {
                    x: 1000.0,
                    y: north,
                })),
                quality: Default::default(),
            }]
        })
        .collect();
    let features: Vec<Stored<'_>> = (0..)
        .zip(records.iter().zip(&pieces))
        .map(|(place, (record, pieces))| Stored {
            cell: "A",
            place,
            class: Class::WaterTurbulence,
            record,
            pieces,
        })
        .collect();
    extra(&rough(&features), &plane, Xy { x: 2000.0, y: 0.0 })
}

#[test]
fn breakers_and_bombora_cost_twice_what_the_rest_do() {
    // Through a point, a weight of 1 adds the reach: from nothing to 1 and back over 500 m each.
    let breakers = cost(&[(Some(1), 0.0)]);
    assert!((breakers - 500.0).abs() < 5.0, "{breakers}");
    assert!((cost(&[(Some(5), 0.0)]) - breakers).abs() < 1e-9);
    for category in [Some(2), Some(3), Some(4), None] {
        let found = cost(&[(category, 0.0)]);
        assert!(
            (found - breakers / 2.0).abs() < 1e-9,
            "{category:?} {found}"
        );
    }
}

#[test]
fn where_things_overlap_the_dearest_counts() {
    let one = cost(&[(Some(1), 0.0)]);
    assert!((cost(&[(Some(1), 0.0), (Some(1), 0.0)]) - one).abs() < 1e-9);
    assert!((cost(&[(Some(1), 0.0), (Some(2), 0.0)]) - one).abs() < 1e-9);
}

#[test]
fn nothing_is_added_beyond_the_reach() {
    assert!(cost(&[(Some(1), 501.0)]) == 0.0);
    assert!(cost(&[(Some(1), 400.0)]) > 0.0);
    assert!(cost(&[]) == 0.0);
}

#[test]
fn places_to_go_by_are_just_out_of_reach() {
    let plane = Plane::at(origin());
    let pieces = [Piece {
        shape: Shape::Point(plane.point(Xy { x: 0.0, y: 0.0 })),
        quality: Default::default(),
    }];
    let one = record(None);
    let features = [Stored {
        cell: "A",
        place: 0,
        class: Class::WaterTurbulence,
        record: &one,
        pieces: &pieces,
    }];
    let found = places(&rough(&features));
    assert_eq!(found.len(), 8);
    for place in found {
        let at = plane.xy(Point::new(place));
        assert!((at.x.hypot(at.y) - 520.0).abs() < 1.0, "{at:?}");
    }
}
