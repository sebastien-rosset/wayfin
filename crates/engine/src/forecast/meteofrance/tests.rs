//! SPEC-0223, against packages of a small made-up grid, with the order and headers of
//! Météo-France's.

use std::collections::BTreeMap;

use engine_api::{
    Amount, Area, Download, Downloaded, ForecastChange, ForecastError, ForecastModel, ForecastRead,
    Measure, Position, Product, When as TimeAsked, utc_millis,
};

use crate::forecast::testing::{Answer, Asked, Directory, paths, serve_ranges};

/// When a field of a package is for.
#[derive(Clone, Copy, PartialEq)]
enum When {
    /// At each hour.
    At,
    /// At each hour but 0.
    AfterTheStart,
    /// The largest of the hour before: none at hour 0.
    HourBefore,
    /// The total since the run: none at hour 0.
    SinceTheRun,
}

/// Category, number, level type, level and time: in the order of an SP1 package, but for the place
/// of cloud and rain, with one field that is not wanted last.
const PACKAGE: [(u8, u8, u8, u32, When); 9] = [
    (2, 0, 103, 10, When::At),
    (2, 1, 103, 10, When::At),
    (2, 22, 103, 10, When::HourBefore),
    (2, 2, 103, 10, When::At),
    (2, 3, 103, 10, When::At),
    (3, 1, 101, 0, When::At),
    (6, 1, 1, 0, When::AfterTheStart),
    (1, 52, 1, 0, When::SinceTheRun),
    (0, 0, 103, 2, When::At),
];

/// The same of an SP2 package: the low, high and middle cloud, after a field that is not wanted.
const SECOND: [(u8, u8, u8, u32, When); 4] = [
    (0, 6, 103, 2, When::At),
    (6, 3, 1, 0, When::AfterTheStart),
    (6, 5, 1, 0, When::AfterTheStart),
    (6, 4, 1, 0, When::AfterTheStart),
];

fn section(number: u8, content: &[u8]) -> Vec<u8> {
    let length = u32::try_from(content.len() + 5).expect("a small section");
    let mut section = length.to_be_bytes().to_vec();
    section.push(number);
    section.extend(content);
    section
}

/// The date and time of the run of the day in the tests, `hour` hours after 00 UTC of 30 December.
fn date(hour: u32) -> [u8; 7] {
    let day = 30 + u8::try_from(hour / 24).expect("two days");
    let hour = u8::try_from(hour % 24).expect("an hour");
    [0x07, 0xEA, 12, day, hour, 0, 0]
}

/// One field on a grid of five by five points a degree apart, from 50°N 6°W to 46°N 2°W: each
/// point's value is its place in the file, over `base`.
fn message(
    run: u32,
    (category, number, level_type, level, when): (u8, u8, u8, u32, When),
    hour: u32,
    base: f32,
) -> Vec<u8> {
    let mut identification = vec![0, 85, 0, 0, 2, 1, 1];
    identification.extend(date(run));
    identification.extend([0, 1]);
    let mut grid = vec![0, 0, 0, 0, 25, 0, 0, 0, 0, 6];
    grid.extend([0; 15]);
    for value in [5_u32, 5] {
        grid.extend(value.to_be_bytes());
    }
    grid.extend([0, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF]);
    // First latitude and longitude, flags, last latitude and longitude, increments.
    grid.extend(50_000_000_u32.to_be_bytes());
    grid.extend(354_000_000_u32.to_be_bytes());
    grid.push(48);
    grid.extend(46_000_000_u32.to_be_bytes());
    grid.extend(358_000_000_u32.to_be_bytes());
    grid.extend(1_000_000_u32.to_be_bytes());
    grid.extend(1_000_000_u32.to_be_bytes());
    grid.push(0);
    let over = matches!(when, When::HourBefore | When::SinceTheRun);
    let start = match when {
        When::HourBefore => hour - 1,
        When::SinceTheRun => 0,
        _ => hour,
    };
    let template: u16 = if over { 8 } else { 0 };
    let mut product = vec![0, 0];
    product.extend(template.to_be_bytes());
    product.extend([category, number, 2, 0, 204, 0, 0, 0, 1]);
    product.extend(start.to_be_bytes());
    product.extend([level_type, 0]);
    product.extend(level.to_be_bytes());
    product.extend([255, 0, 0, 0, 0, 0]);
    if over {
        product.extend(date(run + hour));
        // One range, nothing missing, the maximum or the sum, of an hour.
        let statistic = if when == When::SinceTheRun { 1 } else { 2 };
        product.extend([1, 0, 0, 0, 0, statistic, 2, 1, 0, 0, 0, 1, 1, 0, 0, 0, 0]);
    }
    let mut representation = 25_u32.to_be_bytes().to_vec();
    representation.extend([0, 0]);
    representation.extend(base.to_be_bytes());
    representation.extend([0, 0, 0, 0, 16, 0]);
    let data: Vec<u8> = (0..25_u16).flat_map(u16::to_be_bytes).collect();
    let mut body = section(1, &identification);
    body.extend(section(3, &grid));
    body.extend(section(4, &product));
    body.extend(section(5, &representation));
    body.extend(section(6, &[255]));
    body.extend(section(7, &data));
    let mut message = b"GRIB\0\0\0\x02".to_vec();
    message.extend((body.len() as u64 + 20).to_be_bytes());
    message.extend(body);
    message.extend(b"7777");
    message
}

