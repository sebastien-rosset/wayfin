//! SPEC-0270, criteria 3 and 7: a picture of a NOAA cell, compiled from its source.

#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::Command;

use chart::query::Stored;
use database::chart::Charts;
use engine_api::ChartPictureRequest;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// SPEC-0270, criteria 3 and 7; SPEC-0272, criterion 7.
#[test]
fn a_noaa_harbour_cell_is_drawn() {
    let data = std::env::temp_dir().join(format!("picture-{}", std::process::id()));
    std::fs::create_dir_all(&data).unwrap();
    let compiled = Command::new(env!("CARGO_BIN_EXE_chart-compiler"))
        .arg("compile")
        .arg(root().join("third-party-data/noaa/enc-wa/US5SEARI"))
        .arg(&data)
        .output()
        .unwrap();
    assert!(compiled.status.success(), "{compiled:?}");

    let found = Charts::open(&data)
        .unwrap()
        .whole_cell("US5SEARI")
        .unwrap()
        .unwrap();
    let stored: Vec<Stored<'_>> = found
        .features
        .iter()
        .map(|one| Stored {
            cell: &one.cell,
            place: one.place,
            class: one.class,
            record: &one.record,
            pieces: &one.pieces,
        })
        .collect();
    let request = ChartPictureRequest::new(
        "US5SEARI",
        root().join("third-party-data/iho/s101-portrayal-catalogue-2.0.0"),
    );
    let picture = chart::portray::draw(&stored, &found.topology, &request).unwrap();
    std::fs::remove_dir_all(data).unwrap();

    assert!(picture.features_drawn > 100, "{}", picture.features_drawn);
    assert!(picture.rules_failed < 20, "{}", picture.rules_failed);
    // SPEC-0273, criterion 3: every symbol asked for is in the catalogue.
    assert!(!picture.left_out.contains_key("PointInstruction"));
    // SPEC-0289, criterion 1, and SPEC-0284, criterion 4: its texts and patterns are drawn.
    assert!(!picture.left_out.contains_key("TextInstruction"));
    assert!(!picture.left_out.contains_key("AreaFillReference"));
    let texts = picture
        .shapes
        .iter()
        .filter(|shape| matches!(shape, engine_api::PictureShape::Text { .. }));
    assert!(texts.count() > 5);
    assert!(!picture.left_out.contains_key("AreaBoundary"));
    // Depth areas share edges.
    let mut uses = std::collections::HashMap::<u32, usize>::new();
    for used in found.topology.features.values().flatten().flatten() {
        assert!(found.topology.edges.contains_key(&used.edge));
        *uses.entry(used.edge).or_default() += 1;
    }
    assert!(uses.values().any(|&users| users > 1));
}
