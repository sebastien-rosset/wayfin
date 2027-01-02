//! SPEC-0225, against cells cut from a run of ICON-EU, their forecast time changed for the other
//! hours.

use engine_api::{
    Area, Download, Downloaded, ForecastChange, ForecastError, ForecastModel, ForecastRead,
    Measure, Position, Product, When, utc_millis,
};

use crate::forecast::dwd::Positions;
use crate::forecast::line::Line;
use crate::forecast::nomads::Source;
use crate::forecast::testing::{Answer, Asked, Directory, paths, serve};

const RECORDED: &[u8] = include_bytes!("../../../tests/data/icon/f006.grib2");

/// The recorded message of a quantity, as that of another hour.
fn recorded(quantity: &str, hour: u32) -> Option<Vec<u8>> {
    // Cloud cover, its layers, the weather and the total of rain are made from the pressure and
    // the gust; each with its parameter, and the level and pressure where it begins.
    let (from, made) = match quantity {
        "CLCT" => ("PMSL", Some((6, 1, 1, 0_u32))),
        "CLCL" => ("PMSL", Some((6, 22, 100, 80_000))),
        "CLCM" => ("PMSL", Some((6, 22, 100, 40_000))),
        "CLCH" => ("PMSL", Some((6, 22, 100, 0))),
        "WW" => ("PMSL", Some((19, 25, 1, 0))),
        "TOT_PREC" => ("VMAX_10M", Some((1, 52, 1, 0))),
        _ => (quantity, None),
    };
    let at = ["CLAT", "CLON", "U_10M", "V_10M", "VMAX_10M", "PMSL"]
        .iter()
        .position(|&name| name == from)?;
    let mut rest = RECORDED;
    for _ in 0..at {
        let length = u64::from_be_bytes(rest[8..16].try_into().expect("8"));
        rest = &rest[usize::try_from(length).expect("small")..];
    }
    let length = u64::from_be_bytes(rest[8..16].try_into().expect("8"));
    let mut message = rest[..usize::try_from(length).expect("small")].to_vec();
    if at < 2 {
        return Some(message);
    }
    let mut at = 16;
    while at + 4 < message.len() {
        let size = u32::from_be_bytes(message[at..at + 4].try_into().expect("4")) as usize;
        if message[at + 4] == 4 {
            let template = message[at + 8];
            if let Some((category, number, level, pascals)) = made {
                message[at + 9..at + 11].copy_from_slice(&[category, number]);
                message[at + 22] = level;
                message[at + 23] = 0;
                message[at + 24..at + 28].copy_from_slice(&pascals.to_be_bytes());
            }
            if template == 8 {
                // The maximum of the hour before, or the total since the run: its start in
                // minutes, and the hour it ends.
                let minutes = if quantity == "TOT_PREC" {
                    // The statistic: accumulated.
                    message[at + 46] = 1;
                    0
                } else {
                    (hour.max(1) - 1) * 60
                };
                message[at + 18..at + 22].copy_from_slice(&minutes.to_be_bytes());
                // The end of the interval: year, month, day, hour, minute, second.
                let day = if hour < 24 { 31 } else { 1 };
                let end = [
                    0x07,
                    0xEA,
                    12,
                    day,
                    u8::try_from(hour % 24).expect("an hour"),
                    0,
                    0,
                ];
                message[at + 34..at + 41].copy_from_slice(&end);
            } else {
                message[at + 18..at + 22].copy_from_slice(&(hour * 60).to_be_bytes());
            }
        }
        // The weather is rain everywhere: its reference value, and a binary scale that leaves the
        // packed numbers next to nothing.
        if message[at + 4] == 5 && quantity == "WW" {
            message[at + 11..at + 15].copy_from_slice(&61_f32.to_be_bytes());
            message[at + 15..at + 19].copy_from_slice(&[0x80, 40, 0, 0]);
        }
        at += size;
    }
    Some(message)
}

/// The files of the run of 00 UTC of 31 December, which is all that is there.
fn published(path: &str) -> Answer {
    let file = || {
        let rest = path.strip_prefix("/weather/nwp/v1/m/icon-eu/p/")?;
        let (quantity, rest) = rest.split_once("/r/2026-12-31T00%3A00/s/PT")?;
        let hour = rest.strip_suffix("H00M.grib2")?.parse().ok()?;
        recorded(quantity, hour)
    };
    file().map_or_else(
        || Answer::Body(404, Vec::new()),
        |body| Answer::Body(200, body),
    )
}