/// The first hour of a field in a package that starts at `first`.
fn first_of(when: When, first: u32) -> u32 {
    if when == When::At {
        first
    } else {
        first.max(1)
    }
}

/// A package of the run at `run` hours, for the forecast hours `first` to `last`, and where each
/// message is in it.
fn package(run: u32, first: u32, last: u32) -> (Vec<u8>, Vec<(usize, usize)>) {
    packed(&PACKAGE, run, first, last)
}

fn packed(
    kinds: &[(u8, u8, u8, u32, When)],
    run: u32,
    first: u32,
    last: u32,
) -> (Vec<u8>, Vec<(usize, usize)>) {
    let mut bytes = Vec::new();
    let mut at = Vec::new();
    for &kind in kinds {
        let from = first_of(kind.4, first);
        for hour in from..=last {
            let message = message(run, kind, hour, 3.0);
            at.push((bytes.len(), bytes.len() + message.len() - 1));
            bytes.extend(message);
        }
    }
    (bytes, at)
}

/// Where in a package the message of a kind and a forecast hour is.
fn index_of(first: u32, last: u32, kind: usize, hour: u32) -> usize {
    index_in(&PACKAGE, first, last, kind, hour)
}

fn index_in(
    kinds: &[(u8, u8, u8, u32, When)],
    first: u32,
    last: u32,
    kind: usize,
    hour: u32,
) -> usize {
    let before: u32 = kinds[..kind]
        .iter()
        .map(|kind| last - first_of(kind.4, first) + 1)
        .sum();
    (before + hour - first_of(kinds[kind].4, first)) as usize
}

/// The last message wanted of an hour: its total of rain, or at hour 0 its pressure.
fn last_wanted(first: u32, last: u32, hour: u32) -> usize {
    index_of(first, last, if hour == 0 { 5 } else { 7 }, hour)
}

/// The group of a path of an SP1 package of the run of 18 UTC.
fn group(path: &str) -> Option<(u32, u32)> {
    group_of(path, "SP1")
}

fn group_of(path: &str, name: &str) -> Option<(u32, u32)> {
    let (_, file) = path.split_once(&format!(
        "/pnt/2026-12-30T18:00:00Z/arome/0025/{name}/arome__0025__{name}__"
    ))?;
    let (hours, rest) = file.split_once("__")?;
    (rest == "2026-12-30T18:00:00Z.grib2").then_some(())?;
    let (first, last) = hours.strip_suffix('H')?.split_once('H')?;
    Some((first.parse().ok()?, last.parse().ok()?))
}

/// The bytes asked for of a file, as a server gives them.
fn part(bytes: &[u8], range: Option<(usize, usize)>) -> Answer {
    match range {
        Some((first, _)) if first >= bytes.len() => Answer::Body(416, Vec::new()),
        Some((first, last)) => Answer::Body(206, bytes[first..=last.min(bytes.len() - 1)].to_vec()),
        None => Answer::Body(200, bytes.to_vec()),
    }
}

fn published(path: &str, range: Option<(usize, usize)>) -> Answer {
    if let Some((first, last)) = group(path) {
        part(&package(18, first, last).0, range)
    } else if let Some((first, last)) = group_of(path, "SP2") {
        part(&packed(&SECOND, 18, first, last).0, range)
    } else {
        Answer::Body(404, Vec::new())
    }
}

fn request() -> Download {
    Download {
        model: ForecastModel::Arome,
        area: Area {
            south: 47.1,
            north: 48.9,
            west: -4.9,
            east: -3.1,
        },
        wind: true,
        waves: true,
        hours: 12,
        step: 6,
    }
}

