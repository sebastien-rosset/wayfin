//! SPEC-0281: downloading NOAA's current forecasts, against a server of the tests.

#![allow(clippy::expect_used)]

use std::sync::{Arc, Mutex};

use engine_api::{
    Area, CurrentModelDownload, CurrentsDownloaded, ForecastChange, ForecastError, ForecastRead,
    utc_millis,
};

use super::{MODELS, Model, estimate, model};
use crate::forecast::nomads::Source;
use crate::forecast::testing::{Answer, Directory, paths, serve};

/// The Golden Gate, which the test file of SPEC-0260 covers.
const GATE: Area = Area {
    south: 37.75,
    north: 37.85,
    west: -122.55,
    east: -122.4,
};

const BAY: &[Model] = &[model("sfbofs", [37.1, -123.4, 38.5, -121.4], 1, 100)];
const WHOLE: &[Model] = &[Model {
    whole: true,
    ..model("ngofs2", [37.1, -123.4, 38.5, -121.4], 1, 100)
}];

fn file() -> Vec<u8> {
    let path = format!(
        "{}/../s100-grid/tests/data/s111-1.0-noaa.h5",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read(path).expect("test file")
}

fn catalogue() -> Vec<u8> {
    let tile = |name: &str, south: f64, west: f64| {
        format!(
            "<d><S111_DatasetDiscoveryMetadata><fileName>{name}</fileName><boundingBox>\
             <westBoundLongitude><Decimal>{west}</Decimal></westBoundLongitude>\
             <eastBoundLongitude><Decimal>{}</Decimal></eastBoundLongitude>\
             <southBoundLatitude><Decimal>{south}</Decimal></southBoundLatitude>\
             <northBoundLatitude><Decimal>{}</Decimal></northBoundLatitude>\
             </boundingBox></S111_DatasetDiscoveryMetadata></d>",
            west + 0.3,
            south + 0.3
        )
    };
    format!(
        "<c>{}{}{}</c>",
        tile("gate.h5", 37.7, -122.6),
        tile("also.h5", 37.8, -122.5),
        tile("far.h5", 38.1, -121.8)
    )
    .into_bytes()
}

fn listing(prefix: &str, hours: &[u8]) -> Vec<u8> {
    let folders: String = hours
        .iter()
        .map(|hour| format!("<CommonPrefixes><Prefix>{prefix}{hour:02}/</Prefix></CommonPrefixes>"))
        .collect();
    format!("<ListBucketResult>{folders}</ListBucketResult>").into_bytes()
}

/// NOAA's bucket: today's runs of 09 and 15, the later one not all there. `missing` is not found.
fn server(missing: &'static str) -> (Source, crate::forecast::testing::Asked) {
    let (mut source, asked) = serve(move |path| {
        if let Some((_, prefix)) = path.split_once("prefix=") {
            let hours: &[u8] = if prefix.ends_with("/2026/12/30/") {
                &[9, 15]
            } else {
                &[]
            };
            return Answer::Body(200, listing(prefix, hours));
        }
        let absent = path.contains("/15/") || (!missing.is_empty() && path.ends_with(missing));
        if absent {
            Answer::Body(404, Vec::new())
        } else if path.ends_with("CATALOG.XML") {
            Answer::Body(200, catalogue())
        } else {
            Answer::Body(200, file())
        }
    });
    source.current_models = BAY;
    (source, asked)
}

fn run(directory: &Directory, source: &Source, area: Area) -> CurrentsDownloaded {
    directory
        .open(source)
        .download_currents(area, &mut |_, _| true)
        .expect("downloaded")
}

fn only(done: &CurrentsDownloaded) -> &CurrentModelDownload {
    assert_eq!(done.models.len(), 1, "{done:?}");
    &done.models[0]
}

/// Criteria 1, 2 and 4: the tiles that touch the area, of the run that is all there, once.
#[test]
fn the_touching_tiles_of_the_latest_complete_run_are_kept_once() {
    let directory = Directory::new();
    let (source, asked) = server("");
    let done = run(&directory, &source, GATE);
    let model = only(&done);
    assert_eq!(
        (model.model.as_str(), model.run, model.files, model.held),
        ("sfbofs", utc_millis("2026-12-30T09:00:00Z"), 2, 0)
    );
    assert_eq!(model.bytes, 2 * file().len() as u64);
    assert_eq!(model.failed, None);
    let paths_asked = paths(&asked);
    assert!(
        paths_asked
            .iter()
            .any(|p| p.ends_with("/09/dcf2/tiles/gate.h5"))
    );
    assert!(!paths_asked.iter().any(|p| p.ends_with("far.h5")));
    let listed = directory.open(&source).datasets().expect("list");
    assert_eq!(listed.len(), 1);

    let again = run(&directory, &source, GATE);
    assert_eq!((only(&again).files, only(&again).held), (0, 2));
    assert_eq!(only(&again).bytes, 0);
}

/// Criterion 4.
#[test]
fn a_tile_that_fails_does_not_stop_the_others() {
    let directory = Directory::new();
    let (source, _) = server("gate.h5");
    let done = run(&directory, &source, GATE);
    let model = only(&done);
    assert_eq!(model.files, 1);
    assert!(
        model
            .failed
            .as_deref()
            .is_some_and(|why| why.starts_with("gate.h5")),
        "{model:?}"
    );
}

/// Criteria 2 and 3: a model with no run, and an area beside every tile.
#[test]
fn no_run_is_a_failure_and_no_tile_is_not() {
    let directory = Directory::new();
    let (source, _) = server("CATALOG.XML");
    let done = run(&directory, &source, GATE);
    assert_eq!(only(&done).run, None);
    assert!(only(&done).failed.is_some());

    let (source, _) = server("");
    let beside = Area {
        south: 37.2,
        north: 37.3,
        west: -123.3,
        east: -123.2,
    };
    let done = run(&directory, &source, beside);
    assert_eq!((only(&done).files, only(&done).failed.clone()), (0, None));
    assert!(only(&done).run.is_some());
}

/// Criterion 3.
#[test]
fn an_area_no_model_covers_is_refused_and_nothing_is_asked() {
    let directory = Directory::new();
    let (source, asked) = server("");
    let refused = directory.open(&source).download_currents(
        Area {
            south: 0.0,
            north: 1.0,
            west: 0.0,
            east: 1.0,
        },
        &mut |_, _| true,
    );
    assert!(matches!(refused, Err(ForecastError::BadRequest(_))));
    assert!(paths(&asked).is_empty());
}

/// Criterion 5.
#[test]
fn a_caller_that_stops_is_asked_no_more() {
    let directory = Directory::new();
    let (source, asked) = server("");
    let told = Arc::new(Mutex::new(0));
    let done = directory
        .open(&source)
        .download_currents(GATE, &mut |done, _| {
            *told.lock().expect("lock") += 1;
            done == 0
        })
        .expect("downloaded");
    assert!(done.stopped);
    assert!(!paths(&asked).iter().any(|p| p.ends_with("also.h5")));
}

/// Criterion 7.
#[test]
fn a_damaged_catalogue_fetches_nothing() {
    let directory = Directory::new();
    let (mut source, asked) = serve(|path| {
        if let Some((_, prefix)) = path.split_once("prefix=") {
            Answer::Body(200, listing(prefix, &[9]))
        } else {
            Answer::Body(200, b"<c>".to_vec())
        }
    });
    source.current_models = BAY;
    let done = run(&directory, &source, GATE);
    assert!(only(&done).failed.is_some());
    assert!(!paths(&asked).iter().any(|p| p.ends_with(".h5")));
}

/// Criterion 1: of a model with no catalogue, the whole file is fetched and the area's part kept.
#[test]
fn a_whole_file_is_cut_to_the_area() {
    let directory = Directory::new();
    let (mut source, asked) = server("");
    source.current_models = WHOLE;
    let small = Area {
        south: 37.8,
        north: 37.82,
        west: -122.5,
        east: -122.48,
    };
    let done = run(&directory, &source, small);
    assert_eq!((only(&done).files, only(&done).failed.clone()), (1, None));
    assert!(
        paths(&asked)
            .iter()
            .any(|p| p.ends_with("/09/dcf2/regional/111US00_NGOFS2_20261230T09Z.h5"))
    );
    let listed = directory.open(&source).datasets().expect("list");
    let kept = listed[0].area;
    assert!(kept.north - kept.south < 0.05, "{kept:?}");

    let again = run(&directory, &source, small);
    assert_eq!((only(&again).files, only(&again).held), (0, 1));
}

/// Criterion 6.
#[test]
fn the_size_is_estimated_from_what_the_area_shares_with_each_model() {
    let bay = estimate(GATE);
    // 0.015 square degrees of SFBOFS at 7 MB, and next to nothing of the ocean models.
    assert!((100_000..120_000).contains(&bay), "{bay}");
    let lake = Area {
        south: 44.0,
        north: 44.1,
        west: -87.0,
        east: -86.9,
    };
    assert!(estimate(lake) >= 125_000_000);
    assert_eq!(MODELS.len(), 14);
}
