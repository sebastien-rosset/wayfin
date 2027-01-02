#![allow(clippy::panic)]

use engine_api::{
    Area, Download, ForecastChange, ForecastError, ForecastModel, ForecastRead, utc_millis,
};

use super::contained;
use super::testing::{Answer, Directory, serve};

const RECORDED: [&[u8]; 3] = [
    include_bytes!("../../tests/data/nomads/wind-f000.grib2"),
    include_bytes!("../../tests/data/nomads/wind-f003.grib2"),
    include_bytes!("../../tests/data/nomads/wind-f006.grib2"),
];

/// SPEC-0261, criterion 7: a reader that fails refuses the file and does not end the program.
#[test]
fn a_reader_that_panics_refuses_the_file() {
    let failed = contained::<()>(|| panic!("as a defect in the reader would"));
    assert!(matches!(failed, Err(ForecastError::Refused(why)) if why.contains("reader failed")));
}

/// A recorded run of 2026-12-30 as if it had started ten days before: each message's reference day.
fn ten_days_before(file: &[u8]) -> Vec<u8> {
    let mut file = file.to_vec();
    let mut start = 0;
    while start + 32 < file.len() {
        let length = u64::from_be_bytes(file[start + 8..start + 16].try_into().expect("eight"));
        // Section 1 follows the 16 bytes of section 0; its 16th byte is the day.
        file[start + 16 + 15] = 20;
        start += usize::try_from(length).expect("a length");
    }
    file
}

/// SPEC-0340, criterion 6: a download removes what the rule marks, an import of a file does not.
#[test]
fn a_download_removes_past_runs_and_an_import_none() {
    let (source, _) = serve(|path| {
        if path.contains("t12z") && path.contains("filter_gfs_0p25") {
            let hour = ["f000", "f003", "f006"]
                .iter()
                .position(|hour| path.contains(&format!("{hour}&")))
                .expect("a recorded hour");
            Answer::Body(200, RECORDED[hour].to_vec())
        } else {
            Answer::Body(404, Vec::new())
        }
    });
    let directory = Directory::new();
    let mut forecasts = directory.open(&source);
    forecasts
        .import(&ten_days_before(RECORDED[0]))
        .expect("old");
    forecasts.import(RECORDED[0]).expect("new");
    assert_eq!(forecasts.datasets().expect("list").len(), 2);

    let request = Download {
        model: ForecastModel::Gfs,
        area: Area {
            south: 47.0,
            north: 49.0,
            west: -125.0,
            east: -122.0,
        },
        wind: true,
        waves: false,
        hours: 6,
        step: 3,
    };
    forecasts
        .download(&request, &mut |_, _| true)
        .expect("download");

    let datasets = forecasts.datasets().expect("list");
    assert_eq!(datasets.len(), 1, "{datasets:?}");
    assert_eq!(
        datasets[0].source.run(),
        utc_millis("2026-12-30T12:00:00Z").expect("a time")
    );
}
