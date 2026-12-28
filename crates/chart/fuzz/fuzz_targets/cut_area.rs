//! SPEC-0187, criterion 8: any rings as an area to cut.

#![no_main]

use chart::pieces::{Point, covers, cut_area, cut_line};
use libfuzzer_sys::fuzz_target;

/// Each position is eight bytes; a ring ends at a position of one repeated byte.
fn rings(bytes: &[u8]) -> Vec<Vec<Point>> {
    let mut rings = vec![Vec::new()];
    for chunk in bytes.chunks_exact(8) {
        if chunk.iter().all(|&b| b == chunk[0]) {
            rings.push(Vec::new());
            continue;
        }
        let word = |at: usize| {
            i32::from_le_bytes([chunk[at], chunk[at + 1], chunk[at + 2], chunk[at + 3]])
        };
        if let Some(ring) = rings.last_mut() {
            ring.push(Point {
                longitude: word(0) % 1_800_000_001,
                latitude: word(4) % 900_000_001,
            });
        }
    }
    rings
}

fuzz_target!(|bytes: &[u8]| {
    let rings = rings(bytes);
    let total: usize = rings.iter().map(Vec::len).sum();
    if let Some(ring) = rings.first() {
        let _ = cut_line(ring);
        if let Some(&at) = ring.first() {
            let _ = covers(&rings, at);
        }
    }
    let pieces = cut_area(rings.clone());
    let held: usize = pieces.iter().flatten().map(Vec::len).sum();
    assert!(held <= 4 * total, "{held} of {total}");
});
