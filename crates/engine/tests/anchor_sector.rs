//! SPEC-0347: a sector of an anchor watch, and the radius that is suggested.

#![allow(clippy::expect_used)]

use std::path::PathBuf;

use engine_api::{AnchorRefused, AnchorSector, Engine, Safety};
use geodesy::Position;

fn data(name: &str) -> PathBuf {
    let directory = std::env::temp_dir().join(format!("sector-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).expect("made");
    directory
}

fn sector() -> AnchorSector {
    AnchorSector { from: 0.5, to: 2.5 }
}

// SPEC-0347, criteria 3 and 4.
#[test]
fn a_sector_is_kept_over_a_restart() {
    let directory = data("kept");
    let anchor = Position::from_degrees(48.0, -4.0).expect("a position");
    let engine = engine::start(&directory).expect("an engine");
    let safety = engine.safety("deck");
    assert_eq!(
        safety.set_anchor_sector(Some(sector())),
        Err(AnchorRefused::NotWatching)
    );
    safety.set_anchor(Some(anchor), 40.0).expect("set");
    let narrow = AnchorSector { from: 0.0, to: 0.1 };
    assert_eq!(
        safety.set_anchor_sector(Some(narrow)),
        Err(AnchorRefused::Sector)
    );
    // Bearings outside 0 to 360 are the same bearings.
    let turned = AnchorSector {
        from: 0.5 - std::f64::consts::TAU,
        to: 2.5 + std::f64::consts::TAU,
    };
    safety.set_anchor_sector(Some(turned)).expect("set");
    drop(safety);
    drop(engine);

    let engine = engine::start(&directory).expect("an engine");
    // Read back once the document has been read.
    let start = std::time::Instant::now();
    let kept = loop {
        let view = engine.read();
        if let Some(sector) = view.anchor().and_then(|watch| watch.sector) {
            break sector;
        }
        assert!(start.elapsed().as_secs() < 30);
        std::thread::yield_now();
    };
    assert!((kept.from - 0.5).abs() < 1e-9 && (kept.to - 2.5).abs() < 1e-9);
    engine
        .safety("deck")
        .set_anchor_sector(None)
        .expect("cleared");
    assert!(
        engine
            .read()
            .anchor()
            .and_then(|watch| watch.sector)
            .is_none()
    );
}

// SPEC-0347, criteria 5 and 6.
#[test]
fn a_radius_is_suggested_from_the_rode_and_the_depth() {
    let engine = engine::start(&data("suggest")).expect("an engine");
    let safety = engine.safety("deck");
    let found = safety
        .suggest_anchor_radius(50.0, Some(30.0))
        .expect("suggested");
    assert!((found.radius - 45.0).abs() < 1e-9);
    assert!((found.depth - 30.0).abs() < 1e-9);
    assert_eq!((found.fall, found.from_bow), (0.0, None));
    assert_eq!(
        safety.suggest_anchor_radius(50.0, None),
        Err(AnchorRefused::NoDepth)
    );
    assert_eq!(
        safety.suggest_anchor_radius(20.0, Some(30.0)),
        Err(AnchorRefused::Rode)
    );
    assert_eq!(
        safety.suggest_anchor_radius(50.0, Some(-30.0)),
        Err(AnchorRefused::NoDepth)
    );
}

// SPEC-0347, criterion 5: the fall of the tide ahead widens the swing.
#[test]
fn a_fall_of_the_tide_is_taken_from_the_depth() {
    let directory = data("fall");
    let position = Position::from_degrees(48.0, -4.0).expect("a position");
    database::tides::Tides::open(&directory)
        .expect("a store")
        .put(&[database::tides::Kept {
            station: engine_api::TideStation {
                reference: None,
                id: "T1".into(),
                name: "Test".into(),
                position,
                kind: engine_api::TideKind::Height,
                datum: Some("MLLW".into()),
                attribution: None,
            },
            mean: 0.0,
            constituents: vec![database::tides::Term {
                name: "M2".into(),
                amplitude: 3.0,
                phase: 0.0,
                line: None,
            }],
            high_water: None,
            offsets: None,
        }])
        .expect("kept");
    let engine = engine::start(&directory).expect("an engine");
    engine
        .give_position(&engine_api::AppFix {
            position,
            speed: None,
            course: None,
            age_ms: 0,
        })
        .expect("taken");
    let safety = engine.safety("deck");
    let start = std::time::Instant::now();
    let found = loop {
        let found = safety
            .suggest_anchor_radius(50.0, Some(30.0))
            .expect("suggested");
        if found.fall > 0.0 {
            break found;
        }
        assert!(start.elapsed().as_secs() < 30);
        std::thread::yield_now();
    };
    assert!(found.radius > 45.0, "{found:?}");
}
