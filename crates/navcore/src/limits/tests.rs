#![allow(clippy::unwrap_used, clippy::expect_used)]

use engine_api::{Alert, Condition, Subject};

use super::*;

const DEPTH: &str = "environment.depth.belowKeel";

fn secs(seconds: u64) -> Monotonic {
    Monotonic::from_millis(seconds * 1000)
}

/// An alarm for under 3 m after 5 s, ended half a metre over it.
fn shallow() -> Limit {
    Limit {
        name: "shallow".to_owned(),
        path: DEPTH.to_owned(),
        bound: Bound::Below(3.0),
        priority: Priority::Alarm,
        delay: Duration::from_secs(5),
        margin: 0.5,
        magnitude: false,
    }
}

struct Watch {
    monitor: Monitor,
    alerts: Alerts,
}

impl Watch {
    fn new(limit: Limit) -> Self {
        let mut watch = Self {
            monitor: Monitor::default(),
            alerts: Alerts::default(),
        };
        watch.monitor.set(&[limit], &mut watch.alerts, secs(0));
        watch
    }

    fn at(&mut self, seconds: u64, value: Option<f64>) {
        let sample = value.map_or(Sample::Nothing, Sample::Fresh);
        self.monitor
            .step(|_| sample, &mut self.alerts, secs(seconds));
    }

    /// The same value every second.
    fn during(&mut self, from: u64, to: u64, value: Option<f64>) {
        for t in from..=to {
            self.at(t, value);
        }
    }

    fn of(&self, kind: &str) -> Option<Alert> {
        let list = self.alerts.cell().load();
        list.iter().find(|a| a.identity.kind == kind).cloned()
    }

    fn live(&self) -> Vec<(String, Condition)> {
        let list = self.alerts.cell().load();
        list.iter()
            .filter(|a| a.condition != Condition::Ended)
            .map(|a| (a.identity.kind.to_string(), a.condition))
            .collect()
    }
}

fn active(kind: &str) -> (String, Condition) {
    (kind.to_owned(), Condition::Active)
}

// Criterion 1.
#[test]
fn a_depth_under_the_limit_for_the_delay_is_one_alert_with_both_values() {
    let mut watch = Watch::new(shallow());
    watch.during(1, 5, Some(2.0));
    assert_eq!(watch.live(), []);
    watch.during(6, 20, Some(2.0));
    assert_eq!(watch.live(), [active(LIMIT)]);
    let alert = watch.of(LIMIT).unwrap();
    assert_eq!(alert.priority, Priority::Alarm);
    assert_eq!(alert.identity.subject, Subject::Instance("shallow".into()));
    assert_eq!(alert.identity.origin, ORIGIN);
    assert_eq!(
        alert.details.values,
        [("value".into(), 2.0), ("limit".into(), 3.0)]
    );
}

// Criterion 2.
#[test]
fn flapping_faster_than_the_delay_is_nothing() {
    let mut watch = Watch::new(shallow());
    for t in 1..60 {
        watch.at(t, Some(if t % 3 == 0 { 3.1 } else { 2.9 }));
    }
    assert_eq!(watch.live(), []);
}

#[test]
fn within_the_margin_a_live_alert_stays_and_past_it_ends_after_the_delay() {
    let mut watch = Watch::new(shallow());
    watch.during(1, 6, Some(2.0));
    for t in 7..40 {
        watch.at(t, Some(if t % 2 == 0 { 2.9 } else { 3.4 }));
    }
    assert_eq!(watch.live(), [active(LIMIT)]);
    watch.during(40, 44, Some(3.5));
    assert_eq!(watch.live(), [active(LIMIT)]);
    watch.at(45, Some(3.5));
    assert_eq!(watch.live(), []);
}

// Criterion 3.
#[test]
fn a_stale_value_leaves_the_alert_unknown_and_the_watch_blind() {
    let mut watch = Watch::new(shallow());
    watch.during(1, 6, Some(2.0));
    watch.during(7, 35, None);
    assert_eq!(watch.live(), [(LIMIT.to_owned(), Condition::Unknown)]);
    watch.at(36, None);
    let blind = watch.of(BLIND).expect("told");
    assert_eq!(blind.priority, Priority::Warning);
    watch.at(37, Some(2.0));
    assert_eq!(watch.live(), [active(LIMIT)]);
}