fn run(directory: &Directory, source: &crate::forecast::nomads::Source) -> Downloaded {
    directory
        .open(source)
        .download(&request(), &mut |_, _| true)
        .expect("a download")
}

fn count(asked: &Asked) -> usize {
    asked.lock().expect("log").len()
}

// SPEC-0223, criteria 1, 2, 5 and 6; SPEC-0305, criterion 7; SPEC-0355, criterion 7
#[test]
fn arome_is_downloaded_message_by_message_and_cut_to_the_area() {
    let directory = Directory::new();
    let (source, asked) = serve_ranges(published);
    let done = run(&directory, &source);
    let [wind] = done.products.as_slice() else {
        panic!("one model: {done:?}");
    };
    assert_eq!(wind.product, Product::Wind);
    assert_eq!(wind.run, utc_millis("2026-12-30T18:00:00Z"));
    assert_eq!((&wind.hours[..], &wind.failed), (&[0, 6, 12][..], &None));

    // Every request is a range. Each start is read once, in order, up to the last message wanted,
    // and whole messages are asked for only for the fields wanted of the hours asked.
    let asked = asked.lock().expect("log").clone();
    let mut received = 0;
    // Whether the package is SP2, and its first hour.
    let mut starts = BTreeMap::new();
    let mut whole = Vec::new();
    for (_, path, range) in &asked {
        let second = group(path).is_none();
        let (kinds, name): (&[_], _) = if second {
            (&SECOND, "SP2")
        } else {
            (&PACKAGE, "SP1")
        };
        let (first, last) = group_of(path, name).expect("a package");
        let (bytes, messages) = packed(kinds, 18, first, last);
        let (from, to) = range.expect("a range");
        let index = messages
            .iter()
            .position(|&(start, _)| start == from)
            .expect("from the start of a message");
        received += (to.min(bytes.len() - 1) - from + 1) as u64;
        if to == from + 255 {
            starts
                .entry((second, first))
                .or_insert_with(Vec::new)
                .push(index);
        } else {
            assert_eq!(to, messages[index].1, "{path}");
            whole.push((second, first, index));
        }
    }
    // Of SP2, up to the middle cloud, which is the last in it.
    let expected: BTreeMap<(bool, u32), Vec<usize>> = [
        (false, 0, last_wanted(0, 6, 6)),
        (false, 7, last_wanted(7, 12, 12)),
        (true, 0, index_in(&SECOND, 0, 6, 3, 6)),
        (true, 7, index_in(&SECOND, 7, 12, 3, 12)),
    ]
    .into_iter()
    .map(|(second, first, last)| ((second, first), (0..=last).collect()))
    .collect();
    assert_eq!(starts, expected);
    whole.sort_unstable();
    let mut wanted = Vec::new();
    for (first, last, hour) in [(0, 6, 0), (0, 6, 6), (7, 12, 12)] {
        for kind in [2, 3, 4, 5, 6, 7] {
            // Hour 0 has no gust, cloud or rain.
            if !(hour == 0 && matches!(kind, 2 | 6 | 7)) {
                wanted.push((false, first, index_of(first, last, kind, hour)));
            }
        }
        if hour != 0 {
            for kind in [1, 2, 3] {
                wanted.push((true, first, index_in(&SECOND, first, last, kind, hour)));
            }
        }
    }
    wanted.sort_unstable();
    assert_eq!(whole, wanted);
    assert_eq!(wind.bytes, received);

    let forecasts = directory.open(&source);
    let datasets = forecasts.datasets().expect("datasets");
    let [dataset] = datasets.as_slice() else {
        panic!("one dataset: {datasets:?}");
    };
    assert_eq!(
        (dataset.area.south, dataset.area.north),
        (47.0, 49.0),
        "{dataset:?}"
    );
    assert_eq!((dataset.area.west, dataset.area.east), (-5.0, -3.0));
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
            Measure::Precipitation
        ]
    );
    assert_eq!(
        dataset.source.attribution(),
        Some("Source: Météo-France, Licence Ouverte 2.0")
    );
    // Centre 84 is Météo-France's too.
    let engine_api::Source::Model(of) = &dataset.source else {
        panic!("a model's: {:?}", dataset.source);
    };
    let other = engine_api::ModelRun { centre: 84, ..*of };
    assert_eq!(other.attribution(), of.attribution());
    let place = Position::from_degrees(48.0, -4.0).expect("a place");
    let at = utc_millis("2026-12-31T00:00:00Z").expect("a time");
    let samples = forecasts
        .sample(&[(place, TimeAsked::Utc(at))])
        .expect("sample");
    // The point is the third of the third row of the file: 3 + 12.
    let gust = samples[0][0]
        .values
        .iter()
        .find(|value| value.measure == Measure::Gust)
        .expect("gust");
    assert_eq!(gust.amount, Some(Amount::Number(15.0)));
}

