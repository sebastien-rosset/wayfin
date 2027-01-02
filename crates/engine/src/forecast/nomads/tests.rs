//! SPEC-0221, against answers recorded from NOMADS.

use std::time::Duration;

use engine_api::{
    Area, Download, Downloaded, ForecastChange, ForecastError, ForecastModel, ForecastRead,
    Position, Product, When, utc_millis,
};

use crate::forecast::Forecasts;
use crate::forecast::testing::{Answer, Directory, paths, serve, without};

const NOT_YET: &[u8] = include_bytes!("../../../tests/data/nomads/not-yet.html");

fn recorded(path: &str) -> Vec<u8> {
    let waves = path.contains("filter_gfswave");
    let hour = ["000", "003", "006"]
        .into_iter()
        .find(|hour| {
            path.contains(&format!("f{hour}&")) || path.contains(&format!("f{hour}.grib2"))
        })
        .expect("a recorded hour");
    let bytes: &[u8] = match (waves, hour) {
        (false, "000") => include_bytes!("../../../tests/data/nomads/wind-f000.grib2"),
        (false, "003") => include_bytes!("../../../tests/data/nomads/wind-f003.grib2"),
        (false, _) => include_bytes!("../../../tests/data/nomads/wind-f006.grib2"),
        (true, "000") => include_bytes!("../../../tests/data/nomads/waves-f000.grib2"),
        (true, "003") => include_bytes!("../../../tests/data/nomads/waves-f003.grib2"),
        (true, _) => include_bytes!("../../../tests/data/nomads/waves-f006.grib2"),
    };
    bytes.to_vec()
}

/// The recorded run of 12 UTC is there; any other is not.
fn published(path: &str) -> Answer {
    if path.contains("t12z") {
        Answer::Body(200, recorded(path))
    } else {
        Answer::Body(403, NOT_YET.to_vec())
    }
}

fn request() -> Download {
    Download {
        model: ForecastModel::Gfs,
        area: Area {
            south: 47.0,
            north: 49.0,
            west: -125.0,
            east: -122.0,
        },
        wind: true,
        waves: true,
        hours: 6,
        step: 3,
    }
}

fn run(forecasts: &mut Forecasts, request: &Download) -> Downloaded {
    forecasts
        .download(request, &mut |_, _| true)
        .expect("download")
}

fn twelve() -> i64 {
    utc_millis("2026-12-30T12:00:00Z").expect("a time")
}