// Criterion 4.
#[test]
fn a_path_that_never_gets_a_value_is_told_after_30_s() {
    let mut watch = Watch::new(Limit {
        priority: Priority::Caution,
        ..shallow()
    });
    watch.during(1, 29, None);
    assert_eq!(watch.live(), []);
    watch.at(30, None);
    assert_eq!(watch.of(BLIND).unwrap().priority, Priority::Caution);
}

// Criterion 5.
#[test]
fn values_that_come_and_go_all_past_the_limit_raise() {
    let mut watch = Watch::new(shallow());
    for t in 1..20 {
        watch.at(t, (t % 4 == 1).then_some(2.0));
    }
    assert!(watch.of(LIMIT).is_some());
}

#[test]
fn a_long_gap_starts_the_delay_again() {
    let mut watch = Watch::new(shallow());
    watch.during(1, 3, Some(2.0));
    watch.during(4, 40, None);
    watch.during(41, 45, Some(2.0));
    assert!(watch.of(LIMIT).is_none());
}

// Criterion 6.
#[test]
fn a_limit_removed_ends_and_one_changed_is_assessed_at_once() {
    let mut watch = Watch::new(shallow());
    watch.during(1, 6, Some(2.0));
    let lower = Limit {
        bound: Bound::Below(1.5),
        ..shallow()
    };
    watch.monitor.set(&[lower], &mut watch.alerts, secs(7));
    watch.at(7, Some(2.0));
    assert_eq!(watch.live(), []);
    watch.monitor.set(&[shallow()], &mut watch.alerts, secs(8));
    watch.at(8, Some(2.0));
    assert_eq!(watch.live(), [active(LIMIT)]);
    watch.monitor.set(&[], &mut watch.alerts, secs(9));
    assert_eq!(watch.live(), []);
    watch.during(10, 60, None);
    assert_eq!(watch.live(), []);
}

#[test]
fn above_is_past_upwards() {
    let mut watch = Watch::new(Limit {
        bound: Bound::Above(10.0),
        delay: Duration::ZERO,
        ..shallow()
    });
    watch.at(1, Some(10.0));
    assert_eq!(watch.live(), []);
    watch.at(2, Some(10.1));
    assert_eq!(watch.live(), [active(LIMIT)]);
}

// Criterion 8.
#[test]
fn with_magnitude_an_error_to_either_side_raises() {
    for value in [-60.0, 60.0] {
        let mut watch = Watch::new(Limit {
            bound: Bound::Above(50.0),
            delay: Duration::ZERO,
            magnitude: true,
            ..shallow()
        });
        watch.at(1, Some(value));
        assert_eq!(watch.live(), [active(LIMIT)], "{value}");
    }
}

#[test]
fn a_path_with_no_number_is_named_once_and_is_blind() {
    let mut watch = Watch::new(shallow());
    let mut named = Vec::new();
    for t in 1..=30 {
        named.extend(
            watch
                .monitor
                .step(|_| Sample::NotANumber, &mut watch.alerts, secs(t)),
        );
    }
    assert_eq!(named, ["shallow"]);
    assert!(watch.of(BLIND).is_some());
}

#[test]
fn a_change_that_leaves_the_numbers_alone_ends_nothing() {
    let mut watch = Watch::new(shallow());
    watch.during(1, 6, Some(2.0));
    watch.at(7, Some(3.2));
    let quieter = Limit {
        priority: Priority::Warning,
        margin: 1.0,
        ..shallow()
    };
    watch.monitor.set(&[quieter], &mut watch.alerts, secs(8));
    watch.at(8, Some(3.2));
    assert_eq!(watch.live(), [active(LIMIT)]);
}

#[test]
fn time_with_no_value_does_not_count_towards_the_end() {
    let mut watch = Watch::new(shallow());
    watch.during(1, 6, Some(2.0));
    watch.at(7, Some(9.0));
    watch.during(8, 30, None);
    watch.at(31, Some(9.0));
    assert_eq!(watch.live(), [active(LIMIT)]);
}

