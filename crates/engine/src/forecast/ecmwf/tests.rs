//! SPEC-0222, against indexes recorded from ECMWF's copy and fields cut down from its files.

use engine_api::{
    Amount, Area, Download, Downloaded, ForecastChange, ForecastError, ForecastModel, ForecastRead,
    Measure, Position, Product, When, utc_millis,
};

use crate::forecast::testing::{Answer, Asked, Directory, paths, serve_ranges};

macro_rules! recorded {
    ($($name:literal),*) => {
        fn file(name: &str) -> Option<&'static [u8]> {
            match name {
                $($name => Some(include_bytes!(concat!("../../../tests/data/ecmwf/", $name))),)*
                _ => None,
            }
        }
    };
}
recorded!(
    "ifs-oper-0h.index",
    "ifs-oper-0h.grib2",
    "ifs-oper-6h.index",
    "ifs-oper-6h.grib2",
    "ifs-oper-12h.index",
    "ifs-oper-12h.grib2",
    "ifs-wave-0h.index",
    "ifs-wave-0h.grib2",
    "ifs-wave-6h.index",
    "ifs-wave-6h.grib2",
    "ifs-wave-12h.index",
    "ifs-wave-12h.grib2",
    "aifs-0h.index",
    "aifs-0h.grib2",
    "aifs-6h.index",
    "aifs-6h.grib2",
    "aifs-12h.index",
    "aifs-12h.grib2"
);

/// The recorded file a path of the run of 12 UTC stands for.
fn named(path: &str) -> Option<String> {
    let (_, rest) = path.split_once("/20261230/12z/")?;
    let kind = if rest.starts_with("aifs-single/") {
        "aifs"
    } else if rest.contains("/wave/") {
        "ifs-wave"
    } else {
        "ifs-oper"
    };
    let (_, rest) = rest.split_once("120000-")?;
    let (hour, rest) = rest.split_once('-')?;
    let extension = rest.rsplit('.').next()?;
    Some(format!("{kind}-{hour}.{extension}"))
}

fn published(path: &str, range: Option<(usize, usize)>) -> Answer {
    let Some(bytes) = named(path).and_then(|name| file(&name)) else {
        return Answer::Body(404, Vec::new());
    };
    match range {
        Some((first, last)) => Answer::Body(206, bytes[first..=last].to_vec()),
        None => Answer::Body(200, bytes.to_vec()),
    }
}

fn request(model: ForecastModel) -> Download {
    Download {
        model,
        area: Area {
            south: 47.1,
            north: 48.9,
            west: -125.1,
            east: -122.9,
        },
        wind: true,
        waves: true,
        hours: 12,
        step: 6,
    }
}

fn run(forecasts: &mut crate::forecast::Forecasts, request: &Download) -> Downloaded {
    forecasts
        .download(request, &mut |_, _| true)
        .expect("download")
}

fn twelve() -> i64 {
    utc_millis("2026-12-30T12:00:00Z").expect("a time")
}

fn downloaded(model: ForecastModel) -> (crate::forecast::Forecasts, Downloaded, Asked, Directory) {
    let (source, asked) = serve_ranges(published);
    let directory = Directory::new();
    let mut forecasts = directory.open(&source);
    let done = run(&mut forecasts, &request(model));
    (forecasts, done, asked, directory)
}

