//! SPEC-0270, criteria 7 to 9: a picture through `engine-api`.

use std::path::{Path, PathBuf};

use chart::model::Cell;
use engine_api::{ChartPictureError, ChartPictureRequest, ChartPictures, Palette};

use super::{Dir, cell, header};

fn catalogue() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../third-party-data/iho/s101-portrayal-catalogue-2.0.0")
}

/// A cell of one depth area over a degree square, 20 m deep.
fn deep_water() -> Cell {
    let base = cell("TEST", 10.0, 50.0, 20.0, 0, None);
    let mut area = base.features()[1].clone();
    area.name = "DepthArea".into();
    Cell::new(
        header("TEST", None),
        base.nodes().to_vec(),
        base.edges().to_vec(),
        Vec::new(),
        vec![area],
    )
    .unwrap()
}

/// SPEC-0270, criteria 7 to 9.
#[test]
fn a_picture_of_an_installed_cell_is_drawn_and_nothing_is_saved() {
    let dir = Dir::new();
    dir.add(&deep_water());
    let charts = engine::charts(&dir.0).unwrap();
    let before = std::fs::read(dir.0.join("charts.db")).unwrap();

    let mut request = ChartPictureRequest::new("TEST", catalogue());
    request.width = 200;
    let day = charts.draw_chart(&request).unwrap();
    assert_eq!(day.width, 200);
    assert!(day.png.starts_with(b"\x89PNG"));
    assert_eq!(day.features_drawn, 1);
    assert_eq!(day.rules_failed, 0);

    request.palette = Palette::Night;
    assert_ne!(charts.draw_chart(&request).unwrap().png, day.png);
    assert_eq!(std::fs::read(dir.0.join("charts.db")).unwrap(), before);

    request.cell = "OTHER".to_owned();
    assert_eq!(
        charts.draw_chart(&request),
        Err(ChartPictureError::UnknownCell("OTHER".to_owned()))
    );
}
