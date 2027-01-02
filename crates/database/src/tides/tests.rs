#![allow(clippy::expect_used)]

use engine_api::{Position, TideKind, TideStation};

use envstore::harmonic::Line;

use super::{Kept, Term, Tides};

// SPEC-0256, criterion 2; SPEC-0283, criterion 8
#[test]
fn what_is_kept_is_read_back() {
    let data = std::env::temp_dir().join(format!("tide-store-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    std::fs::create_dir_all(&data).expect("a directory");
    let kept = Kept {
        station: TideStation {
            id: "A".to_owned(),
            name: "a".to_owned(),
            position: Position::from_degrees(47.5, -122.5).expect("a place"),
            kind: TideKind::Height,
            datum: Some("LAT".to_owned()),
            attribution: Some("by someone".to_owned()),
            reference: None,
        },
        mean: 2.0,
        constituents: vec![
            Term {
                name: "M2".to_owned(),
                amplitude: 1.0,
                phase: 0.5,
                line: None,
            },
            Term {
                name: "MA2".to_owned(),
                amplitude: 0.1,
                phase: 0.5,
                line: Some(Line {
                    doodson: [2, 0, -1, 0, 0, 0, 0],
                    members: vec![("M2".to_owned(), 1.0)],
                }),
            },
        ],
        high_water: Some(1.5),
        offsets: None,
    };
    Tides::open(&data)
        .expect("made")
        .put(std::slice::from_ref(&kept))
        .expect("kept");
    let store = Tides::open(&data).expect("opened");
    assert_eq!(
        store.stations().expect("read"),
        std::slice::from_ref(&kept.station)
    );
    assert_eq!(
        store.heights().expect("read"),
        [super::HeightStation {
            station: kept.station.clone(),
            mean: kept.mean,
            high_water: Some(1.5),
        }]
    );
    assert_eq!(store.station("A").expect("read"), Some(kept));
    assert_eq!(store.station("B").expect("read"), None);
}
