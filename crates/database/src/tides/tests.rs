#![allow(clippy::expect_used)]

use engine_api::{Position, TideKind, TideStation};

use super::{Kept, Tides};

// SPEC-0256, criterion 2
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
        },
        mean: 2.0,
        constituents: vec![("M2".to_owned(), 1.0, 0.5)],
    };
    Tides::open(&data).expect("made").put(&kept).expect("kept");
    let store = Tides::open(&data).expect("opened");
    assert_eq!(
        store.stations().expect("read"),
        std::slice::from_ref(&kept.station)
    );
    assert_eq!(store.station("A").expect("read"), Some(kept));
    assert_eq!(store.station("B").expect("read"), None);
}