fn request() -> Download {
    Download {
        model: ForecastModel::IconEu,
        area: Area {
            south: 48.0,
            north: 49.0,
            west: -5.0,
            east: -4.0,
        },
        wind: true,
        waves: true,
        hours: 12,
        step: 6,
    }
}

fn source(server: fn(&str) -> Answer) -> (Source, Asked) {
    let (mut source, asked) = serve(server);
    source.now = || utc_millis("2026-12-31T04:00:00Z").expect("a time");
    (source, asked)
}

fn run(directory: &Directory, source: &Source) -> Downloaded {
    directory
        .open(source)
        .download(&request(), &mut |_, _| true)
        .expect("a download")
}

/// Every file, two megabytes of it.
fn large(_: &str) -> Answer {
    Answer::Body(200, vec![0; 2 << 20])
}

// SPEC-0225, criterion 3: the positions are fetched once for each run.
#[test]
fn the_positions_are_fetched_again_only_for_another_run() {
    let (source, asked) = serve(large);
    let mut go_on = |_, _| true;
    let mut line = Line::new(
        ureq::Agent::new_with_defaults(),
        std::time::Duration::ZERO,
        1,
        &mut go_on,
    );
    let run = utc_millis("2026-12-31T00:00:00Z").expect("a time");
    let mut positions = Positions::default();
    let mut answer = |run| {
        let (grib, received) = positions
            .answer(&mut line, &source.dwd, run, 0)
            .expect("an answer");
        (grib.len(), received >> 21)
    };
    // Two files of positions and nine of hour 0.
    assert_eq!(answer(run), (11 * (2 << 20), 11));
    assert_eq!(answer(run), (11 * (2 << 20), 9));
    assert_eq!(answer(run + 6 * 3_600_000), (11 * (2 << 20), 11));
    assert_eq!(paths(&asked).len(), 31);
}

// SPEC-0225, criterion 5: every run goes to 51 hours.
#[test]
fn an_icon_download_of_51_hours_asks_every_run() {
    let directory = Directory::new();
    let (source, asked) = source(|_| Answer::Body(404, Vec::new()));
    let mut request = request();
    request.hours = 51;
    request.step = 3;
    directory
        .open(&source)
        .download(&request, &mut |_, _| true)
        .expect("a report");
    let runs: Vec<String> = paths(&asked)
        .iter()
        .map(|path| path[path.find("/r/").expect("run") + 3..][..13].to_owned())
        .collect();
    assert_eq!(
        runs,
        [
            "2026-12-31T03",
            "2026-12-31T00",
            "2026-12-30T21",
            "2026-12-30T18"
        ]
    );
}

// SPEC-0225, criteria 3, 4 and 7; SPEC-0305, criterion 7; SPEC-0355, criterion 7
#[test]
fn icon_eu_is_downloaded_with_its_positions_and_cut_to_the_area() {
    let directory = Directory::new();
    let (source, asked) = source(published);
    let done = run(&directory, &source);
    let [wind] = done.products.as_slice() else {
        panic!("one model: {done:?}");
    };
    assert_eq!(wind.product, Product::Wind);
    assert_eq!(wind.run, utc_millis("2026-12-31T00:00:00Z"));
    assert_eq!((&wind.hours[..], &wind.failed), (&[0, 6, 12][..], &None));

    let file = |quantity: &str, run: &str, hour: u32| {
        format!("/weather/nwp/v1/m/icon-eu/p/{quantity}/r/{run}%3A00/s/PT{hour:03}H00M.grib2")
    };
    let run_00 = "2026-12-31T00";
    let mut expected = vec![file("CLAT", "2026-12-31T03", 0), file("CLAT", run_00, 0)];
    expected.push(file("CLON", run_00, 0));
    for hour in [12, 0, 6] {
        for quantity in [
            "U_10M", "V_10M", "PMSL", "CLCT", "TOT_PREC", "CLCL", "CLCM", "CLCH", "WW", "VMAX_10M",
        ] {
            // Hour 0 has no gust.
            if !(hour == 0 && quantity == "VMAX_10M") {
                expected.push(file(quantity, run_00, hour));
            }
        }
    }
    assert_eq!(paths(&asked), expected);

    let datasets = directory.open(&source).datasets().expect("datasets");
    let [dataset] = datasets.as_slice() else {
        panic!("one dataset: {datasets:?}");
    };
    assert_eq!(
        (dataset.area.south, dataset.area.north),
        (48.0, 49.0),
        "{dataset:?}"
    );
    assert_eq!((dataset.area.west, dataset.area.east), (-5.0, -4.0));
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
            Measure::PrecipitationType
        ]
    );
    assert_eq!(
        dataset.first,
        utc_millis("2026-12-31T00:00:00Z").expect("a time")
    );
    assert_eq!(
        dataset.last,
        utc_millis("2026-12-31T12:00:00Z").expect("a time")
    );
    let place = Position::from_degrees(48.0, -5.0).expect("a place");
    let at = utc_millis("2026-12-31T06:00:00Z").expect("a time");
    let samples = directory
        .open(&source)
        .sample(&[(place, When::Utc(at))])
        .expect("sample");
    let values = &samples[0][0].values;
    assert_eq!(values.len(), 9);
    assert!(
        values.iter().all(|value| value.amount.is_some()),
        "{values:?}"
    );
    assert_eq!(
        dataset.source.attribution(),
        Some("Source: Deutscher Wetterdienst, CC BY 4.0")
    );
}

