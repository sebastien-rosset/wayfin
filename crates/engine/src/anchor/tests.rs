//! Tests for SPEC-0106, criteria 7 to 12: the document, and the watch fed by the pipeline.

#![allow(clippy::expect_used)]

use std::time::Duration;

use engine_api::{Alert, Condition, Monotonic};
use ingest::nmea0183::checksum;
use transport::Event;

use super::*;
use crate::inputs::Pipeline;

fn saved() -> Saved {
    Saved {
        watch: Watch {
            anchor: Position::from_degrees(48.1173, 11.5166667).expect("a position"),
            radius: 40.0,
            sector: None,
        },
        by: "cli".to_owned(),
    }
}

fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("anchor-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).expect("a folder");
    folder
}

// Criterion 9, the document.
#[test]
fn what_is_saved_is_read_back_by_another() {
    let data = folder("saved");
    let mut document = Document::new(data.clone());
    assert_eq!(document.look(), Update::default());
    assert!(!document.is_there());
    document.save(Some(saved())).expect("saved");
    assert!(document.is_there());
    // Its own writing counts at once.
    assert_eq!(document.look().saved, Some(saved()));
    assert_eq!(Document::new(data.clone()).look().saved, Some(saved()));
    document.save(None).expect("removed");
    assert_eq!(document.look().saved, None);
    assert!(!data.join(FILE).exists());
    document.save(None).expect("nothing to remove");
}

#[test]
fn a_name_cannot_break_the_document() {
    let mut odd = saved();
    odd.by = "a \"deck\"\\\n".to_owned() + &"x".repeat(100);
    let read = read(&written(&odd)).expect("read");
    assert_eq!(read.by.len(), 64);
    assert!(read.by.starts_with("a deck"));
}

// Criterion 10.
#[test]
fn a_document_that_cannot_be_read_is_said_once_and_the_watch_stays() {
    let data = folder("wrong");
    std::fs::write(data.join(FILE), written(&saved())).expect("written");
    let mut document = Document::new(data.clone());
    assert_eq!(document.look().saved, Some(saved()));
    std::fs::write(data.join(FILE), "schema = 1\nradius = 5\n").expect("written");
    // Not until two readings show it the same.
    assert!(!document.look().unreadable);
    let update = document.look();
    assert!(update.unreadable);
    assert_eq!(update.saved, Some(saved()));
    assert!(
        update
            .problem
            .expect("a problem")
            .starts_with("anchor.toml: ")
    );
    let again = document.look();
    assert!(again.unreadable);
    assert_eq!(again.problem, None);
}

#[test]
fn a_radius_or_position_out_of_range_is_not_read() {
    for text in [
        "schema = 1\nlatitude = 48\nlongitude = 4\nradius = 9\n",
        "schema = 1\nlatitude = 48\nlongitude = 4\nradius = 501\n",
        "schema = 1\nlatitude = 91\nlongitude = 4\nradius = 40\n",
        "schema = 1\nlatitude = 48\nradius = 40\n",
    ] {
        assert!(read(text).is_err(), "{text}");
    }
}

/// A position report this many metres north of the anchor.
fn line(pipeline: &mut Pipeline, seconds: u64, north: f64) {
    let minutes = 7.038 + north / 1852.0;
    let body = format!("GPRMC,123519,A,48{minutes:06.3},N,01131.000,E,000.0,000.0,230394,,");
    let bytes = format!("${body}*{:02X}", checksum(&body)).into_bytes();
    pipeline.handle(&Event::Line {
        connection: 0,
        at: Duration::from_secs(seconds),
        sender: None,
        bytes,
    });
}

fn alerts(pipeline: &Pipeline) -> Vec<Alert> {
    pipeline.alerts().load().to_vec()
}

fn watching() -> Pipeline {
    let mut pipeline = Pipeline::new(&["gps".to_owned()]);
    pipeline.watch(Some(saved().watch), Monotonic::ZERO);
    pipeline
}

/// One report and one tick a second, the distance north as `north` says.
fn replay(
    pipeline: &mut Pipeline,
    seconds: std::ops::RangeInclusive<u64>,
    north: impl Fn(u64) -> Option<f64>,
) {
    for t in seconds {
        if let Some(metres) = north(t) {
            line(pipeline, t, metres);
        }
        pipeline.tick(Monotonic::from_secs(t));
    }
}

