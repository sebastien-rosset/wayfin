//! Tests of the arguments of `chart draw` (SPEC-0270, criterion 9).

#![allow(clippy::unwrap_used, clippy::float_cmp)]

use std::ffi::OsString;

use engine_api::{ChartLayer, DisplayCategory, Distance, Palette};

use super::{Request, request, run};

fn of(words: &str) -> Option<Request> {
    let words: Vec<OsString> = words.split_whitespace().map(OsString::from).collect();
    request(&words)
}

/// SPEC-0270, criterion 9.
#[test]
fn every_option_is_read() {
    let read = of(
        "draw US5 rules out.png --area 1 2 3 4 --width 300 --palette dusk --safety-contour 5 \
         --shallow-contour 2 --deep-contour 30 --four-shades --at 2027-07-01T00:00:00Z \
         --until 2027-08-01T00:00:00Z",
    )
    .unwrap();
    let picture = read.picture;
    assert_eq!(picture.cells, ["US5"]);
    assert_eq!(picture.catalogue.as_os_str(), "rules");
    assert_eq!(read.to.as_os_str(), "out.png");
    let area = picture.area.unwrap();
    assert_eq!(
        (area.south, area.west, area.north, area.east),
        (1.0, 2.0, 3.0, 4.0)
    );
    assert_eq!((picture.width, picture.palette), (300, Palette::Dusk));
    let metres = |metres| Some(Distance::from_metres(metres));
    assert_eq!(picture.safety_contour, metres(5.0));
    assert_eq!(picture.shallow_contour, metres(2.0));
    assert_eq!(picture.deep_contour, metres(30.0));
    assert_eq!(picture.four_shades, Some(true));
    // SPEC-0297, criterion 5.
    assert_eq!(
        picture.at,
        engine_api::utc_millis("2027-07-01T00:00:00Z").map(engine_api::When::Utc)
    );
    // SPEC-0297, criterion 7.
    assert_eq!(
        picture.until,
        engine_api::utc_millis("2027-08-01T00:00:00Z").map(engine_api::When::Utc)
    );
    for (word, palette) in [("day", Palette::Day), ("night", Palette::Night)] {
        let read = of(&format!("draw a b c --palette {word}")).unwrap();
        assert_eq!(read.picture.palette, palette);
    }
}

/// SPEC-0270, criterion 9.
#[test]
fn what_cannot_be_read_is_refused() {
    for words in [
        "",
        "draw a b",
        "paint a b c",
        "draw a b c --width wide",
        "draw a b c --palette noon",
        "draw a b c --area 1 2 3",
        "draw a b c --safety-contour NaN",
        "draw a b c --safety-contour",
        "draw a b c --unknown",
    ] {
        assert!(of(words).is_none(), "{words}");
    }
}

/// SPEC-0270, criterion 9.
#[test]
fn a_cell_that_is_not_installed_is_said_and_nothing_is_written() {
    let data = std::env::temp_dir().join(format!("chart-draw-{}", std::process::id()));
    std::fs::create_dir_all(&data).unwrap();
    let out = data.join("out.png");
    let read = of(&format!("draw NONE rules {}", out.display())).unwrap();
    let why = run(&data, &read).unwrap_err();
    assert!(why.contains("NONE"), "{why}");
    assert!(!out.exists());
    std::fs::remove_dir_all(data).unwrap();
}

/// SPEC-0276, criterion 6.
#[test]
fn cells_are_named_with_commas_between_them() {
    let read = of("draw US5A,US5B rules out.png").unwrap();
    assert_eq!(read.picture.cells, ["US5A", "US5B"]);
}

/// SPEC-0277, criterion 7.
#[test]
fn currents_are_asked_for_with_a_folder_and_a_time() {
    let read = of("draw US5 rules out.png --currents s111 2026-12-31T12:00:00Z").unwrap();
    let currents = read.picture.currents.unwrap();
    assert_eq!(currents.catalogue.as_os_str(), "s111");
    assert_eq!(
        Some(currents.at),
        engine_api::utc_millis("2026-12-31T12:00:00Z").map(engine_api::When::Utc)
    );
    assert!(of("draw US5 rules out.png --currents s111").is_none());
    assert!(of("draw US5 rules out.png --currents s111 noon").is_none());
}

