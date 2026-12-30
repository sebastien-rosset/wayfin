//! How long the routing index of a passage area takes to build (SPEC-0195): a coast of many
//! depth areas, with islands, on a chart that covers part of it in more detail.

use chart::index::Index;
use chart::model::{Class, Code, FeatureId, Header, Value, Values};
use chart::pieces::{Piece, Point, Shape};
use chart::query::Stored;
use chart::record::Record;
use criterion::{Criterion, criterion_group, criterion_main};
use engine_api::{Area, ChartValue};

/// Depth areas along each side of the area.
const AREAS: u32 = 40;
/// Positions along each side of a depth area.
const POSITIONS: u32 = 25;
/// The side of the whole area, in degrees.
const SIDE: f64 = 0.2;

struct Thing {
    cell: &'static str,
    class: Class,
    record: Record,
    pieces: Vec<Piece>,
}

fn thing(cell: &'static str, class: Class, ring: Vec<Point>, values: Values) -> Thing {
    Thing {
        cell,
        class,
        record: Record {
            id: FeatureId {
                agency: 1,
                number: 1,
                subdivision: 0,
            },
            source: Code::Number(1),
            name: "".into(),
            values,
            attributes: Vec::new(),
            written: Vec::new(),
            links: Vec::new(),
            qualities: Vec::new(),
        },
        pieces: vec![Piece {
            shape: Shape::Area(vec![ring]),
            quality: Default::default(),
        }],
    }
}

/// A place by degrees east and north of the south-west corner.
fn point(east: f64, north: f64) -> Point {
    Point {
        longitude: ((10.0 + east) * 1e7).round() as i32,
        latitude: ((50.0 + north) * 1e7).round() as i32,
    }
}

/// A square with wavy sides. Neighbours share each side, as depth areas of a chart do.
fn patch(column: u32, row: u32) -> Vec<Point> {
    let side = SIDE / f64::from(AREAS);
    let wavy = |x: f64, y: f64| {
        let wave = side / 8.0;
        point(
            x + wave * (y / side * std::f64::consts::TAU).sin(),
            y + wave * (x / side * std::f64::consts::TAU).sin(),
        )
    };
    let (west, south) = (f64::from(column) * side, f64::from(row) * side);
    let along = |i: u32| side * f64::from(i) / f64::from(POSITIONS);
    let n = 0..POSITIONS;
    n.clone()
        .map(|i| wavy(west + along(i), south))
        .chain(n.clone().map(|i| wavy(west + side, south + along(i))))
        .chain(
            n.clone()
                .map(|i| wavy(west + side - along(i), south + side)),
        )
        .chain(n.map(|i| wavy(west, south + side - along(i))))
        .collect()
}

fn coast() -> Vec<Thing> {
    let square = |side: f64| {
        vec![
            point(0.0, 0.0),
            point(side, 0.0),
            point(side, side),
            point(0.0, side),
        ]
    };
    let covered = |cell, side| {
        let values = Values {
            coverage_category: Value::Given(1),
            ..Values::default()
        };
        thing(cell, Class::Coverage, square(side), values)
    };
    let mut things = vec![covered("A", SIDE), covered("B", SIDE / 2.0)];
    for column in 0..AREAS {
        for row in 0..AREAS {
            let cell = if column < AREAS / 2 && row < AREAS / 2 {
                "B"
            } else {
                "A"
            };
            let (class, depth) = if (column * 7 + row * 3) % 11 == 0 {
                (Class::Land, Value::Absent)
            } else {
                (
                    Class::DepthArea,
                    Value::Given(f64::from((column + row) % 20)),
                )
            };
            let values = Values {
                depth_from: depth,
                ..Values::default()
            };
            things.push(thing(cell, class, patch(column, row), values));
        }
    }
    things
}

fn index(c: &mut Criterion) {
    let things = coast();
    let stored: Vec<Stored<'_>> = things
        .iter()
        .enumerate()
        .map(|(place, t)| Stored {
            cell: t.cell,
            place,
            class: t.class,
            record: &t.record,
            pieces: &t.pieces,
        })
        .collect();
    let cells: Vec<Header> = [("A", 3), ("B", 5)]
        .into_iter()
        .map(|(name, usage)| Header {
            name: name.to_owned(),
            agency: 1,
            edition: 1,
            update: 0,
            issued: (2026, 1, 1),
            behind: None,
            usage: ChartValue::Given(usage),
            scale: ChartValue::Given(20_000),
            vertical_datum: ChartValue::Absent,
            sounding_datum: ChartValue::Given(12),
            signing: Default::default(),
        })
        .collect();
    let area = Area {
        south: 50.0,
        north: 50.0 + SIDE,
        west: 10.0,
        east: 10.0 + SIDE,
    };
    assert!(
        Index::build(&area, &stored, &cells).is_ok(),
        "the coast is within the bounds"
    );
    let mut group = c.benchmark_group("routing index");
    group.sample_size(10);
    group.bench_function("build", |b| {
        b.iter(|| Index::build(&area, &stored, &cells));
    });
    group.finish();
}

criterion_group!(benches, index);
criterion_main!(benches);