#[test]
fn what_cannot_be_read_is_told_as_not_watched_until_it_can() {
    let mut watch = Watch::new(shallow());
    let broken = ["deep".to_owned()];
    watch
        .monitor
        .unreadable(&broken, true, &mut watch.alerts, secs(1));
    assert_eq!(watch.live(), [active(BLIND), active(BLIND)]);
    watch
        .monitor
        .unreadable(&[], false, &mut watch.alerts, secs(2));
    assert_eq!(watch.live(), []);
}

/// An alarm for a fall of more than 300 Pa in three hours, ended 50 Pa back.
fn falling() -> Limit {
    Limit {
        name: "falling".to_owned(),
        path: "environment.outside.pressure".to_owned(),
        bound: Bound::Falls {
            by: 300.0,
            over: Duration::from_secs(10_800),
        },
        priority: Priority::Warning,
        delay: Duration::from_secs(5),
        margin: 50.0,
        magnitude: false,
    }
}

/// Every ten seconds, the value that `value` gives for the time.
fn every_ten(watch: &mut Watch, from: u64, to: u64, value: impl Fn(u64) -> f64) {
    for t in (from..=to).step_by(10) {
        watch.at(t, Some(value(t)));
    }
}

// SPEC-0110, criterion 17.
#[test]
fn a_fall_within_the_time_is_an_alert_and_a_slower_one_is_none() {
    // 90 Pa an hour: 270 in any three hours.
    let mut watch = Watch::new(falling());
    every_ten(&mut watch, 10, 30_000, |t| 101_300.0 - 0.025 * t as f64);
    assert_eq!(watch.live(), []);

    // 120 Pa an hour: 300 after two and a half.
    let mut watch = Watch::new(falling());
    let value = |t: u64| 101_300.0 - t as f64 / 30.0;
    every_ten(&mut watch, 10, 8_900, value);
    assert_eq!(watch.live(), []);
    every_ten(&mut watch, 8_910, 9_200, value);
    assert_eq!(watch.live(), [active(LIMIT)]);
}

// SPEC-0110, criterion 17.
#[test]
fn a_fall_ends_when_it_is_no_longer_within_the_time() {
    let mut watch = Watch::new(falling());
    let value = |t: u64| if t < 100 { 101_300.0 } else { 100_900.0 };
    every_ten(&mut watch, 10, 200, value);
    assert_eq!(watch.live(), [active(LIMIT)]);
    // Back only 30 of the 50 of the margin.
    every_ten(&mut watch, 210, 1_000, |_| 101_030.0);
    assert_eq!(watch.live(), [active(LIMIT)]);
    // The high is now more than three hours old.
    every_ten(&mut watch, 1_010, 11_000, |_| 101_030.0);
    assert_eq!(watch.live(), []);
}

// SPEC-0110, criterion 17.
#[test]
fn a_rise_is_counted_from_the_low() {
    let mut watch = Watch::new(Limit {
        bound: Bound::Rises {
            by: 300.0,
            over: Duration::from_secs(3_600),
        },
        ..falling()
    });
    every_ten(&mut watch, 10, 100, |_| 100_000.0);
    every_ten(&mut watch, 110, 200, |_| 100_200.0);
    assert_eq!(watch.live(), []);
    every_ten(&mut watch, 210, 300, |_| 100_301.0);
    assert_eq!(watch.live(), [active(LIMIT)]);
}

/// An alarm for a direction outside 350 to 20 degrees, ended 5 degrees inside.
fn north() -> Limit {
    Limit {
        name: "wind".to_owned(),
        path: "environment.wind.directionTrue".to_owned(),
        bound: Bound::Outside {
            from: 350f64.to_radians(),
            to: 20f64.to_radians(),
        },
        margin: 5f64.to_radians(),
        ..shallow()
    }
}