// SPEC-0223, criterion 2: an area that reaches past the model's keeps the part inside.
#[test]
fn an_area_partly_outside_keeps_the_part_inside() {
    let directory = Directory::new();
    let (source, _) = serve_ranges(published);
    let mut asked_for = request();
    asked_for.area = Area {
        south: 48.5,
        north: 56.0,
        west: -13.0,
        east: -4.5,
    };
    let done = directory
        .open(&source)
        .download(&asked_for, &mut |_, _| true)
        .expect("a download");
    assert_eq!(done.products[0].failed, None);
    let datasets = directory.open(&source).datasets().expect("datasets");
    assert_eq!(
        (datasets[0].area.south, datasets[0].area.north),
        (48.0, 50.0)
    );
    assert_eq!((datasets[0].area.west, datasets[0].area.east), (-6.0, -4.0));
}

// SPEC-0223, criterion 3
#[test]
fn a_run_not_yet_published_gives_the_one_before() {
    let directory = Directory::new();
    let (source, asked) =
        serve_ranges(
            |path, range| match path.split_once("/pnt/2026-12-30T15:00:00Z/") {
                Some((_, file)) => {
                    let (first, last) = if file.contains("__07H12H__") {
                        (7, 12)
                    } else {
                        (0, 6)
                    };
                    let kinds: &[_] = if file.contains("/SP2/") {
                        &SECOND
                    } else {
                        &PACKAGE
                    };
                    part(&packed(kinds, 15, first, last).0, range)
                }
                None => Answer::Body(404, Vec::new()),
            },
        );
    let done = run(&directory, &source);
    assert_eq!(done.products[0].run, utc_millis("2026-12-30T15:00:00Z"));
    assert_eq!(done.products[0].hours, [0, 6, 12]);
    assert!(paths(&asked)[0].contains("T18:00:00Z"));
}

// SPEC-0223, criterion 3
#[test]
fn a_bad_answer_ends_an_arome_download_there() {
    type Server = fn(&str, Option<(usize, usize)>) -> Answer;
    let cases: [(Server, &str); 5] = [
        // A package of the first hours that is not there.
        (
            |path, range| match group(path) {
                Some((0, _)) => Answer::Body(404, Vec::new()),
                _ => published(path, range),
            },
            "404",
        ),
        // A package that ends before the fields wanted.
        (
            |path, range| match group(path) {
                Some((0, last)) => {
                    let (bytes, messages) = package(18, 0, last);
                    part(&bytes[..messages[20].0], range)
                }
                _ => published(path, range),
            },
            "lacks",
        ),
        // Bytes that are no message.
        (
            |path, range| match group(path) {
                Some((0, _)) => part(&[b'x'; 600], range),
                _ => published(path, range),
            },
            "cannot be read",
        ),
        // A message that says it is larger than any that is taken.
        (
            |path, range| match group(path) {
                Some((0, last)) => {
                    let mut bytes = package(18, 0, last).0;
                    // The gust of hour 1 is message 14, after the direction and the speed; message 20 is
                    // the eastward wind of hour 0, the first wanted of that hour.
                    let at = package(18, 0, last).1[20].0;
                    bytes[at + 8..at + 16].copy_from_slice(&(6_u64 << 20).to_be_bytes());
                    part(&bytes, range)
                }
                _ => published(path, range),
            },
            "too large",
        ),
        // A message cut off.
        (
            |path, range| match (group(path), range) {
                (Some((0, _)), Some((from, to))) if to != from + 255 => {
                    Answer::CutOff(to - from + 1, vec![0; 10])
                }
                _ => published(path, range),
            },
            "cut off",
        ),
    ];
    for (server, why) in cases {
        let directory = Directory::new();
        let (source, _) = serve_ranges(server);
        let done = run(&directory, &source);
        let failed = done.products[0].failed.clone().expect("a failure");
        assert_eq!(failed.0, 0, "{failed:?}");
        assert!(failed.1.contains(why), "{failed:?} {why}");
        // No last hour alone: a gap is never kept.
        assert_eq!(directory.open(&source).datasets().expect("datasets"), []);
    }
}