// SPEC-0225, criterion 5
#[test]
fn a_long_icon_download_asks_only_the_runs_that_go_so_far() {
    let directory = Directory::new();
    let (source, asked) = source(|_| Answer::Body(404, Vec::new()));
    let mut long = request();
    long.hours = 120;
    directory
        .open(&source)
        .download(&long, &mut |_, _| true)
        .expect("a report");
    let runs: Vec<String> = paths(&asked)
        .iter()
        .map(|path| path[path.find("/r/").expect("run") + 3..][..13].to_owned())
        .collect();
    assert_eq!(
        runs,
        [
            "2026-12-31T00",
            "2026-12-30T18",
            "2026-12-30T12",
            "2026-12-30T06"
        ]
    );
}

// SPEC-0225, criterion 5
#[test]
fn a_bad_answer_ends_an_icon_download_there() {
    type Server = fn(&str) -> Answer;
    let cases: [(Server, &str); 3] = [
        // Another hour than asked.
        (
            |path| match path.contains("PMSL") && path.contains("PT000") {
                true => Answer::Body(200, recorded("PMSL", 1).expect("a message")),
                false => published(path),
            },
            "not the run",
        ),
        (
            |path| match path.contains("PT000") && path.contains("PMSL") {
                true => Answer::Body(404, Vec::new()),
                false => published(path),
            },
            "404",
        ),
        (
            |path| match path.contains("PT000") && path.contains("V_10M") {
                true => Answer::Body(200, vec![0; (5 << 20) + 1]),
                false => published(path),
            },
            "too large",
        ),
    ];
    for (server, why) in cases {
        let directory = Directory::new();
        let (source, _) = source(server);
        let done = run(&directory, &source);
        let failed = done.products[0].failed.clone().expect("a failure");
        assert_eq!(failed.0, 0, "{failed:?}");
        assert!(failed.1.contains(why), "{failed:?} {why}");
        assert_eq!(directory.open(&source).datasets().expect("datasets"), []);
    }
}

// SPEC-0225, criterion 5
#[test]
fn an_icon_download_stops_and_repeats_as_others_do() {
    let directory = Directory::new();
    let (source, _) = source(published);
    let done = directory
        .open(&source)
        .download(&request(), &mut |done, _| done < 2)
        .expect("a download");
    assert!(done.stopped);
    run(&directory, &source);
    let first = directory.open(&source).datasets().expect("datasets");
    run(&directory, &source);
    assert_eq!(directory.open(&source).datasets().expect("datasets"), first);
}

// SPEC-0225, criterion 6
#[test]
fn what_icon_eu_cannot_do_asks_nothing() {
    let directory = Directory::new();
    let (source, asked) = source(published);
    let changes: [fn(&mut Download); 5] = [
        |r| r.wind = false,
        |r| r.step = 12,
        |r| r.hours = 123,
        |r| (r.area.south, r.area.north) = (10.0, 20.0),
        |r| (r.area.west, r.area.east) = (-60.0, -40.0),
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
