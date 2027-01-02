//! Tests for SPEC-0114, criteria 1 to 8 and 10.

use engine_api::{Alert, AlertId, Change, Condition, Monotonic, Priority, Subject};
use geodesy::Position;

use super::*;
use crate::alerts::{Alerts, MAX_ALERTS};

fn secs(seconds: u64) -> Monotonic {
    Monotonic::from_secs(seconds)
}

fn place(latitude: f64) -> Position {
    Position::from_degrees(latitude, -4.0).expect("a position")
}

fn sighting(mmsi: u32, state: Option<BeaconState>, at: u64) -> Sighting {
    Sighting {
        mmsi,
        beacon: DistressBeacon::of(mmsi).expect("a beacon"),
        state,
        position: Some(place(48.0)),
        heard: secs(at),
    }
}

const SART: u32 = 970_000_001;

#[derive(Default)]
struct Watch {
    beacons: Beacons,
    alerts: Alerts,
}

impl Watch {
    fn hear(&mut self, mmsi: u32, state: Option<BeaconState>, at: u64) {
        self.beacons
            .sighted(sighting(mmsi, state, at), &mut self.alerts, secs(at));
    }

    fn says(&mut self, says: MobSays, at: u64) {
        let report = MobReport {
            emitter: Some(7),
            says,
            position: Some(place(48.5)),
        };
        self.beacons.notified(report, &mut self.alerts, secs(at));
    }

    fn end(&mut self, id: AlertId, at: u64) -> Result<(), NotEnded> {
        self.beacons.end(id, "crew", &mut self.alerts, secs(at))
    }

    fn list(&self) -> Vec<Alert> {
        self.alerts.cell().load().to_vec()
    }

    fn one(&self) -> Alert {
        let list = self.list();
        assert_eq!(list.len(), 1, "{list:?}");
        list.into_iter().next().expect("one")
    }
}

// Criterion 1.
#[test]
fn an_active_beacon_of_each_range_is_one_emergency_that_follows_it() {
    for (mmsi, kind) in [
        (SART, "ais.sart"),
        (972_000_002, "mob"),
        (974_000_003, "ais.epirb"),
    ] {
        let mut watch = Watch::default();
        watch.hear(mmsi, Some(BeaconState::Active), 1);
        let first = watch.one();
        assert_eq!(first.identity.kind, kind);
        assert_eq!(first.identity.subject, Subject::Target(mmsi));
        assert_eq!(first.priority, Priority::Emergency);
        assert_eq!(first.details.values, [("mmsi".into(), f64::from(mmsi))]);
        let moved = Sighting {
            position: Some(place(48.1)),
            ..sighting(mmsi, None, 2)
        };
        watch.beacons.sighted(moved, &mut watch.alerts, secs(2));
        assert_eq!(watch.one().details.position, Some(place(48.1)));
        // A hearing with no position keeps the last one.
        let lost = Sighting {
            position: None,
            ..sighting(mmsi, None, 3)
        };
        watch.beacons.sighted(lost, &mut watch.alerts, secs(3));
        assert_eq!(watch.one().details.position, Some(place(48.1)));
        assert_eq!(watch.one().id, first.id);
    }
}

// Criteria 2 and 3.
#[test]
fn a_test_raises_nothing_and_off_or_cancelled_end_the_condition() {
    let mut watch = Watch::default();
    watch.hear(SART, Some(BeaconState::Test), 1);
    assert_eq!(watch.list(), []);
    for over in [BeaconState::Off, BeaconState::Cancelled, BeaconState::Test] {
        let mut watch = Watch::default();
        watch.hear(SART, Some(BeaconState::Unknown), 1);
        assert_eq!(watch.one().condition, Condition::Active);
        watch.hear(SART, Some(over), 2);
        assert_eq!(watch.one().condition, Condition::Ended, "{over:?}");
    }
}

// Criterion 4.
#[test]
fn ten_minutes_of_silence_leave_it_unknown_and_listed() {
    let mut watch = Watch::default();
    watch.hear(SART, None, 1);
    let id = watch.one().id;
    watch.alerts.acknowledge(id, "crew", secs(1)).expect("done");
    watch.beacons.tick(&mut watch.alerts, secs(600));
    assert_eq!(watch.one().condition, Condition::Active);
    watch.beacons.tick(&mut watch.alerts, secs(601));
    assert_eq!(watch.one().condition, Condition::Unknown);
    // What the store still holds of it is not news.
    watch
        .beacons
        .sighted(sighting(SART, None, 1), &mut watch.alerts, secs(700));
    assert_eq!(watch.one().condition, Condition::Unknown);
    watch.hear(SART, None, 800);
    assert_eq!(watch.one().condition, Condition::Active);
}

