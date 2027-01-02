use engine_api::{Area, ChartSet, Download, ForecastModel};

use super::*;

fn wanted(model: ForecastModel, waves: bool, hours: u32, step: u32) -> Download {
    Download {
        model,
        area: Area {
            south: 0.0,
            north: 10.0,
            west: 175.0,
            east: -175.0,
        },
        wind: true,
        waves,
        hours,
        step,
    }
}

// SPEC-0280, criterion 3; SPEC-0305, criterion 8; SPEC-0355, criterion 8
#[test]
fn a_forecast_is_estimated_by_its_source() {
    use ForecastModel::{Aifs, Arome, Gfs, Hrrr, IconEu, Ifs};
    // 41 by 41 points, twenty-one fields, 41 times; the area crosses 180.
    assert_eq!(forecast(&wanted(Gfs, true, 120, 3)), 1_908_837);
    assert_eq!(forecast(&wanted(Ifs, true, 120, 6)), 163_800_000);
    assert_eq!(forecast(&wanted(Aifs, false, 120, 6)), 68_250_000);
    assert_eq!(forecast(&wanted(Arome, false, 48, 3)), 81_600_000);
    assert_eq!(forecast(&wanted(Hrrr, false, 18, 3)), 11_256_000);
    assert_eq!(forecast(&wanted(IconEu, false, 48, 3)), 147_700_000);
}

// SPEC-0280, criterion 3
#[test]
fn a_chart_set_is_estimated_by_its_kind() {
    let of = |word: &str| chart_set(word.parse::<ChartSet>().expect("a set"));
    assert_eq!(of("all"), 800_000_000);
    assert_eq!((of("AK"), of("cgd17")), (200_000_000, 200_000_000));
    assert_eq!((of("cgd13"), of("WA")), (100_000_000, 70_000_000));
}

// SPEC-0280, criterion 3: a request that is out of range is still estimated, to be refused later.
#[test]
fn a_request_out_of_range_is_estimated_without_overflow() {
    let mut huge = wanted(ForecastModel::Gfs, true, u32::MAX, 1);
    huge.area.north = 1e300;
    assert!(forecast(&huge) > 1_000_000_000_000);
    huge.area.north = f64::NAN;
    assert!(forecast(&huge) > 0);
}