// SPEC-0110, criterion 18.
#[test]
fn a_direction_across_north() {
    let degrees = |d: f64| Some(d.to_radians());
    let mut watch = Watch::new(north());
    for (t, inside) in [(1, 351.0), (10, 0.0), (20, 19.0), (30, -9.0), (40, 370.0)] {
        watch.during(t, t + 8, degrees(inside));
        assert_eq!(watch.live(), [], "{inside}");
    }
    for (n, outside) in [349.0, 21.0, 180.0, -11.0].into_iter().enumerate() {
        let mut watch = Watch::new(north());
        watch.during(1, 8, degrees(outside));
        assert_eq!(watch.live(), [active(LIMIT)], "{n}: {outside}");
        // Inside, but not by the margin.
        watch.during(9, 20, degrees(353.0));
        watch.during(21, 30, degrees(18.0));
        assert_eq!(watch.live(), [active(LIMIT)]);
        watch.during(31, 40, degrees(5.0));
        assert_eq!(watch.live(), []);
    }
}

// SPEC-0110, criteria 6 and 17: a longer or shorter time keeps what was seen.
#[test]
fn a_changed_time_does_not_end_a_live_fall() {
    let mut watch = Watch::new(falling());
    let value = |t: u64| if t < 100 { 101_300.0 } else { 100_800.0 };
    every_ten(&mut watch, 10, 200, value);
    assert_eq!(watch.live(), [active(LIMIT)]);
    for over in [21_600, 3_600] {
        let changed = Limit {
            bound: Bound::Falls {
                by: 300.0,
                over: Duration::from_secs(over),
            },
            ..falling()
        };
        watch.monitor.set(&[changed], &mut watch.alerts, secs(200));
        watch.at(200, Some(100_800.0));
        assert_eq!(watch.live(), [active(LIMIT)], "{over}");
    }
}

// SPEC-0110, criterion 17: a high is kept for all of the time, not less.
#[test]
fn a_high_late_in_its_part_is_not_forgotten_early() {
    // Parts of 120 s: the high comes 110 s after the first value.
    let mut watch = Watch::new(Limit {
        bound: Bound::Falls {
            by: 300.0,
            over: Duration::from_secs(21_600),
        },
        ..falling()
    });
    let high = |t: u64| if t == 110 { 101_300.0 } else { 101_000.0 };
    every_ten(&mut watch, 0, 21_600, high);
    assert_eq!(watch.live(), []);
    every_ten(&mut watch, 21_610, 21_700, |_| 100_900.0);
    assert_eq!(watch.live(), [active(LIMIT)]);
}

// SPEC-0110, criteria 2 and 3: the limit itself is not past it.
#[test]
fn a_value_at_the_limit_is_not_past_it() {
    let mut watch = Watch::new(shallow());
    watch.during(1, 20, Some(3.0));
    assert_eq!(watch.live(), []);
}

// SPEC-0110, criterion 3: the margin of a limit from above ends it under the limit.
#[test]
fn above_ends_only_past_the_margin() {
    let mut watch = Watch::new(Limit {
        bound: Bound::Above(10.0),
        ..shallow()
    });
    watch.during(1, 8, Some(11.0));
    watch.during(9, 30, Some(9.6));
    assert_eq!(watch.live(), [active(LIMIT)]);
    watch.during(31, 40, Some(9.5));
    assert_eq!(watch.live(), []);
}

// SPEC-0110, criterion 17: back by more than the margin ends it.
#[test]
fn a_fall_ends_past_its_margin() {
    let mut watch = Watch::new(falling());
    let value = |t: u64| if t < 100 { 101_300.0 } else { 100_900.0 };
    every_ten(&mut watch, 10, 200, value);
    // 60 back of the 400 that fell.
    every_ten(&mut watch, 210, 300, |_| 101_060.0);
    assert_eq!(watch.live(), []);
}

// SPEC-0110, criterion 17: one value for each part of the time, kept for all of it.
#[test]
fn what_was_seen_is_kept_by_parts_of_the_time() {
    // Parts of 2 s.
    let over = Duration::from_secs(360);
    let mut watched = Watched::new(shallow(), secs(0));
    assert_eq!(watched.moved(10.0, over, true, secs(0)), 0.0);
    assert_eq!(watched.moved(12.0, over, true, secs(1)), 0.0);
    assert_eq!(watched.recent.len(), 1);
    assert_eq!(watched.moved(11.0, over, true, secs(2)), 1.0);
    assert_eq!(watched.recent.len(), 2);
    assert_eq!(watched.moved(4.0, over, true, secs(362)), 8.0);
    assert_eq!(watched.moved(4.0, over, true, secs(363)), 7.0);
}

