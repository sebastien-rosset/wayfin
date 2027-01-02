//! SPEC-0224, against an answer recorded from NOAA's GRIB filter, its forecast time changed for the
//! other hours.

use engine_api::{
    Area, Download, Downloaded, ForecastChange, ForecastError, ForecastModel, ForecastRead,
    Measure, Position, Product, When, utc_millis,
};

use crate::forecast::testing::{Answer, Directory, paths, serve, without};

const RECORDED: &[u8] = include_bytes!("../../../tests/data/hrrr/f006.grib2");

/// The recorded answer as that of another hour: octets 19 to 22 of each section 4.
fn answer(hour: u32) -> Vec<u8> {
    let mut bytes = RECORDED.to_vec();
    let mut message = 0;
    while message < bytes.len() {
        let length = u64::from_be_bytes(bytes[message + 8..message + 16].try_into().expect("8"));
        let end = message + usize::try_from(length).expect("small");
        let mut at = message + 16;
        while at + 4 < end {
            let size = u32::from_be_bytes(bytes[at..at + 4].try_into().expect("4"));
            if bytes[at + 4] == 4 {
                bytes[at + 18..at + 22].copy_from_slice(&hour.to_be_bytes());
            }
            at += size as usize;
        }
        message = end;
    }
    bytes
}

/// The answers of the run of 00 UTC of 31 December, which is all that is there.
fn published(path: &str) -> Answer {
    let hour = path
        .split_once("file=hrrr.t00z.wrfsfcf")
        .and_then(|(_, rest)| rest.get(..2))
        .and_then(|hour| hour.parse().ok());
    match hour {
        Some(hour) if path.contains("hrrr.20261231") => Answer::Body(200, answer(hour)),
        _ => Answer::Body(404, Vec::new()),
    }
}

fn request() -> Download {
    Download {
        model: ForecastModel::Hrrr,
        area: Area {
            south: 47.5,
            north: 48.5,
            west: -124.0,
            east: -123.0,
        },
        wind: true,
        waves: true,
        hours: 12,
        step: 6,
    }
}

fn source(
    server: fn(&str) -> Answer,
) -> (
    crate::forecast::nomads::Source,
    crate::forecast::testing::Asked,
) {
    let (mut source, asked) = serve(server);
    source.now = || utc_millis("2026-12-31T02:30:00Z").expect("a time");
    (source, asked)
}

fn run(directory: &Directory, source: &crate::forecast::nomads::Source) -> Downloaded {
    directory
        .open(source)
        .download(&request(), &mut |_, _| true)
        .expect("a download")
}

// SPEC-0224, criteria 3 and 4; SPEC-0305, criterion 7
#[test]
fn hrrr_is_downloaded_from_the_filter_and_cut_to_the_area() {
    let directory = Directory::new();
    let (source, asked) = source(published);
    let done = run(&directory, &source);
    let [wind] = done.products.as_slice() else {
        panic!("one model: {done:?}");
    };
    assert_eq!(wind.product, Product::Wind);
    assert_eq!(wind.run, utc_millis("2026-12-31T00:00:00Z"));
    assert_eq!((&wind.hours[..], &wind.failed), (&[0, 6, 12][..], &None));

    let asked = paths(&asked);
    // The runs of 02 and 01 UTC are not there; then the last hour, and the others.
    assert_eq!(asked.len(), 5, "{asked:?}");
    assert_eq!(
        asked[2],
        "/filter_hrrr_2d.pl?dir=%2Fhrrr.20261231%2Fconus&file=hrrr.t00z.wrfsfcf12.grib2\
         &var_UGRD=on&var_VGRD=on&var_GUST=on&var_MSLMA=on&var_TCDC=on&var_PRATE=on\
         &var_LCDC=on&var_MCDC=on&var_HCDC=on&var_VIS=on\
         &var_CRAIN=on&var_CFRZR=on&var_CICEP=on&var_CSNOW=on\
         &lev_10_m_above_ground=on&lev_surface=on&lev_mean_sea_level=on\
         &lev_entire_atmosphere=on&lev_low_cloud_layer=on\
         &lev_middle_cloud_layer=on&lev_high_cloud_layer=on&subregion=&leftlon=-124.1&rightlon=-122.9\
         &toplat=48.6&bottomlat=47.4"
    );

    let datasets = directory.open(&source).datasets().expect("datasets");
    let [dataset] = datasets.as_slice() else {
        panic!("one dataset: {datasets:?}");
    };
    let area = dataset.area;
    assert!(area.south <= 47.5 && area.south > 47.46, "{area:?}");
    assert!(area.north >= 48.5 && area.north < 48.54, "{area:?}");
    assert!(area.west <= -124.0 && area.west > -124.04, "{area:?}");
    assert!(area.east >= -123.0 && area.east < -122.96, "{area:?}");
    assert_eq!(
        dataset.measures,
        [
            Measure::Wind,
            Measure::Gust,
            Measure::Pressure,
            Measure::CloudCover,
            Measure::LowCloud,
            Measure::MiddleCloud,
            Measure::HighCloud,
            Measure::Precipitation,
            Measure::PrecipitationType,
            Measure::Visibility
        ]
    );
    // The margin asked for leaves values at the corners of the area.
    let at = utc_millis("2026-12-31T06:00:00Z").expect("a time");
    for (latitude, longitude) in [(47.5, -124.0), (48.5, -123.0)] {
        let place = Position::from_degrees(latitude, longitude).expect("a place");
        let samples = directory
            .open(&source)
            .sample(&[(place, When::Utc(at))])
            .expect("sample");
        for value in &samples[0][0].values {
            assert!(value.amount.is_some(), "{latitude} {longitude}: {value:?}");
        }
    }
}