/// SPEC-0222, criteria 1, 2, 5 and 6: the addresses and byte ranges asked for, the area kept and
/// its values.
#[test]
fn ifs_is_downloaded_by_byte_range_and_cut_to_the_area() {
    let (forecasts, done, asked, _directory) = downloaded(ForecastModel::Ifs);

    let got: Vec<_> = done
        .products
        .iter()
        .map(|p| (p.product, p.run, p.hours.clone(), p.failed.clone()))
        .collect();
    assert_eq!(
        got,
        [
            (Product::Wind, Some(twelve()), vec![0, 6, 12], None),
            (Product::Waves, Some(twelve()), vec![0, 6, 12], None),
        ]
    );
    let paths = paths(&asked);
    // 18 UTC only goes to 144 h, and is not there.
    assert_eq!(
        paths[0],
        "/20261230/18z/ifs/0p25/oper/20261230180000-12h-oper-fc.index"
    );
    assert_eq!(
        paths[1],
        "/20261230/12z/ifs/0p25/oper/20261230120000-12h-oper-fc.index"
    );
    assert!(
        paths
            .iter()
            .any(|p| p == "/20261230/12z/ifs/0p25/wave/20261230120000-0h-wave-fc.grib2")
    );
    // Each field is asked for with the range its index gives.
    let index = std::str::from_utf8(file("ifs-oper-12h.index").expect("index")).expect("text");
    let mut wanted: Vec<(usize, usize)> = index
        .lines()
        .filter_map(|line| {
            let line: serde_json::Value = serde_json::from_str(line).expect("json");
            let param = line["param"].as_str().expect("param");
            [
                "10u", "10v", "10fg", "msl", "tcc", "tprate", "lcc", "mcc", "hcc", "ptype",
            ]
            .contains(&param)
            .then(|| {
                let offset = line["_offset"].as_u64().expect("offset") as usize;
                let length = line["_length"].as_u64().expect("length") as usize;
                (offset, offset + length - 1)
            })
        })
        .collect();
    let mut ranged: Vec<(usize, usize)> = asked
        .lock()
        .expect("log")
        .iter()
        .filter(|(_, path, _)| path.ends_with("-12h-oper-fc.grib2"))
        .filter_map(|(_, _, range)| *range)
        .collect();
    wanted.sort_unstable();
    ranged.sort_unstable();
    assert_eq!(ranged, wanted);

    let datasets = forecasts.datasets().expect("list");
    assert_eq!(datasets.len(), 2);
    for dataset in &datasets {
        let area = dataset.area;
        // The file's angles pass through radians.
        for (got, want) in [
            (area.south, 47.0),
            (area.north, 49.0),
            (area.west, -125.25),
            (area.east, -122.75),
        ] {
            assert!((got - want).abs() < 1e-9, "{area:?}");
        }
        assert_eq!(dataset.first, twelve());
        assert_eq!(
            dataset.source.attribution(),
            Some("Contains ECMWF open data (www.ecmwf.int), CC BY 4.0")
        );
    }
    // The served gust of hour 0 is a maximum over no time, and is not kept.
    let start = forecasts
        .sample(&[(
            Position::from_degrees(48.0, -124.0).expect("a place"),
            When::Utc(twelve()),
        )])
        .expect("sample");
    let gust = start[0]
        .iter()
        .flat_map(|s| &s.values)
        .find(|v| v.measure == Measure::Gust)
        .expect("gust");
    assert_eq!(gust.amount, None);
    // The point at 47° N 125° W is 4 rows from the south of the served field and 8 columns east.
    let at = Position::from_degrees(47.0, -125.0).expect("a place");
    let samples = forecasts
        .sample(&[(at, When::Utc(twelve()))])
        .expect("sample");
    let pressure = samples[0]
        .iter()
        .flat_map(|s| &s.values)
        .find(|v| v.measure == Measure::Pressure)
        .expect("pressure");
    // Within the store's precision (SPEC-0220, criterion 2).
    let Some(Amount::Number(got)) = pressure.amount else {
        panic!("{pressure:?}");
    };
    assert!((got - 101_048.0).abs() < 0.1, "{got}");
}