/// SPEC-0221, criteria 1 to 3: each address, the newest run that has the last hour, and what is kept.
#[test]
fn the_newest_published_run_is_downloaded_and_kept() {
    let (source, asked) = serve(published);
    let directory = Directory::new();
    let mut forecasts = directory.open(&source);
    let done = run(&mut forecasts, &request());

    assert!(!done.stopped);
    let got: Vec<_> = done
        .products
        .iter()
        .map(|p| (p.product, p.run, p.hours.clone(), p.failed.clone()))
        .collect();
    assert_eq!(
        got,
        [
            (Product::Wind, Some(twelve()), vec![0, 3, 6], None),
            (Product::Waves, Some(twelve()), vec![0, 3, 6], None),
        ]
    );
    let bytes: usize = ["000", "003", "006"]
        .iter()
        .map(|hour| recorded(&format!("filter_gfs_0p25 f{hour}&")).len())
        .sum();
    assert_eq!(done.products[0].bytes, bytes as u64);

    let paths = paths(&asked);
    assert_eq!(
        paths[0],
        "/filter_gfs_0p25.pl?dir=%2Fgfs.20261230%2F18%2Fatmos&file=gfs.t18z.pgrb2.0p25.f006\
         &var_UGRD=on&var_VGRD=on&var_GUST=on&var_PRMSL=on&var_TCDC=on&var_PRATE=on\
         &var_LCDC=on&var_MCDC=on&var_HCDC=on&var_VIS=on\
         &var_CRAIN=on&var_CFRZR=on&var_CICEP=on&var_CSNOW=on\
         &lev_10_m_above_ground=on&lev_surface=on&lev_mean_sea_level=on\
         &lev_entire_atmosphere=on&lev_low_cloud_layer=on\
         &lev_middle_cloud_layer=on&lev_high_cloud_layer=on&subregion=&leftlon=235&rightlon=238&toplat=49\
         &bottomlat=47"
    );
    assert_eq!(
        paths[4],
        "/filter_gfswave.pl?dir=%2Fgfs.20261230%2F18%2Fwave%2Fgridded\
         &file=gfswave.t18z.global.0p25.f006.grib2&var_HTSGW=on&var_DIRPW=on&var_PERPW=on\
         &lev_surface=on&subregion=&leftlon=235&rightlon=238&toplat=49&bottomlat=47"
    );
    // 18 UTC, then the last hour of 12 UTC and the hours before it.
    let hours: Vec<_> = paths[..4]
        .iter()
        .map(|path| (path.contains("t18z"), path.contains("f006")))
        .collect();
    assert_eq!(
        hours,
        [(true, true), (false, true), (false, false), (false, false)]
    );
    assert_eq!(paths.len(), 8);

    let datasets = forecasts.datasets().expect("list");
    assert_eq!(datasets.len(), 2);
    // Hour 0 of GFS is numbered as an analysis, and is part of the run all the same.
    assert!(datasets.iter().all(|d| d.first == twelve()), "{datasets:?}");
    let at = Position::from_degrees(48.0, -123.5).expect("a place");
    let time = utc_millis("2026-12-30T16:30:00Z").expect("a time");
    assert_eq!(
        forecasts.sample(&[(at, When::Utc(time))]).expect("sample")[0].len(),
        2
    );
}

/// SPEC-0221, criterion 1: longitudes across Greenwich and the antimeridian are one request.
#[test]
fn longitudes_are_sent_from_0_to_360() {
    for (west, east, sent) in [
        (-2.0, 2.0, "leftlon=358&rightlon=362"),
        (170.0, -170.0, "leftlon=170&rightlon=190"),
        (-180.0, 180.0, "leftlon=180&rightlon=540"),
        (0.5, 10.25, "leftlon=0.5&rightlon=10.25"),
    ] {
        let (source, asked) = serve(|_| Answer::Body(403, NOT_YET.to_vec()));
        let directory = Directory::new();
        let mut download = request();
        (download.area.west, download.area.east) = (west, east);
        download.waves = false;
        run(&mut directory.open(&source), &download);
        assert!(paths(&asked)[0].contains(sent), "{:?}", paths(&asked));
    }
}

/// SPEC-0221, criterion 3: four runs without the last hour fail, and nothing is kept.
#[test]
fn no_run_with_the_last_hour_is_said() {
    let (source, asked) = serve(|_| Answer::Body(403, NOT_YET.to_vec()));
    let directory = Directory::new();
    let mut forecasts = directory.open(&source);
    let done = run(&mut forecasts, &request());

    for product in &done.products {
        assert_eq!((product.run, product.hours.len()), (None, 0));
        assert!(product.failed.as_ref().expect("why").1.contains("no run"));
    }
    let runs: Vec<_> = paths(&asked)[..4]
        .iter()
        .map(|path| path.split("&file=").next().expect("dir").to_owned())
        .collect();
    for (got, want) in runs.iter().zip([
        "20261230%2F18",
        "20261230%2F12",
        "20261230%2F06",
        "20261230%2F00",
    ]) {
        assert!(got.contains(want), "{runs:?}");
    }
    assert_eq!(paths(&asked).len(), 8);
    assert!(forecasts.datasets().expect("list").is_empty());
}