fn repeats(watch: &Watch) -> engine_api::Repeats {
    watch.of(LIMIT).unwrap().details.repeats.expect("counted")
}

fn acknowledge(watch: &mut Watch, at: u64) {
    let id = watch.of(LIMIT).unwrap().id;
    watch.alerts.acknowledge(id, "crew", secs(at)).unwrap();
}

// SPEC-0110, criterion 21.
#[test]
fn hovering_counts_once_and_going_back_and_past_again_counts_twice() {
    let mut watch = Watch::new(shallow());
    watch.during(1, 6, Some(2.8));
    for t in 7..60 {
        watch.at(t, Some(if t % 14 < 7 { 2.9 } else { 3.2 }));
    }
    assert_eq!(repeats(&watch).times, 1);
    let first = watch.of(LIMIT).unwrap().id;
    acknowledge(&mut watch, 60);
    // Deeper water, and then the shoal again.
    watch.during(61, 70, Some(6.0));
    assert!(watch.of(LIMIT).is_none());
    watch.during(100, 106, Some(2.5));
    let alert = watch.of(LIMIT).unwrap();
    assert_eq!(alert.id, first);
    assert_eq!(alert.acknowledged, None);
    let repeats = repeats(&watch);
    assert_eq!(
        (repeats.times, repeats.last, repeats.worst),
        (2, secs(100), 2.5)
    );
}

// SPEC-0110, criterion 21: one that was not acknowledged stays listed, and returns.
#[test]
fn an_unacknowledged_alert_that_returns_counts_however_late() {
    let mut watch = Watch::new(shallow());
    watch.during(1, 6, Some(2.0));
    watch.during(7, 13, Some(6.0));
    let first = watch.of(LIMIT).unwrap().id;
    watch.during(8000, 8006, Some(2.8));
    assert_eq!(watch.of(LIMIT).unwrap().id, first);
    let repeats = repeats(&watch);
    assert_eq!((repeats.times, repeats.worst), (2, 2.0));
}

// SPEC-0110, criterion 22.
#[test]
fn after_an_hour_it_is_a_new_alert() {
    let mut watch = Watch::new(shallow());
    watch.during(1, 6, Some(2.0));
    let first = watch.of(LIMIT).unwrap().id;
    acknowledge(&mut watch, 7);
    watch.during(8, 14, Some(6.0));
    watch.during(3620, 3626, Some(2.0));
    assert_ne!(watch.of(LIMIT).unwrap().id, first);
    assert_eq!(repeats(&watch).times, 1);
}

// SPEC-0110, criterion 23.
#[test]
fn an_acknowledged_alert_sounds_again_only_when_worse_by_more_than_the_margin() {
    let mut watch = Watch::new(shallow());
    watch.during(1, 6, Some(2.8));
    acknowledge(&mut watch, 7);
    watch.during(8, 20, Some(2.8));
    watch.during(21, 30, Some(2.3));
    assert!(watch.of(LIMIT).unwrap().acknowledged.is_some());
    watch.alerts.drain_transitions();
    watch.at(31, Some(2.2));
    let alert = watch.of(LIMIT).unwrap();
    assert_eq!(alert.acknowledged, None);
    assert_eq!(alert.details.repeats.unwrap().times, 1);
    let worsened = watch
        .alerts
        .drain_transitions()
        .iter()
        .filter(|t| t.change == engine_api::Change::Worsened)
        .count();
    assert_eq!(worsened, 1);
    // What is taken now is the new measure.
    acknowledge(&mut watch, 32);
    watch.during(33, 40, Some(1.9));
    assert!(watch.of(LIMIT).unwrap().acknowledged.is_some());
}

