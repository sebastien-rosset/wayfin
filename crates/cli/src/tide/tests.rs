#![allow(clippy::expect_used)]

use std::ffi::OsString;

use engine_api::{
    Position, TideEvent, TideEventKind, TideKind, TideStation, TidesDownloaded, When, utc_millis,
};

use super::{
    EVERYWHERE, Request, progress_line, request, times, write_done, write_events, write_station,
    write_values,
};

fn asked(words: &[&str]) -> Option<Request> {
    request(&words.iter().map(OsString::from).collect::<Vec<_>>())
}

// SPEC-0256, criterion 8
#[test]
fn what_is_typed_is_what_is_asked() {
    assert_eq!(
        (
            EVERYWHERE.south,
            EVERYWHERE.west,
            EVERYWHERE.north,
            EVERYWHERE.east
        ),
        (-90.0, -180.0, 90.0, 180.0)
    );
    let Some(Request::Stations(area)) = asked(&["stations", "1", "2", "3", "4"]) else {
        panic!("stations of an area");
    };
    assert_eq!(
        (area.south, area.west, area.north, area.east),
        (1.0, 2.0, 3.0, 4.0)
    );
    let time = utc_millis("2026-03-01T00:00:00Z");
    let at = |words: &[&str]| match asked(words) {
        Some(Request::At(id, from, hours, step)) => Some((id, from, hours, step)),
        _ => None,
    };
    assert_eq!(at(&["at", "a"]), Some(("a".to_owned(), None, 24, 60)));
    assert_eq!(
        at(&[
            "at",
            "a",
            "2026-03-01T00:00:00Z",
            "--hours",
            "0",
            "--step",
            "1"
        ]),
        Some(("a".to_owned(), time.map(engine_api::When::Utc), 0, 1))
    );
    for refused in [
        &["at", "a", "--hours", "-1"][..],
        &["at", "a", "--step", "0"],
        &["at", "a", "--step", "-5"],
        &["at", "a", "tomorrow"],
        &["at", "a", "2026-03-01T00:00:00Z", "2026-03-01T00:00:00Z"],
    ] {
        assert!(asked(refused).is_none(), "{refused:?}");
    }
}

// SPEC-0256, criterion 8
#[test]
fn the_times_are_those_asked_for() {
    assert_eq!(times(0, 2, 60), [0, 3_600_000, 7_200_000]);
    assert_eq!(times(10, 1, 25), [10, 1_500_010, 3_000_010]);
}

// SPEC-0256, criteria 6 and 8
#[test]
fn a_download_and_a_prediction_are_said() {
    let mut said = None;
    assert_eq!(progress_line(&mut said, 0, 0), None);
    assert_eq!(progress_line(&mut said, 0, 2), Some("0 of 2".to_owned()));
    assert_eq!(progress_line(&mut said, 0, 2), None);
    assert_eq!(progress_line(&mut said, 1, 2), Some("1 of 2".to_owned()));

    let text = |out: Vec<u8>| String::from_utf8(out).expect("text");
    let kept = |done: &TidesDownloaded| {
        let mut out = Vec::new();
        let result = write_done(&mut out, done).map(|written| written.expect("written"));
        (result, text(out))
    };
    let mut done = TidesDownloaded {
        current: false,
        stations: 2,
        ..TidesDownloaded::default()
    };
    assert_eq!(kept(&done), (Ok(()), "2 stations kept\n".to_owned()));
    done.failed.push(("9".to_owned(), "why".to_owned()));
    let (result, out) = kept(&done);
    assert!(result.is_err() && out.ends_with("9: why\n"), "{out}");
    done.unanswered = true;
    assert!(
        kept(&done)
            .0
            .expect_err("lost")
            .contains("no longer answers")
    );

    let written = |kind| {
        let mut out = Vec::new();
        write_values(&mut out, kind, &[0, 1, 2], &[1.5, -0.25, 0.0]).expect("written");
        let text = text(out);
        text.lines()
            .map(|line| line.split_once(".00").expect("a time").1.to_owned())
            .map(|line| line.split_once("Z ").expect("a value").1.to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(written(TideKind::Height), ["1.50 m", "-0.25 m", "0.00 m"]);
    let stream = TideKind::Stream {
        flood: 0.0,
        depth: None,
    };
    assert_eq!(
        written(stream),
        ["1.50 m/s flood", "0.25 m/s ebb", "0.00 m/s flood"]
    );
}

// SPEC-0256, criteria 2 and 8
#[test]
fn a_station_is_said() {
    let mut station = TideStation {
        reference: None,
        id: "A".to_owned(),
        name: "West\u{1b}Point".to_owned(),
        position: Position::from_degrees(47.5, -122.25).expect("a place"),
        kind: TideKind::Height,
        datum: Some("MLLW".to_owned()),
        attribution: None,
    };
    let said = |station: &TideStation| {
        let mut out = Vec::new();
        write_station(&mut out, station).expect("written");
        String::from_utf8(out).expect("text")
    };
    let height = said(&station);
    assert!(height.starts_with("A 47.5000 -122.2500 height above MLLW: West"));
    assert!(!height.contains('\u{1b}'), "{height}");
    station.kind = TideKind::Stream {
        flood: std::f64::consts::PI,
        depth: Some(5.0),
    };
    station.attribution = Some("by someone".to_owned());
    let stream = said(&station);
    assert!(stream.contains("stream, flood 180 deg at 5 m deep: "));
    assert!(stream.ends_with("\n  by someone\n"), "{stream}");
}

// SPEC-0300, criterion 6
#[test]
fn events_are_asked_and_said() {
    let of = |words: &[&str]| match asked(words) {
        Some(Request::Events(id, from, hours)) => Some((id, from, hours)),
        _ => None,
    };
    let time = utc_millis("2026-03-01T00:00:00Z");
    assert_eq!(of(&["events", "a"]), Some(("a".to_owned(), None, 24)));
    assert_eq!(
        of(&["events", "a", "2026-03-01T00:00:00Z", "--hours", "48"]),
        Some(("a".to_owned(), time.map(When::Utc), 48))
    );
    for refused in [
        &["events"][..],
        &["events", "a", "--hours", "-1"],
        &["events", "a", "--step", "5"],
    ] {
        assert!(asked(refused).is_none(), "{refused:?}");
    }

    let events: Vec<TideEvent> = [
        (TideEventKind::High, 1.5),
        (TideEventKind::Low, -0.25),
        (TideEventKind::Slack, 0.0),
        (TideEventKind::MaxFlood, 1.0),
        (TideEventKind::MaxEbb, -0.75),
    ]
    .map(|(kind, value)| TideEvent {
        time: 0,
        kind,
        value,
    })
    .into();
    let mut out = Vec::new();
    write_events(&mut out, &events).expect("written");
    let text = String::from_utf8(out).expect("text");
    let said: Vec<_> = text
        .lines()
        .map(|line| line.split_once("Z ").expect("a time").1)
        .collect();
    assert_eq!(
        said,
        [
            "high water 1.50 m",
            "low water -0.25 m",
            "slack water",
            "maximum flood 1.00 m/s",
            "maximum ebb 0.75 m/s"
        ]
    );
}