/// The wind of hour 3 answered this way, the rest as recorded.
fn broken(answer: fn(&str) -> Answer) -> (Vec<u32>, String, Vec<u32>, Vec<String>) {
    let (source, asked) = serve(move |path| {
        if path.contains("filter_gfs_0p25") && path.contains("t12z") && path.contains("f003") {
            answer(path)
        } else {
            published(path)
        }
    });
    let directory = Directory::new();
    let mut forecasts = directory.open(&source);
    let done = run(&mut forecasts, &request());
    let wind = &done.products[0];
    let (hour, why) = wind.failed.clone().expect("a failure");
    assert_eq!(hour, 3);
    let kept = forecasts.datasets().expect("list");
    // The waves are still asked for.
    assert_eq!(done.products[1].hours, [0, 3, 6]);
    assert_eq!(kept.len(), 2);
    assert_eq!(
        kept.iter().map(|d| d.last).min(),
        Some(twelve()),
        "the wind ends where its data ends"
    );
    (
        wind.hours.clone(),
        why,
        done.products[1].hours.clone(),
        paths(&asked),
    )
}

/// SPEC-0221, criterion 4: a failed answer.
#[test]
fn a_failed_answer_ends_its_model_there() {
    let (kept, why, _, paths) = broken(|_| Answer::Body(500, b"no".to_vec()));
    assert_eq!(kept, [0]);
    assert!(why.contains("500"), "{why}");
    let wind: Vec<_> = paths
        .iter()
        .filter(|path| path.contains("filter_gfs_0p25") && path.contains("t12z"))
        .collect();
    // Hour 6, hour 0 and hour 3 three times (SPEC-0254), and hour 6 is not imported.
    assert_eq!(wind.len(), 5);
}