/// SPEC-0222, criterion 4, and SPEC-0305, criterion 7: AIFS has wind, pressure, cloud and
/// precipitation, and no waves.
#[test]
fn aifs_gives_wind_and_pressure() {
    let (forecasts, done, asked, _directory) = downloaded(ForecastModel::Aifs);
    assert_eq!(done.products.len(), 1);
    assert_eq!(done.products[0].hours, [0, 6, 12]);
    assert!(paths(&asked).iter().all(|p| p.contains("/aifs-single/")));
    let datasets = forecasts.datasets().expect("list");
    assert_eq!(
        datasets[0].measures,
        [
            Measure::Wind,
            Measure::Pressure,
            Measure::CloudCover,
            Measure::LowCloud,
            Measure::MiddleCloud,
            Measure::HighCloud,
            Measure::Precipitation
        ]
    );
    // SPEC-0305, criterion 5: AIFS gives a total, and the rate is the difference between hours.
    let at = Position::from_degrees(48.0, -124.0).expect("a place");
    let later = twelve() + 9 * 3_600_000;
    let samples = forecasts.sample(&[(at, When::Utc(later))]).expect("sample");
    let rain = samples[0][0]
        .values
        .iter()
        .find(|value| value.measure == Measure::Precipitation)
        .expect("precipitation");
    // The totals cut for the test are the hour in kg/m²: 6 kg/m² in the six hours from 6 to 12.
    let Some(Amount::Number(rate)) = rain.amount else {
        panic!("{rain:?}");
    };
    assert!((rate - 1.0 / 3_600.0).abs() < 1e-7, "{rate}");
}

/// SPEC-0222, criterion 4: what a model cannot do is refused before anything is asked.
#[test]
fn what_a_model_cannot_do_asks_nothing() {
    let (source, asked) = serve_ranges(published);
    let directory = Directory::new();
    let mut forecasts = directory.open(&source);
    let ifs = request(ForecastModel::Ifs);
    let aifs = request(ForecastModel::Aifs);
    for bad in [
        Download {
            wind: false,
            ..aifs
        },
        Download { step: 3, ..aifs },
        Download { step: 1, ..ifs },
        Download {
            step: 3,
            hours: 147,
            ..ifs
        },
        Download { hours: 366, ..ifs },
    ] {
        let got = forecasts.download(&bad, &mut |_, _| true);
        assert!(matches!(got, Err(ForecastError::BadRequest(_))), "{bad:?}");
    }
    assert!(paths(&asked).is_empty());
}

/// SPEC-0222, criterion 3: beyond 144 h only the runs of 00 and 12 UTC are asked for.
#[test]
fn a_long_ifs_download_asks_only_the_runs_that_go_so_far() {
    let (source, asked) = serve_ranges(|_, _| Answer::Body(404, Vec::new()));
    let directory = Directory::new();
    let mut download = request(ForecastModel::Ifs);
    (download.hours, download.waves) = (150, false);
    run(&mut directory.open(&source), &download);
    let cycles: Vec<_> = paths(&asked)
        .iter()
        .map(|path| path.split('/').nth(2).expect("cycle").to_owned())
        .collect();
    assert_eq!(cycles, ["12z", "00z", "12z", "00z"]);
}

