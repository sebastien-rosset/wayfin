//! Tests for SPEC-0171 in the pipeline.

use super::*;

/// PGN 127505 in a sentence: the first fuel tank at 50 percent, from address 35.
fn tank() -> Vec<u8> {
    sentence("PCDIN,01F211,00000000,23,00D430FFFFFFFFFF")
}

fn tank_source(pipeline: &Pipeline) -> Option<String> {
    let key = Key::own("tanks.fuel.0.currentLevel").expect("path");
    pipeline
        .cell()
        .load()
        .selected(&key)
        .map(|s| s.as_str().to_owned())
}

// Criterion 6.
#[test]
fn a_late_connection_comes_after_a_live_one_on_a_path_without_a_table() {
    let live = documents::tier(100, Duration::ZERO, false);
    let late = documents::tier(1, Duration::from_secs(5), false);
    let mut p = pipeline(&["a", "b"]);
    p.prefer(&[(1, live), (0, late)]);
    line(&mut p, 0, 0, tank());
    line(&mut p, 1, 0, tank());
    p.tick(ms(100));
    assert_eq!(tank_source(&p).as_deref(), Some("nmea2000:b:35.0:127505"));
    p.prefer(&[(0, documents::tier(1, Duration::ZERO, false)), (1, live)]);
    p.tick(ms(200));
    assert_eq!(tank_source(&p).as_deref(), Some("nmea2000:a:35.0:127505"));
}