/// SPEC-0221, criterion 4: cut off, not GRIB2, of another hour and too large.
#[test]
fn an_answer_that_is_not_what_was_asked_for_is_not_kept() {
    type Case = (fn(&str) -> Answer, &'static str);
    let cases: [Case; 5] = [
        (
            |path| {
                let body = recorded(path);
                Answer::CutOff(body.len(), body[..body.len() / 2].to_vec())
            },
            "cut off",
        ),
        (
            |path| {
                let body = recorded(path);
                let half = body[..body.len() / 2].to_vec();
                Answer::Body(200, half)
            },
            "ends early",
        ),
        (
            |_| Answer::Body(200, b"<html>over the limit</html>".to_vec()),
            "not a GRIB file",
        ),
        (
            |_| Answer::Body(200, recorded("filter_gfs_0p25 f006&")),
            "not the run and hour",
        ),
        (
            |_| Answer::Body(200, vec![0; 20 * 1024 * 1024 + 1]),
            "too large",
        ),
    ];
    for (answer, reason) in cases {
        let (kept, why, ..) = broken(answer);
        assert_eq!(kept, [0]);
        assert!(why.contains(reason), "{why}: not {reason}");
    }
}

/// SPEC-0221, criterion 5: refused before anything is asked.
#[test]
fn a_request_out_of_range_asks_nothing() {
    let (source, asked) = serve(published);
    let directory = Directory::new();
    let mut forecasts = directory.open(&source);
    let good = request();
    let area = |south, north| Area {
        south,
        north,
        ..good.area
    };
    for bad in [
        Download {
            area: area(49.0, 47.0),
            ..good
        },
        Download {
            area: area(47.0, 47.0),
            ..good
        },
        Download {
            area: area(f64::NAN, 49.0),
            ..good
        },
        Download {
            area: area(47.0, 91.0),
            ..good
        },
        Download {
            area: Area {
                west: 10.0,
                east: 10.0,
                ..good.area
            },
            ..good
        },
        Download {
            area: Area {
                west: 180.0,
                east: -180.0,
                ..good.area
            },
            ..good
        },
        Download {
            wind: false,
            waves: false,
            ..good
        },
        Download { hours: 387, ..good },
        Download { hours: 7, ..good },
        Download { step: 2, ..good },
        Download { step: 0, ..good },
        Download {
            step: 1,
            hours: 121,
            ..good
        },
    ] {
        let got = forecasts.download(&bad, &mut |_, _| true);
        assert!(matches!(got, Err(ForecastError::BadRequest(_))), "{bad:?}");
    }
    assert!(paths(&asked).is_empty());
}

/// SPEC-0221, criteria 6 and 7: nothing is asked without a request, and requests keep their distance.
#[test]
fn requests_are_apart() {
    let (mut source, asked) = serve(published);
    source.pause = Duration::from_millis(50);
    let directory = Directory::new();
    let mut forecasts = directory.open(&source);
    forecasts.datasets().expect("list");
    assert!(paths(&asked).is_empty());
    run(&mut forecasts, &request());
    let asked = asked.lock().expect("log");
    for pair in asked.windows(2) {
        assert!(pair[1].0 - pair[0].0 >= Duration::from_millis(50));
    }
}

/// SPEC-0221, criteria 8 and 10: progress, stopping, and reading meanwhile.
#[test]
fn the_caller_follows_and_stops_a_download() {
    let (source, asked) = serve(published);
    let directory = Directory::new();
    let mut forecasts = directory.open(&source);
    let reader = directory.open(&source);
    let mut told = Vec::new();
    let done = forecasts
        .download(&request(), &mut |done, total| {
            told.push((done, total, reader.datasets().expect("list").len()));
            done < 2
        })
        .expect("download");

    assert!(done.stopped);
    // The run of 18 UTC is not there: the caller hears of it before the next is tried.
    assert_eq!(told, [(0, 6, 0), (1, 6, 0), (2, 6, 1)]);
    assert_eq!(done.products[0].hours, [0]);
    assert_eq!(paths(&asked).len(), 3);
    assert_eq!(forecasts.datasets().expect("list").len(), 1);
}

/// SPEC-0221, criterion 8: a stop when all of a model is in loses none of it.
#[test]
fn a_stop_after_the_last_answer_of_a_model_keeps_all_of_it() {
    let (source, _) = serve(published);
    let directory = Directory::new();
    let mut forecasts = directory.open(&source);
    let done = forecasts
        .download(&request(), &mut |done, _| done < 3)
        .expect("download");
    assert!(done.stopped);
    assert_eq!(done.products[0].hours, [0, 3, 6]);
    assert!(done.products[1].hours.is_empty());
}

/// SPEC-0221, criteria 4 and 8: after a model fails the count goes on to its end, and a model whose
/// last hour fails keeps nothing.
#[test]
fn a_failed_last_hour_keeps_nothing_of_its_model() {
    let (source, _) = serve(|path| {
        if path.contains("filter_gfs_0p25") {
            Answer::Body(500, Vec::new())
        } else {
            published(path)
        }
    });
    let directory = Directory::new();
    let mut forecasts = directory.open(&source);
    let mut told = Vec::new();
    let done = forecasts
        .download(&request(), &mut |done, total| {
            told.push((done, total));
            true
        })
        .expect("download");
    assert!(done.products[0].hours.is_empty());
    assert_eq!(done.products[1].hours, [0, 3, 6]);
    // Told before each time the request is made again (SPEC-0254), then that the model is done with.
    told.dedup();
    assert_eq!(told[..2], [(0, 6), (3, 6)]);
    assert_eq!(told.last(), Some(&(6, 6)));
    assert_eq!(forecasts.datasets().expect("list").len(), 1);
}

/// SPEC-0221, criterion 3: a file that is not found is a run that is not there.
#[test]
fn a_run_answered_with_not_found_is_passed_over() {
    let (source, _) = serve(|path| {
        if path.contains("t12z") {
            published(path)
        } else {
            Answer::Body(404, Vec::new())
        }
    });
    let directory = Directory::new();
    let done = run(&mut directory.open(&source), &request());
    assert_eq!(done.products[0].run, Some(twelve()));
}

/// SPEC-0221, criterion 9: the same again changes nothing.
#[test]
fn the_same_download_again_leaves_the_store_as_it_was() {
    let (source, _) = serve(published);
    let directory = Directory::new();
    let mut forecasts = directory.open(&source);
    run(&mut forecasts, &request());
    let before = forecasts.datasets().expect("list");
    let done = run(&mut forecasts, &request());
    assert_eq!(done.products[0].hours, [0, 3, 6]);
    assert_eq!(forecasts.datasets().expect("list"), before);
}

/// The addresses asked since the first `before`.
fn asked_since(asked: &crate::forecast::testing::Asked, before: usize) -> Vec<String> {
    paths(asked).split_off(before)
}

fn wind_only() -> Download {
    Download {
        waves: false,
        ..request()
    }
}

// SPEC-0265, criterion 1
#[test]
fn a_repeat_asks_only_for_what_a_failed_download_lacks() {
    let fail = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
    let failing = std::sync::Arc::clone(&fail);
    let (source, asked) = serve(move |path| {
        if path.contains("f003") && failing.load(std::sync::atomic::Ordering::SeqCst) {
            Answer::Body(400, Vec::new())
        } else {
            published(path)
        }
    });
    let directory = Directory::new();
    let mut forecasts = directory.open(&source);
    assert_eq!(run(&mut forecasts, &wind_only()).products[0].hours, [0]);
    fail.store(false, std::sync::atomic::Ordering::SeqCst);
    let before = paths(&asked).len();
    let done = run(&mut forecasts, &wind_only());
    assert_eq!(done.products[0].hours, [0, 3, 6]);
    let again = asked_since(&asked, before);
    assert!(again.iter().all(|path| !path.contains("f000")), "{again:?}");
}

// SPEC-0265, criteria 2 and 3
#[test]
fn a_kept_hour_is_not_asked_for_until_its_forecast_is_deleted() {
    let (source, asked) = serve(published);
    let directory = Directory::new();
    let mut forecasts = directory.open(&source);
    run(&mut forecasts, &wind_only());
    let before = paths(&asked).len();
    let done = run(&mut forecasts, &wind_only());
    assert_eq!(done.products[0].hours, [0, 3, 6]);
    assert_eq!(done.products[0].bytes, 0);
    // Only the runs newer than the kept one are asked about.
    let again = asked_since(&asked, before);
    assert!(again.iter().all(|path| !path.contains("t12z")), "{again:?}");

    let id = forecasts.datasets().expect("list")[0].id;
    forecasts.delete(id).expect("deleted");
    run(&mut forecasts, &wind_only());
    assert_eq!(forecasts.datasets().expect("list").len(), 1);
}

// SPEC-0265, criterion 4
#[test]
fn another_area_is_asked_for() {
    let (source, asked) = serve(published);
    let directory = Directory::new();
    let mut forecasts = directory.open(&source);
    run(&mut forecasts, &wind_only());
    let before = paths(&asked).len();
    let mut wider = wind_only();
    wider.area.north = 49.5;
    run(&mut forecasts, &wider);
    let again = asked_since(&asked, before);
    assert_eq!(again.iter().filter(|path| path.contains("t12z")).count(), 3);
}

/// SPEC-0355, criterion 7: a GFS answer without visibility or a flag is a failed one.
#[test]
fn an_answer_without_visibility_or_a_flag_is_refused() {
    for (category, number) in [(19, 0), (1, 195), (6, 4)] {
        let (source, _) = serve(move |path| match published(path) {
            Answer::Body(200, body) if path.contains("filter_gfs_0p25") => {
                Answer::Body(200, without(&body, category, number))
            }
            other => other,
        });
        let directory = Directory::new();
        let done = run(&mut directory.open(&source), &request());
        let why = done.products[0].failed.clone().expect("a failure").1;
        assert!(why.contains("lacks"), "{category} {number}: {why}");
    }
}