// Criterion 5.
#[test]
fn a_notification_from_the_bus_raises_ignores_or_ends() {
    let mut watch = Watch::default();
    watch.says(MobSays::Test, 1);
    assert_eq!(watch.list(), []);
    watch.says(MobSays::Overboard, 2);
    let alarm = watch.one();
    assert_eq!(alarm.identity.kind, "mob");
    assert_eq!(
        alarm.identity.subject,
        Subject::Instance("emitter 7".into())
    );
    assert_eq!(alarm.priority, Priority::Emergency);
    assert_eq!(alarm.details.position, Some(place(48.5)));
    assert_eq!(alarm.details.values, [("emitter".into(), 7.0)]);
    watch.says(MobSays::Test, 3);
    assert_eq!(watch.one().condition, Condition::Active);
    watch.says(MobSays::Over, 4);
    assert_eq!(watch.one().condition, Condition::Ended);
}

// Criterion 6.
#[test]
fn the_button_raises_once_with_the_position_it_was_pressed_at() {
    for position in [Some(place(48.0)), None] {
        let mut watch = Watch::default();
        let press = |watch: &mut Watch, position, at| {
            watch
                .beacons
                .press(position, "crew", &mut watch.alerts, secs(at))
        };
        assert_eq!(press(&mut watch, position, 1), Ok(()));
        let alarm = watch.one();
        assert_eq!(alarm.identity.subject, Subject::OwnVessel);
        assert_eq!(alarm.priority, Priority::Emergency);
        assert_eq!(alarm.details.position, position);
        assert_eq!(
            press(&mut watch, Some(place(49.0)), 2),
            Err(NotRaised::Already)
        );
        watch.beacons.tick(&mut watch.alerts, secs(5000));
        assert_eq!(watch.one().condition, Condition::Active);
        assert_eq!(watch.one().details.position, position);
        watch.end(alarm.id, 5001).expect("ended");
        assert_eq!(press(&mut watch, position, 5002), Ok(()));
        assert_eq!(watch.one().condition, Condition::Active);
    }
}

// Criterion 7.
#[test]
fn only_what_a_person_closes_is_ended_by_hand() {
    let mut watch = Watch::default();
    assert_eq!(watch.end(AlertId(9), 1), Err(NotEnded::NoSuchAlert));
    watch.hear(SART, None, 1);
    let id = watch.one().id;
    assert_eq!(watch.end(id, 2), Ok(()));
    assert_eq!(watch.one().condition, Condition::Ended);
    assert_eq!(watch.end(id, 3), Err(NotEnded::Already));

    let other = crate::alerts::Raise {
        identity: engine_api::Identity {
            kind: "source.lost".into(),
            subject: Subject::OwnVessel,
            origin: engine_api::Origin::Engine("store".into()),
        },
        priority: Priority::Caution,
        details: engine_api::Details::default(),
    };
    let other = watch.alerts.raise(other, secs(4)).expect("raised");
    assert_eq!(watch.end(other, 5), Err(NotEnded::NotByHand));
}

// Criterion 8.
#[test]
fn a_beacon_a_person_ended_is_quiet_until_it_has_been_silent() {
    let mut watch = Watch::default();
    watch.hear(SART, None, 1);
    let id = watch.one().id;
    watch.end(id, 2).expect("ended");
    for at in [3, 500, 900, 1400] {
        watch.hear(SART, None, at);
        watch.beacons.tick(&mut watch.alerts, secs(at));
        assert_eq!(watch.one().condition, Condition::Ended, "at {at}");
    }
    watch.hear(SART, None, 2000);
    assert_eq!(watch.one().condition, Condition::Active);
    // Off or cancelled also lifts it.
    watch.end(id, 2001).expect("ended");
    watch.hear(SART, Some(BeaconState::Cancelled), 2002);
    watch.hear(SART, Some(BeaconState::Active), 2003);
    assert_eq!(watch.one().condition, Condition::Active);
}

