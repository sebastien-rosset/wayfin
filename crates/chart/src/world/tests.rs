//! SPEC-0286, criteria 2 and 3.

use std::io::Write as _;

use engine_api::{Area, WorldMapError};
use flate2::{Compression, write::ZlibEncoder};
use proptest::prelude::*;

use super::World;

fn packed(bytes: &[u8]) -> Vec<u8> {
    let mut out = ZlibEncoder::new(Vec::new(), Compression::default());
    out.write_all(bytes).expect("packed");
    out.finish().expect("packed")
}

fn varint(value: i64, out: &mut Vec<u8>) {
    let mut value = ((value << 1) ^ (value >> 63)).cast_unsigned();
    while value >= 128 {
        out.push(u8::try_from(value & 127).expect("seven bits") | 128);
        value >>= 7;
    }
    out.push(u8::try_from(value).expect("seven bits"));
}

/// One triangle whose first corner is given, in degrees.
fn triangle(longitude: i64, latitude: i64) -> Vec<u8> {
    let mut out = Vec::new();
    varint(1, &mut out);
    varint(3, &mut out);
    let steps = [
        (longitude * 10_000, latitude * 10_000),
        (10_000, 0),
        (0, 10_000),
    ];
    for (x, y) in steps {
        varint(x, &mut out);
        varint(y, &mut out);
    }
    packed(&out)
}

/// A file of levels of 90°, 30° and 5° with these tiles of (level, layer, x, y, block).
fn file(tiles: &[(u8, u8, u16, u16, Vec<u8>)]) -> Vec<u8> {
    let mut out = b"WORLDMAP1\n".to_vec();
    for text in ["2027-01-01", "credit"] {
        out.extend(u16::try_from(text.len()).expect("short").to_le_bytes());
        out.extend(text.as_bytes());
    }
    out.push(3);
    for (side, rank) in [(90_u16, 1_u8), (30, 5), (5, 99)] {
        out.extend(side.to_le_bytes());
        out.push(rank);
    }
    // The less important first, as the reader has to order them.
    let names = packed(b"7\t-122.9000\t47.0000\tOlympia\n0\t-122.3000\t47.6000\tSeattle\n");
    out.extend(u32::try_from(names.len()).expect("short").to_le_bytes());
    out.extend(u32::try_from(tiles.len()).expect("few").to_le_bytes());
    for (level, layer, x, y, block) in tiles {
        out.push(*level);
        out.push(*layer);
        out.extend(x.to_le_bytes());
        out.extend(y.to_le_bytes());
        out.extend(u32::try_from(block.len()).expect("short").to_le_bytes());
    }
    out.extend(names);
    for tile in tiles {
        out.extend(&tile.4);
    }
    out
}

/// The 5° tile around Seattle, its lake, and one far away.
fn sample() -> Vec<u8> {
    file(&[
        (2, 0, 11, 27, triangle(-123, 47)),
        (2, 1, 11, 27, triangle(-122, 47)),
        (2, 0, 71, 18, triangle(176, 1)),
    ])
}

const PUGET: Area = Area {
    south: 47.0,
    north: 48.0,
    west: -123.0,
    east: -122.0,
};

#[test]
fn the_tiles_and_names_of_an_area_are_read() {
    let world = World::open(sample()).expect("a map");
    world.check().expect("sound");
    let map = world.read(&PUGET, 2).expect("read");
    assert_eq!(map.made, "2027-01-01");
    assert_eq!(map.credit, "credit");
    assert_eq!((map.land.len(), map.lakes.len()), (1, 1));
    assert!((map.land[0][0].longitude_degrees() + 123.0).abs() < 1e-9);
    assert!((map.land[0][2].latitude_degrees() - 48.0).abs() < 1e-9);
    let names: Vec<_> = map.names.iter().map(|name| name.name.as_str()).collect();
    assert_eq!(names, ["Seattle", "Olympia"]);
    let coarse = world.read(&PUGET, 0).expect("read");
    assert!(coarse.land.is_empty());
    assert_eq!(coarse.names.len(), 1, "only the important name");
}