// Criterion 12: a drag.
#[test]
fn a_replayed_drag_raises_one_drag_alarm() {
    let mut pipeline = watching();
    replay(&mut pipeline, 1..=200, |t| Some(t as f64 * 0.5));
    let all = alerts(&pipeline);
    assert_eq!(all.len(), 1, "{all:?}");
    assert_eq!(all[0].identity.kind, "anchor.drag");
    assert_eq!(all[0].condition, Condition::Active);
    assert!(pipeline.anchor_distance().is_some_and(|d| d > 90.0));
}

// Criterion 12: swinging with the tide, from one side of the anchor to the other.
#[test]
fn a_replayed_swing_raises_nothing() {
    let mut pipeline = watching();
    replay(&mut pipeline, 1..=600, |t| {
        Some(35.0 * (t as f64 / 100.0).cos())
    });
    assert_eq!(alerts(&pipeline), []);
}

// Criterion 12: the GNSS is lost and comes back.
#[test]
fn a_replayed_loss_of_the_gnss_blinds_the_watch() {
    let mut pipeline = watching();
    replay(&mut pipeline, 1..=20, |_| Some(10.0));
    replay(&mut pipeline, 21..=80, |_| None);
    let blind = |p: &Pipeline| {
        alerts(p)
            .into_iter()
            .find(|a| a.identity.kind == "anchor.blind")
    };
    assert_eq!(
        blind(&pipeline).expect("blind").condition,
        Condition::Active
    );
    assert_eq!(pipeline.anchor_distance(), None);
    replay(&mut pipeline, 81..=82, |_| Some(10.0));
    assert_eq!(blind(&pipeline).expect("kept").condition, Condition::Ended);
}

#[test]
fn a_data_directory_that_is_gone_changes_nothing() {
    let data = folder("gone");
    let mut document = Document::new(data.clone());
    document.save(Some(saved())).expect("saved");
    std::fs::remove_dir_all(&data).expect("removed");
    let kept = document.look();
    assert_eq!(kept.saved, Some(saved()));
    assert_eq!(document.look(), kept);
    let mut none = Document::new(data);
    assert_eq!(none.look(), Update::default());
    assert_eq!(none.look(), Update::default());
}

#[test]
fn an_empty_name_is_written_as_unknown() {
    let mut nameless = saved();
    nameless.by = "\"".to_owned();
    assert_eq!(read(&written(&nameless)).expect("read").by, "unknown");
}

// Criterion 8.
#[test]
fn a_watch_that_cannot_be_saved_leaves_the_one_that_is_on() {
    let data = folder("unsaved");
    let mut document = Document::new(data.clone());
    document.save(Some(saved())).expect("saved");
    std::fs::create_dir(data.join(format!("{FILE}.part"))).expect("in the way");
    let mut wider = saved();
    wider.watch.radius = 100.0;
    assert!(document.save(Some(wider)).is_err());
    assert_eq!(document.saved(), Some(&saved()));
    assert_eq!(document.look().saved, Some(saved()));
}

fn feed(pipeline: &mut Pipeline, seconds: u64, body: &str) {
    let bytes = format!("${body}*{:02X}", checksum(body)).into_bytes();
    pipeline.handle(&Event::Line {
        connection: 0,
        at: Duration::from_secs(seconds),
        sender: None,
        bytes,
    });
    pipeline.tick(Monotonic::from_secs(seconds));
}

// Criterion 4: data that is not valid is no position.
#[test]
fn a_position_without_valid_data_is_none() {
    let mut pipeline = watching();
    let void = "GPRMC,123519,V,4807.038,N,01131.000,E,000.0,000.0,230394,,";
    for t in 1..=40 {
        feed(&mut pipeline, t, void);
    }
    assert_eq!(pipeline.fresh_position(Monotonic::from_secs(40)), None);
    assert!(
        alerts(&pipeline)
            .iter()
            .any(|a| a.identity.kind == "anchor.blind")
    );
}

// Criterion 7: a magnetic heading and the variation make a true one.
#[test]
fn a_magnetic_heading_with_variation_is_a_true_heading() {
    let mut pipeline = Pipeline::new(&["gps".to_owned()]);
    let now = Monotonic::from_secs(1);
    assert_eq!(pipeline.fresh_heading(now), None);
    feed(&mut pipeline, 1, "HCHDG,90.0,,,5.0,E");
    let heading = pipeline.fresh_heading(now).expect("a heading");
    assert!((heading.degrees() - 95.0).abs() < 0.01, "{heading:?}");
    assert_eq!(pipeline.fresh_heading(Monotonic::from_secs(60)), None);
}
