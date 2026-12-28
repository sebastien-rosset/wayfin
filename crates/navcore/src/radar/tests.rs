//! SPEC-0182, criteria 4 to 9 and 11.
#![allow(clippy::unwrap_used)]

use engine_api::{Position, RadarTrack};

use super::*;

const TTM: &str = "nmea0183:gps1:RATTM";

fn secs(seconds: u64) -> Monotonic {
    Monotonic::from_millis(seconds * 1000)
}

fn track(number: u16, distance: f64, status: Option<RadarStatus>) -> RadarReport {
    RadarReport::Track {
        number,
        name: None,
        status,
        track: RadarTrack {
            distance: Some(distance),
            ..RadarTrack::default()
        },
    }
}

fn located(number: u16) -> RadarReport {
    RadarReport::Position {
        number,
        name: None,
        status: None,
        position: Some(Position::from_degrees(36.0, -2.0).unwrap()),
    }
}

fn take(radar: &mut Radar, source: &str, report: RadarReport, at: u64) {
    radar.take(&SourceId::new(source), report, secs(at));
}

fn list(radar: &mut Radar, at: u64) -> Vec<RadarTarget> {
    radar.tick(secs(at));
    radar.cell().load().as_ref().clone()
}

#[test]
fn a_position_is_kept_thirty_seconds_among_newer_tracks() {
    let mut radar = Radar::default();
    take(&mut radar, TTM, located(1), 1);
    take(&mut radar, TTM, track(1, 100.0, None), 2);
    let targets = list(&mut radar, 3);
    assert!(targets[0].position.is_some());
    assert_eq!(targets[0].track.unwrap().value.distance, Some(100.0));
    take(&mut radar, TTM, track(1, 90.0, None), 31);
    assert!(list(&mut radar, 31)[0].position.is_some());
    // Nothing new: the position's age alone changes the list.
    assert!(list(&mut radar, 33)[0].position.is_none());
}

#[test]
fn an_old_track_is_dropped_among_newer_positions() {
    let mut radar = Radar::default();
    take(&mut radar, TTM, track(1, 100.0, None), 1);
    take(&mut radar, TTM, located(1), 31);
    assert!(list(&mut radar, 31)[0].track.is_some());
    assert!(list(&mut radar, 33)[0].track.is_none());
}

#[test]
fn a_name_alone_is_published() {
    let mut radar = Radar::default();
    take(&mut radar, TTM, track(1, 1.0, None), 1);
    assert_eq!(list(&mut radar, 1)[0].name, None);
    let names = RadarReport::Names(vec![(1, "XXX".to_owned())]);
    take(&mut radar, TTM, names, 2);
    assert_eq!(list(&mut radar, 3)[0].name.as_deref(), Some("XXX"));
}

// Criterion 9: the talker tells two radars of one connection apart.
#[test]
fn two_radars_on_one_connection_are_told_apart_by_talker() {
    let mut radar = Radar::default();
    take(&mut radar, TTM, track(1, 1.0, None), 1);
    take(&mut radar, "nmea0183:gps1:RATLL", located(1), 1);
    take(&mut radar, "nmea0183:gps1:RBTTM", track(1, 2.0, None), 1);
    let targets = list(&mut radar, 1);
    assert_eq!(targets.len(), 2, "{targets:?}");
    assert!(targets[0].track.is_some() && targets[0].position.is_some());
}

#[test]
fn a_connection_that_is_lost_takes_its_targets_at_once() {
    let mut radar = Radar::default();
    take(&mut radar, TTM, track(1, 1.0, None), 1);
    take(&mut radar, "nmea0183:gps2:RATTM", track(2, 2.0, None), 1);
    assert_eq!(list(&mut radar, 1).len(), 2);
    radar.lost(&["nmea0183:gps1:".to_owned()]);
    let targets = list(&mut radar, 1);
    assert_eq!(targets.len(), 1);
    assert_eq!(targets[0].number, 2);
}

#[test]
fn names_go_to_held_targets_and_make_none() {
    let mut radar = Radar::default();
    take(&mut radar, TTM, track(1, 1.0, None), 1);
    let names = RadarReport::Names(vec![(1, "XXX".to_owned()), (2, "YYY".to_owned())]);
    take(&mut radar, TTM, names, 1);
    let targets = list(&mut radar, 1);
    assert_eq!(targets.len(), 1);
    assert_eq!(targets[0].name.as_deref(), Some("XXX"));
}

#[test]
fn a_lost_target_is_gone() {
    let mut radar = Radar::default();
    take(
        &mut radar,
        TTM,
        track(1, 1.0, Some(RadarStatus::Tracking)),
        1,
    );
    assert_eq!(list(&mut radar, 1).len(), 1);
    take(&mut radar, TTM, track(1, 1.0, Some(RadarStatus::Lost)), 2);
    assert!(list(&mut radar, 2).is_empty());
}

#[test]
fn silence_makes_a_target_stale_and_then_gone() {
    let mut radar = Radar::default();
    take(&mut radar, TTM, track(1, 1.0, None), 1);
    let target = list(&mut radar, 31)[0].clone();
    assert!(!target.is_stale(secs(31)));
    assert!(target.is_stale(secs(32)));
    assert!(target.track.is_some());
    assert!(list(&mut radar, 91)[0].track.is_some());
    assert!(list(&mut radar, 92).is_empty());
}

#[test]
fn two_radars_with_one_number_have_two_targets() {
    let mut radar = Radar::default();
    take(&mut radar, TTM, track(1, 1.0, None), 1);
    take(&mut radar, "nmea0183:gps2:RATTM", track(1, 2.0, None), 1);
    assert_eq!(list(&mut radar, 1).len(), 2);
}

#[test]
fn a_full_list_drops_the_one_heard_longest_ago() {
    let mut radar = Radar::default();
    take(&mut radar, TTM, track(5000, 1.0, None), 1);
    for number in 0..1000 {
        take(&mut radar, TTM, track(number, 1.0, None), 2);
    }
    let targets = list(&mut radar, 2);
    assert_eq!(targets.len(), MAX_TARGETS);
    assert!(targets.iter().all(|t| t.number != 5000));
}

#[test]
fn a_ninth_radar_takes_the_place_of_the_quietest() {
    let mut radar = Radar::default();
    for n in 0..9 {
        let source = format!("nmea0183:r{n}:RATTM");
        take(&mut radar, &source, track(1, 1.0, None), n + 1);
    }
    let targets = list(&mut radar, 10);
    assert_eq!(targets.len(), MAX_SENDERS);
    assert!(
        targets
            .iter()
            .all(|t| t.source.as_str() != "nmea0183:r0:RA")
    );
}