// SPEC-0110, criterion 24.
#[test]
fn a_restart_keeps_the_count_and_what_was_acknowledged() {
    let mut watch = Watch::new(shallow());
    watch.during(1, 6, Some(2.0));
    watch.during(7, 13, Some(6.0));
    watch.during(14, 20, Some(2.8));
    acknowledge(&mut watch, 21);
    watch.at(22, Some(2.8));
    let saved = watch.alerts.cell().load().to_vec();
    let last_id = watch.alerts.last_id();
    let mut after = Watch {
        monitor: Monitor::default(),
        alerts: Alerts::default(),
    };
    after.alerts.restore(saved, last_id, secs(100));
    after
        .monitor
        .set(&[shallow()], &mut after.alerts, secs(100));
    after.at(101, Some(2.8));
    let repeats = repeats(&after);
    assert_eq!((repeats.times, repeats.worst), (2, 2.0));
    assert!(after.of(LIMIT).unwrap().acknowledged.is_some());
    after.at(102, Some(2.2));
    assert_eq!(after.of(LIMIT).unwrap().acknowledged, None);
}

// SPEC-0110, criterion 23: taken while the value hovers back over the limit.
#[test]
fn taken_within_the_margin_it_stays_quiet_at_the_limit() {
    let mut watch = Watch::new(shallow());
    watch.during(1, 6, Some(2.8));
    watch.during(7, 10, Some(3.4));
    acknowledge(&mut watch, 11);
    watch.during(12, 14, Some(3.4));
    watch.during(15, 20, Some(2.9));
    assert!(watch.of(LIMIT).unwrap().acknowledged.is_some());
}

// SPEC-0110, criterion 23: what was taken is the last value told, not the first one after it.
#[test]
fn taken_while_the_value_is_gone_it_is_measured_from_the_last_one_told() {
    let mut watch = Watch::new(shallow());
    watch.during(1, 6, Some(2.8));
    watch.during(7, 40, None);
    acknowledge(&mut watch, 41);
    watch.at(42, Some(1.0));
    assert_eq!(watch.of(LIMIT).unwrap().acknowledged, None);
}

// SPEC-0110, criterion 24: the worst fall is still the worst after a restart.
#[test]
fn a_restart_keeps_the_worst_of_a_rate() {
    let limit = Limit {
        bound: Bound::Falls {
            by: 1.0,
            over: Duration::from_secs(60),
        },
        ..shallow()
    };
    let mut watch = Watch::new(limit.clone());
    watch.at(1, Some(10.0));
    watch.during(2, 8, Some(4.0));
    let mut after = Watch {
        monitor: Monitor::default(),
        alerts: Alerts::default(),
    };
    let saved = watch.alerts.cell().load().to_vec();
    after
        .alerts
        .restore(saved, watch.alerts.last_id(), secs(100));
    after.monitor.set(&[limit], &mut after.alerts, secs(100));
    after.at(101, Some(9.0));
    after.during(162, 163, Some(9.0));
    after.during(164, 170, Some(7.0));
    assert_eq!(repeats(&after).worst, 4.0);
}

fn worst_excess(watch: &Watch) -> f64 {
    repeats(watch).worst_excess
}

fn told(watch: &Watch) -> f64 {
    watch.of(LIMIT).unwrap().details.values[0].1
}

fn taken(watch: &Watch) -> bool {
    watch.of(LIMIT).unwrap().acknowledged.is_some()
}