/// SPEC-0222, criterion 3: a failed, cut off, short or wrong answer at hour 6.
#[test]
fn a_bad_answer_ends_its_model_there() {
    type Case = (fn(&str, Option<(usize, usize)>) -> Answer, &'static str);
    let index: Case = (|_, _| Answer::Body(200, b"<html>".to_vec()), "index");
    let lacking: Case = (|_, _| Answer::Body(200, b"{}\n".to_vec()), "index");
    let failed: Case = (|_, _| Answer::Body(500, Vec::new()), "500");
    let huge: Case = (
        |_, _| Answer::Body(200, vec![b' '; 1024 * 1024 + 1]),
        "too large",
    );
    for (answer, reason) in [index, lacking, failed, huge] {
        let (source, _) = serve_ranges(move |path, range| {
            if path.contains("12z/ifs/0p25/oper/20261230120000-6h-oper-fc.index") {
                answer(path, range)
            } else {
                published(path, range)
            }
        });
        let directory = Directory::new();
        let mut download = request(ForecastModel::Ifs);
        download.waves = false;
        let done = run(&mut directory.open(&source), &download);
        let (hour, why) = done.products[0].failed.clone().expect("a failure");
        assert_eq!((hour, &done.products[0].hours[..]), (6, &[0][..]));
        assert!(why.contains(reason), "{why}: not {reason}");
    }
    let cut: Case = (
        |path, range| match published(path, range) {
            Answer::Body(_, body) => Answer::CutOff(body.len(), body[..body.len() / 2].to_vec()),
            other => other,
        },
        "cut off",
    );
    let short: Case = (
        |path, range| match published(path, range) {
            Answer::Body(status, body) => Answer::Body(status, body[..body.len() / 2].to_vec()),
            other => other,
        },
        "cut off",
    );
    let whole: Case = (|path, _| published(path, None), "too large");
    for (answer, reason) in [cut, short, whole] {
        let (source, _) = serve_ranges(move |path, range| {
            if path.ends_with("-6h-oper-fc.grib2") {
                answer(path, range)
            } else {
                published(path, range)
            }
        });
        let directory = Directory::new();
        let mut download = request(ForecastModel::Ifs);
        download.waves = false;
        let done = run(&mut directory.open(&source), &download);
        let (hour, why) = done.products[0].failed.clone().expect("a failure");
        assert_eq!((hour, &done.products[0].hours[..]), (6, &[0][..]));
        assert!(why.contains(reason), "{why}: not {reason}");
    }
}

/// SPEC-0222, criterion 3: the same again changes nothing.
#[test]
fn the_same_ecmwf_download_again_leaves_the_store_as_it_was() {
    let (mut forecasts, _, _, _directory) = downloaded(ForecastModel::Ifs);
    let before = forecasts.datasets().expect("list");
    run(&mut forecasts, &request(ForecastModel::Ifs));
    assert_eq!(forecasts.datasets().expect("list"), before);
}

/// SPEC-0222, criterion 3: ECMWF names the gust `10fg3` at some forecast hours.
#[test]
fn a_gust_of_three_hours_is_the_gust() {
    let (source, _) = serve_ranges(|path, range| match published(path, range) {
        Answer::Body(status, body) if path.ends_with("-oper-fc.index") => {
            let text = String::from_utf8(body).expect("text");
            Answer::Body(status, text.replace("\"10fg\"", "\"10fg3\"").into_bytes())
        }
        other => other,
    });
    let directory = Directory::new();
    let done = run(&mut directory.open(&source), &request(ForecastModel::Ifs));
    assert_eq!(done.products[0].hours, [0, 6, 12]);
}

/// SPEC-0222, criterion 3: a stop, the wrong hour, a field too large, and a field that is not there.
#[test]
fn an_ecmwf_download_stops_and_refuses_as_a_gfs_one_does() {
    let (source, _) = serve_ranges(published);
    let directory = Directory::new();
    let done = directory
        .open(&source)
        .download(&request(ForecastModel::Ifs), &mut |_, _| false)
        .expect("download");
    assert!(done.stopped);
    assert!(done.products[0].hours.is_empty());

    type Change = fn(&str) -> Option<Answer>;
    let wrong_hour: Change = |path| {
        path.ends_with("-6h-oper-fc.grib2")
            .then(|| Answer::Body(206, file("ifs-oper-0h.grib2").expect("recorded").to_vec()))
    };
    let huge: Change = |path| {
        path.ends_with("-6h-oper-fc.index").then(|| {
            let line =
                "{\"param\": \"10u\", \"levtype\": \"sfc\", \"_offset\": 0, \"_length\": 6000000}";
            Answer::Body(200, line.into())
        })
    };
    let gone: Change = |path| {
        path.ends_with("-12h-oper-fc.grib2")
            .then(|| Answer::Body(404, Vec::new()))
    };
    for (change, hour, reason) in [
        (wrong_hour, 6, ""),
        (huge, 6, "too large"),
        (gone, 12, "404"),
    ] {
        let (source, asked) = serve_ranges(move |path, range| {
            match change(path) {
                // The whole field, cut to what was asked.
                Some(Answer::Body(206, body)) => match range {
                    Some((first, last)) if last < body.len() => {
                        Answer::Body(206, body[first..=last].to_vec())
                    }
                    _ => Answer::Body(206, body),
                },
                Some(other) => other,
                None => published(path, range),
            }
        });
        let directory = Directory::new();
        let mut download = request(ForecastModel::Ifs);
        download.waves = false;
        let done = run(&mut directory.open(&source), &download);
        let (failed, why) = done.products[0].failed.clone().expect("a failure");
        assert_eq!(failed, hour, "{why}");
        assert!(why.contains(reason), "{why}: not {reason}");
        // The run whose index is there is the one reported, not an older one.
        assert!(!paths(&asked).iter().any(|p| p.contains("/06z/")));
    }
}

/// Every request fails once, the way `failure` says from a good answer, and is then answered.
fn once(
    failure: fn(Answer) -> Answer,
) -> impl Fn(&str, Option<(usize, usize)>) -> Answer + Send + 'static {
    let failed = std::sync::Mutex::new(std::collections::HashSet::new());
    move |path, range| {
        let answer = published(path, range);
        let new = failed.lock().expect("log").insert((path.to_owned(), range));
        match answer {
            // A file that is not there stays not there.
            Answer::Body(404, body) => Answer::Body(404, body),
            answer if new => failure(answer),
            answer => answer,
        }
    }
}

