//! SPEC-0220: any bytes imported as a forecast, and what was kept of them sampled.
#![no_main]

use engine_api::When;
use engine_api::{ForecastChange, ForecastRead, Position};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|bytes: &[u8]| {
    let data = std::env::temp_dir().join(format!("forecast-fuzz-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    if std::fs::create_dir_all(&data).is_err() {
        return;
    }
    let Ok(mut forecasts) = engine::forecasts(&data) else {
        return;
    };
    let _ = forecasts.import(bytes);
    let Ok(datasets) = forecasts.datasets() else {
        return;
    };
    for dataset in datasets {
        let places = [
            (dataset.area.south, dataset.area.west, dataset.first),
            (dataset.area.north, dataset.area.east, dataset.last),
            (0.0, 180.0, i64::MAX),
        ];
        let asked: Vec<_> = places
            .iter()
            .filter_map(|&(latitude, longitude, time)| {
                Position::from_degrees(latitude, longitude)
                    .ok()
                    .map(|position| (position, When::Utc(time)))
            })
            .collect();
        // One time that is refused refuses the whole request, so each is asked alone.
        for one in asked.chunks(1) {
            let _ = forecasts.sample(one);
        }
    }
});