// SPEC-0110, criterion 23: how far past is counted the same way for every kind of limit.
#[test]
fn each_kind_of_limit_is_worse_the_further_past_it_is() {
    let over = Duration::from_secs(600);
    // The bound, where it starts, what raises it, what is no worse, and what is.
    for (bound, start, past, near, worse, excess) in [
        (Bound::Above(3.0), 0.0, 3.25, 3.5, 4.0, 1.0),
        (Bound::Falls { by: 1.0, over }, 10.0, 8.75, 8.5, 8.0, 1.0),
        (Bound::Rises { by: 1.0, over }, 10.0, 11.25, 11.5, 12.0, 1.0),
        // An arc from 1 to 3: past its end, and past its start.
        (
            Bound::Outside { from: 1.0, to: 3.0 },
            2.0,
            3.25,
            3.5,
            4.0,
            1.0,
        ),
        (
            Bound::Outside { from: 3.0, to: 5.0 },
            4.0,
            2.75,
            2.5,
            2.0,
            1.0,
        ),
    ] {
        let mut watch = Watch::new(Limit {
            bound,
            delay: Duration::ZERO,
            ..shallow()
        });
        watch.at(1, Some(start));
        watch.during(2, 4, Some(past));
        acknowledge(&mut watch, 5);
        watch.during(6, 8, Some(past));
        watch.during(9, 11, Some(near));
        assert!(taken(&watch), "{bound:?}");
        watch.at(12, Some(worse));
        assert!(!taken(&watch), "{bound:?}");
        assert_eq!(worst_excess(&watch), excess, "{bound:?}");
    }
}

// SPEC-0110, criterion 21: back inside an arc, though not yet by the margin, is nothing worse.
#[test]
fn inside_the_arc_within_the_margin_is_not_past() {
    let mut watch = Watch::new(Limit {
        bound: Bound::Outside { from: 1.0, to: 3.0 },
        delay: Duration::ZERO,
        ..shallow()
    });
    watch.at(1, Some(3.125));
    watch.at(3, Some(2.75));
    watch.at(5, Some(1.25));
    assert_eq!(worst_excess(&watch), 0.125);
    assert_eq!(repeats(&watch).worst, 3.125);
}

// SPEC-0110, criterion 23: more than the margin, not as much.
#[test]
fn worse_by_just_the_margin_stays_quiet() {
    let mut watch = Watch::new(shallow());
    watch.during(1, 6, Some(2.75));
    acknowledge(&mut watch, 7);
    watch.during(8, 10, Some(2.75));
    watch.at(11, Some(2.25));
    assert!(taken(&watch));
}

// SPEC-0110, criterion 21: the worst is the first that got that far.
#[test]
fn as_far_past_the_other_way_is_not_worse() {
    let mut watch = Watch::new(Limit {
        bound: Bound::Above(2.0),
        magnitude: true,
        delay: Duration::ZERO,
        ..shallow()
    });
    watch.at(1, Some(3.0));
    watch.at(3, Some(-3.0));
    assert_eq!(repeats(&watch).worst, 3.0);
}

// SPEC-0110, criterion 1: the values are told at most once a second.
#[test]
fn the_values_of_a_live_alert_are_told_once_a_second() {
    let mut watch = Watch::new(Limit {
        delay: Duration::ZERO,
        ..shallow()
    });
    let step = |watch: &mut Watch, millis, value| {
        watch.monitor.step(
            |_| Sample::Fresh(value),
            &mut watch.alerts,
            Monotonic::from_millis(millis),
        );
        told(watch)
    };
    assert_eq!(step(&mut watch, 1000, 2.0), 2.0);
    assert_eq!(step(&mut watch, 1500, 1.9), 2.0);
    assert_eq!(step(&mut watch, 2000, 1.8), 1.8);
}

// SPEC-0110, criterion 24: taken just before a restart, it is measured from what was saved.
#[test]
fn taken_just_before_a_restart_it_is_measured_from_the_saved_value() {
    let limit = Limit {
        bound: Bound::Falls {
            by: 1.0,
            over: Duration::from_secs(60),
        },
        delay: Duration::ZERO,
        ..shallow()
    };
    let mut watch = Watch::new(limit.clone());
    watch.at(1, Some(10.0));
    watch.during(2, 4, Some(6.0));
    acknowledge(&mut watch, 5);
    let saved = watch.alerts.cell().load().to_vec();
    let mut after = Watch {
        monitor: Monitor::default(),
        alerts: Alerts::default(),
    };
    after
        .alerts
        .restore(saved, watch.alerts.last_id(), secs(100));
    after.monitor.set(&[limit], &mut after.alerts, secs(100));
    after.at(101, Some(10.0));
    // A fall of 3.5 is 2.5 past, which is less than the 3 that was taken.
    after.during(102, 104, Some(6.5));
    assert!(taken(&after));
}
