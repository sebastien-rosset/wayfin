//! SPEC-0270, criteria 7 to 9: a picture through `engine-api`.

use std::path::{Path, PathBuf};

use chart::model::{Attribute, Cell, Class, Code, Geometry, Values};
use engine_api::{
    Area, ChartCurrents, ChartPictureError, ChartPictureRequest, ChartPictures, Palette, When,
};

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
    assert!(!day.shapes.is_empty());
    assert_eq!(day.features_drawn, 1);
    assert_eq!(day.rules_failed, 0);

    request.palette = Palette::Night;
    assert_ne!(charts.draw_chart(&request).unwrap().shapes, day.shapes);
    assert_eq!(std::fs::read(dir.0.join("charts.db")).unwrap(), before);

    request.cells = vec!["OTHER".to_owned()];
    assert_eq!(
        charts.draw_chart(&request),
        Err(ChartPictureError::UnknownCell("OTHER".to_owned()))
    );
}

/// SPEC-0276, criteria 3 to 5.
#[test]
fn several_cells_are_drawn_once_each_and_only_installed_ones() {
    let dir = Dir::new();
    dir.add(&deep_water());
    let charts = engine::charts(&dir.0).unwrap();
    let mut request = ChartPictureRequest::new("TEST", catalogue());
    request.width = 200;
    let once = charts.draw_chart(&request).unwrap();
    request.cells.push("TEST".to_owned());
    assert_eq!(charts.draw_chart(&request).unwrap(), once);

    request.cells.push("OTHER".to_owned());
    assert_eq!(
        charts.draw_chart(&request),
        Err(ChartPictureError::UnknownCell("OTHER".to_owned()))
    );
    for cells in [Vec::new(), (0..17).map(|n| n.to_string()).collect()] {
        request.cells = cells;
        assert_eq!(charts.draw_chart(&request), Err(ChartPictureError::Size));
    }
}

/// SPEC-0277, criteria 4 and 5.
#[test]
fn the_stream_of_the_forecasts_is_drawn_at_the_time_asked_for() {
    let dir = Dir::new();
    dir.add(&deep_water());
    let file = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../s100-grid/tests/data/s111-1.0-noaa.h5"
    );
    let data = s100_grid::Dataset::open(std::fs::read(file).unwrap()).unwrap();
    let (grid, first, issued) = (data.grid(), data.times()[0], data.issued().unwrap());
    database::forecast::Forecasts::open(&dir.0)
        .unwrap()
        .add(data.fields().map(|field| Ok(field.unwrap())))
        .unwrap();
    let charts = engine::charts(&dir.0).unwrap();

    // A catalogue whose arrows are all alike.
    let folder = dir.0.join("s111");
    std::fs::create_dir_all(folder.join("Symbols")).unwrap();
    std::fs::create_dir_all(folder.join("ColorProfiles")).unwrap();
    let colours = "<colorProfile><palette name=\"Day\"><item token=\"SCBN1\"><srgb><red>9</red>\
        <green>9</green><blue>9</blue></srgb></item></palette></colorProfile>";
    std::fs::write(folder.join("ColorProfiles/colorProfile.xml"), colours).unwrap();
    for band in 1..=9 {
        let svg = "<svg><path d=\"M -1,0 L 1,0 L 0,-5 Z\" class=\"fSCBN1\"/></svg>";
        std::fs::write(folder.join(format!("Symbols/SCAROW0{band}.svg")), svg).unwrap();
    }

    let mut request = ChartPictureRequest::new("TEST", catalogue());
    request.width = 400;
    request.area = Some(Area {
        south: grid.south,
        west: grid.west,
        north: grid.south + 0.05,
        east: grid.west + 0.05,
    });
    let without = charts.draw_chart(&request).unwrap();
    assert_eq!((without.arrows, without.issued.len()), (0, 0));

    let at = first * 1000;
    request.currents = Some(ChartCurrents {
        catalogue: folder.clone(),
        at: When::Utc(at),
    });
    let with = charts.draw_chart(&request).unwrap();
    assert!(with.arrows > 0);
    assert_eq!(with.issued, [issued * 1000]);
    assert_ne!(with.shapes, without.shapes);

    // Before the first time of the forecast there is nothing to draw.
    request.currents = Some(ChartCurrents {
        catalogue: folder,
        at: When::Utc(at - 86_400_000),
    });
    let before = charts.draw_chart(&request).unwrap();
    assert_eq!(before.arrows, 0);
    assert_eq!(before.shapes, without.shapes);
}

/// SPEC-0297, criterion 7: a range that names only its end starts now.
#[test]
fn a_range_with_no_start_runs_from_now() {
    // The test reads the clock that the engine takes "now" from.
    #[allow(clippy::disallowed_methods)]
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap();
    let now = i64::try_from(now.as_millis()).unwrap();
    let after = |days: i64| now + days * 86_400_000;
    let starts = engine_api::utc_text(after(30))[..10].replace('-', "");

    // The same water, charted from a month on.
    let base = deep_water();
    let mut area = base.features()[0].clone();
    area.name = "SpecialPurposeGeneralBuoy".into();
    area.class = Class::Other;
    area.values = Values::default();
    area.geometry = Geometry::Point(0);
    area.attributes.push(Attribute {
        code: Code::Name("fixedDateRange.dateStart".into()),
        text: starts,
        national: false,
    });
    let dated = Cell::new(
        header("TEST", None),
        base.nodes().to_vec(),
        base.edges().to_vec(),
        Vec::new(),
        vec![area],
    )
    .unwrap();
    let dir = Dir::new();
    dir.add(&dated);
    let charts = engine::charts(&dir.0).unwrap();

    let mut request = ChartPictureRequest::new("TEST", catalogue());
    request.width = 200;
    // About the buoy, on the first node of the cell.
    request.area = Some(Area {
        south: 49.9,
        west: 9.9,
        north: 50.1,
        east: 10.1,
    });
    assert_eq!(charts.draw_chart(&request).unwrap().features_drawn, 0);
    request.until = Some(When::Utc(after(60)));
    let range = charts.draw_chart(&request).unwrap();
    assert_eq!(range.features_drawn, 1);
    assert!(range.other_day);
}