#[test]
fn an_area_across_180_has_the_tiles_of_both_sides() {
    let world = World::open(sample()).expect("a map");
    let area = Area {
        south: 0.0,
        north: 2.0,
        west: 177.0,
        east: -177.0,
    };
    let map = world.read(&area, 2).expect("read");
    assert_eq!(map.land.len(), 1);
    assert!(map.names.is_empty());
}

#[test]
fn what_is_not_an_area_a_level_or_a_map_is_refused() {
    let world = World::open(sample()).expect("a map");
    assert_eq!(world.read(&PUGET, 3), Err(WorldMapError::BadRequest));
    let upside_down = Area {
        south: 49.0,
        ..PUGET
    };
    assert_eq!(world.read(&upside_down, 0), Err(WorldMapError::BadRequest));
    let whole = sample();
    let cut = whole[..whole.len() - 1].to_vec();
    for bytes in [b"".to_vec(), b"PK".to_vec(), cut] {
        assert!(World::open(bytes).is_err());
    }
    let broken = file(&[(2, 0, 11, 27, b"not zlib".to_vec())]);
    assert!(World::open(broken).expect("a directory").check().is_err());
    let off = file(&[(2, 0, 11, 27, triangle(500, 0))]);
    assert!(World::open(off).expect("a directory").check().is_err());
}

#[test]
fn the_west_edge_of_the_world_stays_in_the_west() {
    let bytes = file(&[(2, 0, 0, 18, triangle(-180, 0))]);
    let area = Area {
        south: 0.0,
        north: 2.0,
        west: -180.0,
        east: -178.0,
    };
    let map = World::open(bytes)
        .expect("a map")
        .read(&area, 2)
        .expect("read");
    assert!(map.land[0].iter().all(|at| at.longitude_degrees() < -178.0));
}

#[test]
fn an_area_across_180_reaches_the_first_tile_and_the_last() {
    let bytes = file(&[
        (2, 0, 0, 18, triangle(-179, 1)),
        (2, 0, 71, 18, triangle(176, 1)),
    ]);
    let area = Area {
        south: 0.0,
        north: 2.0,
        west: 177.0,
        east: -177.0,
    };
    let map = World::open(bytes)
        .expect("a map")
        .read(&area, 2)
        .expect("read");
    assert_eq!(map.land.len(), 2);
}

#[test]
fn what_is_over_a_limit_or_cannot_be_is_refused() {
    assert!(World::open(vec![0; super::MAX_WORLD_BYTES + 1]).is_err());
    let bomb = packed(&vec![0; (32 << 20) + 1]);
    // No ring of fewer than three points, nothing after the rings.
    let mut empty_rings = Vec::new();
    varint(1000, &mut empty_rings);
    empty_rings.resize(2000, 0);
    let mut trailing = Vec::new();
    varint(0, &mut trailing);
    trailing.push(0);
    for block in [bomb, packed(&empty_rings), packed(&trailing)] {
        let world = World::open(file(&[(2, 0, 11, 27, block)])).expect("a directory");
        assert!(world.check().is_err());
    }
    let twice = (2, 0, 11, 27, triangle(-123, 47));
    assert!(World::open(file(&[twice.clone(), twice])).is_err());
    let mut undated = sample();
    let at = undated
        .iter()
        .position(|&byte| byte == b'2')
        .expect("a day");
    undated[at] = b'z';
    assert!(World::open(undated).is_err());
}

proptest! {
    #[test]
    fn reading_any_bytes_does_not_panic(
        at in 0..400_usize,
        byte in any::<u8>(),
        block in proptest::collection::vec(any::<u8>(), 0..60),
    ) {
        let mut bytes = file(&[(2, 0, 11, 27, packed(&block))]);
        if let Some(changed) = bytes.get_mut(at) {
            *changed = byte;
        }
        if let Ok(world) = World::open(bytes) {
            let _ = world.check();
            let _ = world.read(&PUGET, 2);
        }
    }
}
