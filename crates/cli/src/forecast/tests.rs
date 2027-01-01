//! What the words of `forecast download` ask for.

use std::ffi::OsString;

use engine_api::{
    Amount, CurrentDepth, ForecastModel, ForecastQuality, Measure, Sampled, Source, WaterProduct,
    WaterRun,
};

use super::{Request, name, request, shown, source};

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

// SPEC-0253, criterion 5
#[test]
fn a_request_by_email_is_asked_72_hours_at_a_degree_when_not_said() {
    let asked = |words: &str| {
        let words: Vec<OsString> = words.split(' ').map(OsString::from).collect();
        match request(&words) {
            Some(Request::Email(wanted, spacing)) => {
                Some((wanted.model, wanted.hours, wanted.step, spacing))
            }
            _ => None,
        }
    };
    assert_eq!(
        asked("request 47 -130 50 -125"),
        Some((ForecastModel::Gfs, 72, 6, 1.0))
    );
    assert_eq!(
        asked("request 47 -130 50 -125 --model ifs --spacing 0.5 --hours 48 --step 12"),
        Some((ForecastModel::Ifs, 48, 12, 0.5))
    );
    assert_eq!(asked("download 47 -130 50 -125 --spacing 1"), None);
    let what = |words: &str| {
        let words: Vec<OsString> = words.split(' ').map(OsString::from).collect();
        let Some(Request::Email(wanted, _)) = request(&words) else {
            panic!("an email");
        };
        let area = wanted.area;
        (
            [area.south, area.west, area.north, area.east],
            wanted.wind,
            wanted.waves,
        )
    };
    let area = [47.0, -130.0, 50.0, -125.0];
    assert_eq!(what("request 47 -130 50 -125"), (area, true, true));
    assert_eq!(what("request 47 -130 50 -125 --wind"), (area, true, false));
    assert_eq!(what("request 47 -130 50 -125 --waves"), (area, false, true));
}

// SPEC-0261, criterion 1
#[test]
fn a_current_and_a_water_level_are_written_with_what_qualifies_them() {
    let water = |product| {
        source(&Source::Water(WaterRun {
            product,
            area: "San_Francisco_Bay".to_owned(),
            start: 0,
            issued: 0,
        }))
    };
    assert_eq!(
        water(WaterProduct::Current {
            depth: 4.5,
            kind: CurrentDepth::BelowSurface
        }),
        "current at 4.5 m (BelowSurface) of San_Francisco_Bay issued 1970-01-01T00:00:00.000Z"
    );
    assert_eq!(
        water(WaterProduct::Level {
            datum: 12,
            epsg: false
        }),
        "water level above S-100 datum 12 of San_Francisco_Bay issued 1970-01-01T00:00:00.000Z"
    );
    assert_eq!(name(Measure::Current), "current");
    assert_eq!(name(Measure::WaterLevel), "water level");
    let current = Sampled {
        measure: Measure::Current,
        quality: ForecastQuality::Exact,
        amount: Some(Amount::Current {
            speed: 1.25,
            towards: std::f64::consts::FRAC_PI_2,
        }),
    };
    assert_eq!(shown(&current), "1.25 m/s towards 90 deg (exact)");
}