// SPEC-0254, criterion 1
#[test]
fn a_failure_that_can_pass_is_tried_again() {
    let failures: [fn(Answer) -> Answer; 7] = [
        |_| Answer::Nothing,
        |_| Answer::Body(429, Vec::new()),
        |_| Answer::Body(500, Vec::new()),
        |_| Answer::Body(502, Vec::new()),
        |_| Answer::Body(503, Vec::new()),
        |_| Answer::Body(504, Vec::new()),
        |answer| match answer {
            Answer::Body(_, body) => Answer::CutOff(body.len(), body[..body.len() / 2].to_vec()),
            cut => cut,
        },
    ];
    for failure in failures {
        let (source, _) = serve_ranges(once(failure));
        let directory = Directory::new();
        let done = run(&mut directory.open(&source), &request(ForecastModel::Ifs));
        for product in &done.products {
            assert_eq!(
                (&product.hours[..], &product.failed),
                (&[0, 6, 12][..], &None)
            );
        }
    }
}

/// How often the server was asked for a file of the wind, at the last hour.
fn asked_for_the_wind(asked: &Asked) -> Vec<std::time::Instant> {
    asked
        .lock()
        .expect("log")
        .iter()
        .filter(|(_, path, _)| path.contains("/20261230/12z/ifs/") && path.contains("/oper/"))
        .map(|(at, _, _)| *at)
        .collect()
}

// SPEC-0254, criterion 2
#[test]
fn a_failure_that_stays_is_tried_three_times() {
    let (mut source, asked) = serve_ranges(|path, range| match path.contains("/oper/") {
        true => Answer::Body(503, Vec::new()),
        false => published(path, range),
    });
    source.pause = std::time::Duration::from_millis(20);
    let directory = Directory::new();
    let mut download = request(ForecastModel::Ifs);
    download.waves = false;
    let done = run(&mut directory.open(&source), &download);
    let failed = done.products[0].failed.clone().expect("a failure");
    assert!(failed.1.contains("503"), "{failed:?}");
    let asked = asked.lock().expect("log");
    // The run of 18 UTC is the first tried, and its index is what fails.
    assert_eq!(asked.len(), 3);
    assert!(asked[1].0 - asked[0].0 >= std::time::Duration::from_millis(40));
    assert!(asked[2].0 - asked[1].0 >= std::time::Duration::from_millis(160));
}