// SPEC-0223, criterion 3
#[test]
fn an_arome_download_stops_and_repeats_as_others_do() {
    let directory = Directory::new();
    let (source, _) = serve_ranges(published);
    let mut told = Vec::new();
    let done = directory
        .open(&source)
        .download(&request(), &mut |done, total| {
            told.push((done, total));
            done < 2
        })
        .expect("a download");
    assert!(done.stopped);
    // The caller is also told between the requests of an hour (SPEC-0254), the count unchanged.
    told.dedup();
    assert_eq!(told, [(0, 3), (1, 3), (2, 3)]);
    run(&directory, &source);
    let first = directory.open(&source).datasets().expect("datasets");
    run(&directory, &source);
    assert_eq!(directory.open(&source).datasets().expect("datasets"), first);
}

fn outside(south: f64, north: f64, west: f64, east: f64) -> Area {
    Area {
        south,
        north,
        west,
        east,
    }
}

// SPEC-0223, criterion 4
#[test]
fn what_arome_cannot_do_asks_nothing() {
    let directory = Directory::new();
    let (source, asked) = serve_ranges(published);
    let changes: [fn(&mut Download); 7] = [
        |r| r.wind = false,
        |r| r.step = 12,
        |r| r.hours = 54,
        |r| r.area = outside(56.0, 58.0, -4.0, -3.0),
        |r| r.area = outside(30.0, 37.0, -4.0, -3.0),
        |r| r.area = outside(47.0, 48.0, -20.0, -13.0),
        |r| r.area = outside(47.0, 48.0, 170.0, -170.0),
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
    assert_eq!(count(&asked), 0);
}

// SPEC-0223, criterion 3
#[test]
fn four_runs_are_tried_and_no_more() {
    let directory = Directory::new();
    let (source, asked) = serve_ranges(|_, _| Answer::Body(404, Vec::new()));
    let done = run(&directory, &source);
    let why = done.products[0].failed.clone().expect("a failure").1;
    assert!(why.contains("404"), "{why}");
    let runs: Vec<String> = paths(&asked)
        .iter()
        .map(|path| path.split('/').nth(2).expect("a run").to_owned())
        .collect();
    assert_eq!(
        runs,
        [
            "2026-12-30T18:00:00Z",
            "2026-12-30T15:00:00Z",
            "2026-12-30T12:00:00Z",
            "2026-12-30T09:00:00Z"
        ]
    );
}

// SPEC-0223, criterion 3
#[test]
fn another_run_than_asked_and_endless_or_whole_answers_are_refused() {
    type Server = fn(&str, Option<(usize, usize)>) -> Answer;
    let cases: [(Server, &str); 3] = [
        // The package of hours 0 to 6 holds another run's fields.
        (
            |path, range| match group(path) {
                Some((0, last)) => part(&package(15, 0, last).0, range),
                _ => published(path, range),
            },
            "not the run",
        ),
        // Small messages that never give what is wanted.
        (
            |path, range| match group(path) {
                Some((0, _)) => part(&message(18, PACKAGE[6], 0, 1.0).repeat(1_100), range),
                _ => published(path, range),
            },
            "too large",
        ),
        // A server that ignores the range and gives the whole package.
        (
            |path, range| match group(path) {
                Some((0, last)) => Answer::Body(200, package(18, 0, last).0),
                _ => published(path, range),
            },
            "too large",
        ),
    ];
    for (server, why) in cases {
        let directory = Directory::new();
        let (source, _) = serve_ranges(server);
        let done = run(&directory, &source);
        let failed = done.products[0].failed.clone().expect("a failure");
        assert!(failed.1.contains(why), "{failed:?} {why}");
        assert_eq!(directory.open(&source).datasets().expect("datasets"), []);
    }
}

// SPEC-0355, criterion 7: a second package that ends without a layer of cloud is a failed answer.
#[test]
fn a_package_without_a_layer_of_cloud_is_refused() {
    let directory = Directory::new();
    let (source, _) = serve_ranges(|path, range| match group_of(path, "SP2") {
        Some((first, last)) => {
            // Without the middle cloud, which is the last in it.
            let (bytes, messages) = packed(&SECOND, 18, first, last);
            let end = messages[index_in(&SECOND, first, last, 3, first.max(1))].0;
            part(&bytes[..end], range)
        }
        None => published(path, range),
    });
    let done = run(&directory, &source);
    let why = done.products[0].failed.clone().expect("a failure").1;
    assert!(why.contains("lacks"), "{why}");
    assert_eq!(directory.open(&source).datasets().expect("datasets"), []);
}