/// SPEC-0278, criterion 6.
#[test]
fn layers_are_hidden_by_name() {
    let read = of(
        "draw US5 rules out.png --hide soundings,lights,information,restricted-areas,caution-areas,light-sectors",
    )
    .unwrap();
    assert_eq!(
        read.picture.hidden,
        vec![
            ChartLayer::ShallowPattern,
            ChartLayer::DataQuality,
            ChartLayer::Soundings,
            ChartLayer::Lights,
            ChartLayer::Information,
            ChartLayer::RestrictedAreas,
            ChartLayer::CautionAreas,
            ChartLayer::LightSectors,
        ]
    );
    // SPEC-0278, criterion 7: the two overlays are left out until they are asked for.
    let hidden = |text: &str| of(text).unwrap().picture.hidden;
    assert_eq!(
        hidden("draw US5 rules out.png"),
        [ChartLayer::ShallowPattern, ChartLayer::DataQuality]
    );
    assert_eq!(
        hidden("draw US5 rules out.png --show data-quality"),
        [ChartLayer::ShallowPattern]
    );
    assert!(hidden("draw US5 rules out.png --show shallow-pattern,data-quality").is_empty());
    assert!(of("draw US5 rules out.png --show").is_none());
    assert!(of("draw US5 rules out.png --show lights").is_none());
    assert!(of("draw US5 rules out.png --hide").is_none());
    assert!(of("draw US5 rules out.png --hide buoys").is_none());
}

/// SPEC-0321, criterion 4.
#[test]
fn the_display_settings_are_read() {
    let read = of(
        "draw US5 rules out.png --category standard --boundaries symbolized --symbols simplified \
         --full-light-lines --no-shallow-water-dangers \
         --hide important-text,names,light-descriptions,other-text,contour-labels",
    )
    .unwrap()
    .picture;
    assert_eq!(read.category, DisplayCategory::Standard);
    assert_eq!(read.plain_boundaries, Some(false));
    assert_eq!(read.simplified_symbols, Some(true));
    assert_eq!(read.full_light_lines, Some(true));
    assert_eq!(read.shallow_water_dangers, Some(false));
    assert_eq!(
        read.hidden[2..],
        [
            ChartLayer::ImportantText,
            ChartLayer::Names,
            ChartLayer::LightDescriptions,
            ChartLayer::OtherText,
            ChartLayer::ContourLabels,
        ]
    );
    let category = |text: &str| of(text).unwrap().picture.category;
    assert_eq!(category("draw US5 rules out.png"), DisplayCategory::All);
    assert_eq!(
        category("draw US5 rules out.png --category base"),
        DisplayCategory::Base
    );
    assert_eq!(
        category("draw US5 rules out.png --category all"),
        DisplayCategory::All
    );
    let other = of("draw US5 rules out.png --boundaries plain --symbols paper")
        .unwrap()
        .picture;
    assert_eq!(other.plain_boundaries, Some(true));
    assert_eq!(other.simplified_symbols, Some(false));
    assert_eq!(other.full_light_lines, None);
    for wrong in [
        "--category none",
        "--category",
        "--boundaries x",
        "--symbols x",
    ] {
        assert!(
            of(&format!("draw US5 rules out.png {wrong}")).is_none(),
            "{wrong}"
        );
    }
}

/// SPEC-0282, criterion 9: what is written is the renderer's picture. Needs a graphics adapter.
#[cfg(feature = "graphics")]
#[test]
fn the_picture_is_drawn_by_the_renderer() {
    let picture = engine_api::ChartPicture {
        width: 16,
        height: 16,
        ..engine_api::ChartPicture::default()
    };
    let drawn = chart_render::Renderer::new()
        .unwrap()
        .png(&picture)
        .unwrap();
    assert_eq!(super::png(&picture).unwrap(), drawn);
}

/// SPEC-0323, criterion 7.
#[test]
fn a_picture_from_tiles_and_its_frames_are_asked_for() {
    let read = of("draw US5 rules out.png --tiles --frames 30").unwrap();
    assert!(read.tiles && read.frames == 30);
    assert!(!of("draw US5 rules out.png").unwrap().tiles);
    // Frames are of the tiles.
    assert!(of("draw US5 rules out.png --frames 30").is_none());
    assert!(of("draw US5 rules out.png --tiles --frames 20000").is_none());
}

/// SPEC-0323, criterion 7.
#[test]
fn the_times_of_frames_are_summed_up() {
    let mut times: Vec<_> = (1..=201)
        .rev()
        .map(std::time::Duration::from_millis)
        .collect();
    assert_eq!(
        super::timing(&mut times),
        "201 frames: median 101.0 ms, 99th percentile 199.0 ms"
    );
}