// Criterion 10.
#[test]
fn more_beacons_than_there_is_room_for_do_no_harm() {
    let mut watch = Watch::default();
    for n in 0..u32::try_from(MAX_FOLLOWED + 10).expect("small") {
        watch.hear(SART + n, None, 1);
    }
    assert_eq!(watch.list().len(), MAX_ALERTS);
    assert_eq!(
        watch
            .beacons
            .press(None, "crew", &mut watch.alerts, secs(2)),
        Err(NotRaised::NoRoom)
    );
}

// Criterion 4: a second activation is not the first one, already taken.
#[test]
fn heard_again_after_silence_it_is_to_be_taken_anew() {
    for acknowledged in [true, false] {
        let mut watch = Watch::default();
        watch.says(MobSays::Overboard, 1);
        let id = watch.one().id;
        if acknowledged {
            watch.alerts.acknowledge(id, "crew", secs(2)).expect("done");
        }
        watch.beacons.tick(&mut watch.alerts, secs(700));
        watch.alerts.drain_transitions();
        watch.says(MobSays::Overboard, 90_000);
        let again = watch.one();
        assert_eq!(again.condition, Condition::Active);
        assert_eq!(again.acknowledged, None);
        let changes: Vec<Change> = watch
            .alerts
            .drain_transitions()
            .iter()
            .map(|t| t.change)
            .collect();
        assert!(
            changes.contains(&Change::Raised) || changes.contains(&Change::Returned),
            "{changes:?}"
        );
    }
}

#[test]
fn the_place_of_an_earlier_incident_is_not_shown_as_this_one() {
    for end in [true, false] {
        let mut watch = Watch::default();
        watch.says(MobSays::Overboard, 1);
        if end {
            watch.says(MobSays::Over, 2);
        } else {
            watch.beacons.tick(&mut watch.alerts, secs(700));
        }
        let report = MobReport {
            emitter: Some(7),
            says: MobSays::Overboard,
            position: None,
        };
        watch
            .beacons
            .notified(report, &mut watch.alerts, secs(90_000));
        assert_eq!(watch.one().details.position, None, "ended: {end}");
    }
}

#[test]
fn who_pressed_and_who_ended_are_kept() {
    let mut watch = Watch::default();
    watch
        .beacons
        .press(None, "helm", &mut watch.alerts, secs(1))
        .expect("raised");
    let alarm = watch.one();
    assert_eq!(alarm.details.by.as_deref(), Some("helm"));
    watch.end(alarm.id, 2).expect("ended");
    assert_eq!(watch.one().details.by.as_deref(), Some("crew"));
    let ended = watch.alerts.drain_transitions().pop().expect("one");
    assert_eq!(ended.alert.details.by.as_deref(), Some("crew"));
}

// The one dropped for room is the one heard longest ago that no person has ended.
#[test]
fn room_is_made_by_the_one_heard_longest_ago_that_nobody_ended() {
    let mut watch = Watch::default();
    watch.says(MobSays::Overboard, 1);
    let ended = watch.one().id;
    watch.end(ended, 2).expect("ended");
    watch.hear(SART, None, 3);
    for n in 0..u32::try_from(MAX_FOLLOWED - 1).expect("small") {
        let report = MobReport {
            emitter: Some(1000 + n),
            says: MobSays::Test,
            position: None,
        };
        let report = MobReport {
            says: MobSays::Over,
            ..report
        };
        watch.beacons.notified(report, &mut watch.alerts, secs(4));
    }
    assert_eq!(watch.list()[1].condition, Condition::Unknown);
    // The ended one is still remembered, and so still quiet.
    watch.says(MobSays::Overboard, 5);
    assert_eq!(watch.list()[0].condition, Condition::Ended);
}

// SPEC-0214, criterion 14: an ending that was also acknowledged is not kept across a restart.
#[test]
fn after_a_restart_a_beacon_ended_and_acknowledged_alarms_again() {
    let mut watch = Watch::default();
    watch.hear(SART, None, 1);
    let id = watch.one().id;
    watch.end(id, 2).expect("ended");
    watch.alerts.acknowledge(id, "crew", secs(3)).expect("done");
    assert_eq!(watch.list(), []);
    // The engine restarts with what is on the list.
    let mut after = Watch::default();
    after.beacons.take_up(&watch.list(), secs(4));
    after.hear(SART, None, 5);
    assert_eq!(after.one().condition, Condition::Active);
}