// SPEC-0224, criterion 3: nothing outside HRRR's grid is asked for.
#[test]
fn an_area_past_hrrr_is_asked_up_to_its_edges() {
    let directory = Directory::new();
    let (source, asked) = source(|_| Answer::Body(404, Vec::new()));
    let cases = [
        // Across the antimeridian.
        (
            (20.0, 170.0, 60.0, -100.0),
            "leftlon=-134.1&rightlon=-99.9&toplat=52.6&bottomlat=21.1",
        ),
        (
            (40.0, -70.0, 45.0, -40.0),
            "leftlon=-70.1&rightlon=-60.9&toplat=45.1&bottomlat=39.9",
        ),
    ];
    for ((south, west, north, east), expected) in cases {
        let mut request = request();
        request.area = Area {
            south,
            north,
            west,
            east,
        };
        directory
            .open(&source)
            .download(&request, &mut |_, _| true)
            .expect("a report");
        let last = paths(&asked).pop().expect("asked");
        assert!(last.ends_with(expected), "{last}");
    }
}

// SPEC-0224, criterion 5
#[test]
fn a_long_hrrr_download_asks_only_the_runs_that_go_so_far() {
    let directory = Directory::new();
    let (source, asked) = source(|_| Answer::Body(404, Vec::new()));
    let mut long = request();
    long.hours = 48;
    directory
        .open(&source)
        .download(&long, &mut |_, _| true)
        .expect("a report");
    let runs: Vec<String> = paths(&asked)
        .iter()
        .map(|path| {
            let day = &path[path.find("hrrr.2").expect("day") + 5..][..8];
            let hour = &path[path.find("hrrr.t").expect("run") + 6..][..2];
            format!("{day} {hour}")
        })
        .collect();
    assert_eq!(
        runs,
        ["20261231 00", "20261230 18", "20261230 12", "20261230 06"]
    );
}

// SPEC-0224, criterion 5
#[test]
fn a_bad_answer_ends_an_hrrr_download_there() {
    type Server = fn(&str) -> Answer;
    let cases: [(Server, &str); 3] = [
        // SPEC-0355, criterion 7: an answer without visibility.
        (
            |path| match path.contains("wrfsfcf00") {
                true => Answer::Body(200, without(&answer(0), 19, 0)),
                false => published(path),
            },
            "lacks",
        ),
        // Another hour than asked.
        (
            |path| match path.contains("wrfsfcf00") {
                true => Answer::Body(200, answer(1)),
                false => published(path),
            },
            "not the run",
        ),
        (
            |path| match path.contains("wrfsfcf00") {
                true => Answer::Body(500, Vec::new()),
                false => published(path),
            },
            "500",
        ),
    ];
    for (server, why) in cases {
        let directory = Directory::new();
        let (source, _) = source(server);
        let done = run(&directory, &source);
        let failed = done.products[0].failed.clone().expect("a failure");
        assert!(failed.1.contains(why), "{failed:?} {why}");
        assert_eq!(directory.open(&source).datasets().expect("datasets"), []);
    }
}

// SPEC-0224, criterion 6
#[test]
fn what_hrrr_cannot_do_asks_nothing() {
    let directory = Directory::new();
    let (source, asked) = source(published);
    let changes: [fn(&mut Download); 5] = [
        |r| r.wind = false,
        |r| r.step = 12,
        |r| r.hours = 54,
        |r| (r.area.south, r.area.north) = (55.0, 58.0),
        |r| (r.area.west, r.area.east) = (-10.0, -5.0),
    ];
    for change in changes {
        let mut request = request();
        change(&mut request);
        let result = directory.open(&source).download(&request, &mut |_, _| true);
        assert!(
            matches!(result, Err(ForecastError::BadRequest(_))),
            "{request:?}: {result:?}"
        );
    }
    assert!(paths(&asked).is_empty());
}

// SPEC-0224, criterion 5
#[test]
fn an_hrrr_download_stops_and_repeats_as_others_do() {
    let directory = Directory::new();
    let (source, asked) = source(published);
    let done = directory
        .open(&source)
        .download(&request(), &mut |done, _| done < 2)
        .expect("a download");
    assert!(done.stopped);
    run(&directory, &source);
    let first = directory.open(&source).datasets().expect("datasets");
    run(&directory, &source);
    assert_eq!(directory.open(&source).datasets().expect("datasets"), first);
    // Up to 18 hours the run of the hour before is asked, whatever its hour.
    assert!(paths(&asked)[0].contains("hrrr.t02z"));
}