// SPEC-0254, criterion 3
#[test]
fn a_failure_that_cannot_pass_is_asked_once() {
    let failures: [fn() -> Answer; 3] = [
        || Answer::Body(400, Vec::new()),
        || Answer::Body(501, Vec::new()),
        || Answer::Body(200, vec![0; (1 << 20) + 1]),
    ];
    for failure in failures {
        let (source, asked) =
            serve_ranges(move |path, range| match path.contains("/20261230/12z/") {
                true => failure(),
                false => published(path, range),
            });
        let directory = Directory::new();
        let done = run(&mut directory.open(&source), &request(ForecastModel::Ifs));
        assert!(done.products[0].failed.is_some());
        let first = asked_for_the_wind(&asked);
        assert_eq!(first.len(), 1);
    }
}

// SPEC-0254, criterion 4
#[test]
fn a_stop_is_heard_between_requests() {
    // Between the index and the first field of an hour, then before an index is asked again.
    type Server = fn(&str, Option<(usize, usize)>) -> Answer;
    let servers: [Server; 2] = [published, |path, range| {
        match path.contains("/20261230/12z/") {
            true => Answer::Body(503, Vec::new()),
            false => published(path, range),
        }
    }];
    // The last stops during the wait, which is heard after it.
    for (server, stops_at) in [(servers[0], 2), (servers[1], 2), (servers[1], 3)] {
        let (source, asked) = serve_ranges(server);
        let directory = Directory::new();
        let mut forecasts = directory.open(&source);
        let mut download = request(ForecastModel::Ifs);
        download.waves = false;
        // The run of 12 UTC is the second tried: the first call is for the one not there.
        let mut calls = 0;
        let done = forecasts
            .download(&download, &mut |_, _| {
                calls += 1;
                calls < stops_at
            })
            .expect("a download");
        assert!(done.stopped);
        assert_eq!(done.products[0].failed, None);
        assert_eq!(asked_for_the_wind(&asked).len(), 1);
        assert!(forecasts.datasets().expect("list").is_empty());
    }
}

// SPEC-0254, criterion 4: hours that are complete stay, and what came of the next is counted.
#[test]
fn a_stop_within_an_hour_keeps_the_hours_before_it() {
    let stopped = |within: bool| {
        let (source, _) = serve_ranges(published);
        let directory = Directory::new();
        let mut download = request(ForecastModel::Ifs);
        download.waves = false;
        // Two answers are in: the last hour, held back, and hour 0.
        let mut seen = 0;
        let done = directory
            .open(&source)
            .download(&download, &mut |done, _| {
                seen += usize::from(done == 2);
                seen < 1 + usize::from(within)
            })
            .expect("a download");
        assert!(done.stopped);
        assert_eq!(done.products[0].failed, None);
        assert_eq!(done.products[0].hours, [0]);
        done.products[0].bytes
    };
    assert!(stopped(true) > stopped(false));
}

/// SPEC-0305 and SPEC-0355, criterion 7: an answer without cloud, precipitation, a layer or the
/// type is a failed one.
#[test]
fn an_answer_without_cloud_or_precipitation_is_refused() {
    for missing in ["tcc", "tprate", "lcc", "ptype"] {
        let (source, _) = serve_ranges(move |path, range| {
            let answer = published(path, range);
            match answer {
                Answer::Body(status, body) if path.ends_with(".index") => {
                    let text = String::from_utf8(body).expect("an index");
                    let quoted = format!("\"{missing}\"");
                    let kept: String = text
                        .lines()
                        .filter(|line| !line.contains(&quoted))
                        .map(|line| format!("{line}\n"))
                        .collect();
                    Answer::Body(status, kept.into_bytes())
                }
                other => other,
            }
        });
        let directory = Directory::new();
        let mut forecasts = directory.open(&source);
        let done = run(&mut forecasts, &request(ForecastModel::Ifs));
        let wind = &done.products[0];
        assert!(wind.failed.is_some(), "{missing}: {wind:?}");
    }
}
