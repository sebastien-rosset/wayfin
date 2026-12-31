//! What the words of `forecast download` ask for.

use std::ffi::OsString;

use engine_api::ForecastModel;

use super::{Request, request};

fn asked(words: &str) -> (ForecastModel, u32, u32) {
    let words: Vec<OsString> = words.split(' ').map(OsString::from).collect();
    let Some(Request::Download(download)) = request(&words) else {
        panic!("a download");
    };
    (download.model, download.hours, download.step)
}

// SPEC-0223, criterion 4
#[test]
fn arome_is_asked_48_hours_in_steps_of_3_when_not_said() {
    let area = "download 47 -5 49 -3";
    assert_eq!(
        asked(&format!("{area} --model arome")),
        (ForecastModel::Arome, 48, 3)
    );
    assert_eq!(
        asked(&format!("{area} --model arome --hours 24 --step 1")),
        (ForecastModel::Arome, 24, 1)
    );
    // The others are as before.
    assert_eq!(asked(area), (ForecastModel::Gfs, 120, 3));
    assert_eq!(
        asked(&format!("{area} --model ifs")),
        (ForecastModel::Ifs, 120, 6)
    );
}

// SPEC-0224, criterion 6
#[test]
fn hrrr_is_asked_18_hours_in_steps_of_3_when_not_said() {
    assert_eq!(
        asked("download 47 -125 49 -123 --model hrrr"),
        (ForecastModel::Hrrr, 18, 3)
    );
}

// SPEC-0225, criterion 6
#[test]
fn icon_eu_is_asked_48_hours_in_steps_of_3_when_not_said() {
    assert_eq!(
        asked("download 47 -5 49 -3 --model icon-eu"),
        (ForecastModel::IconEu, 48, 3)
    );
}
