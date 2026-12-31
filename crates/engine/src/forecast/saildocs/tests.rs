//! SPEC-0253: the text of a request to Saildocs.

use engine_api::{Area, Download, ForecastError, ForecastModel};

use super::request;

fn wanted() -> Download {
    Download {
        model: ForecastModel::Gfs,
        area: Area {
            south: 47.0,
            north: 50.0,
            west: -130.0,
            east: -125.0,
        },
        wind: true,
        waves: true,
        hours: 48,
        step: 6,
    }
}

// SPEC-0253, criteria 1 and 3
#[test]
fn a_request_says_what_is_wanted_and_how_large_the_reply_is() {
    let asked = request(&wanted(), 0.5).expect("a request");
    assert_eq!(asked.to, "query@saildocs.com");
    assert_eq!(
        asked.body,
        "send GFS:47N,50N,130W,125W|0.5,0.5|0,6..48|WIND,PRMSL,GUST,HTSGW,DIRPW,PERPW"
    );
    // 7 by 11 points, 9 times, 7 values.
    assert_eq!(asked.estimated_bytes, 7 * 11 * 9 * 7 * 3 / 2);

    let mut ifs = wanted();
    ifs.model = ForecastModel::Ifs;
    ifs.waves = false;
    ifs.hours = 24;
    ifs.step = 24;
    let asked = request(&ifs, 1.0).expect("a request");
    assert_eq!(
        asked.body,
        "send ECMWF:47N,50N,130W,125W|1,1|0,24|WIND,MSLP"
    );
    // 4 by 6 points, 2 times, 3 values.
    assert_eq!(asked.estimated_bytes, 4 * 6 * 2 * 3 * 3 / 2);

    ifs.wind = false;
    ifs.waves = true;
    let asked = request(&ifs, 2.0).expect("a request");
    assert!(asked.body.ends_with("|2,2|0,24|HTSGW,DIRPW,PERPW"));
}

// SPEC-0253, criterion 2
#[test]
fn the_area_is_widened_to_whole_degrees() {
    let body = |south, north, west, east| {
        let mut download = wanted();
        download.area = Area {
            south,
            north,
            west,
            east,
        };
        let body = request(&download, 1.0).expect("a request").body;
        body.split(['|', ':']).nth(1).expect("an area").to_owned()
    };
    assert_eq!(body(-17.5, -0.5, -0.5, 0.5), "18S,0N,1W,1E");
    assert_eq!(body(10.2, 11.0, 170.5, -170.5), "10N,11N,170E,170W");
}

// SPEC-0253, criterion 4
#[test]
fn what_saildocs_is_not_asked_for_is_refused() {
    let changes: [fn(&mut Download); 10] = [
        |r| r.model = ForecastModel::Arome,
        |r| (r.wind, r.waves) = (false, false),
        |r| (r.area.south, r.area.north) = (50.0, 47.0),
        |r| r.area.east = 200.0,
        |r| (r.area.west, r.area.east) = (-180.0, 180.0),
        |r| r.area.east = r.area.west,
        |r| (r.step, r.hours) = (1, 24),
        |r| r.hours = 50,
        |r| r.hours = 186,
        |r| r.hours = 0,
    ];
    for change in changes {
        let mut download = wanted();
        change(&mut download);
        let result = request(&download, 1.0);
        assert!(
            matches!(result, Err(ForecastError::BadRequest(_))),
            "{download:?}: {result:?}"
        );
    }
    // All but a part of a degree of the world, which widening would turn into a strip.
    for (west, east) in [(10.8, 10.2), (-129.5, -129.8)] {
        let mut download = wanted();
        (download.area.west, download.area.east) = (west, east);
        assert!(request(&download, 1.0).is_err(), "{west} {east}");
    }
    assert!(request(&wanted(), 0.3).is_err());
    let mut ifs = wanted();
    ifs.model = ForecastModel::Ifs;
    ifs.hours = 150;
    assert!(request(&ifs, 1.0).is_err());
}
