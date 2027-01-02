//! SPEC-0214, criterion 6: the engine's own producers take up their restored alerts.

use super::*;

use engine_api::{Alert, AlertId, Condition};
use navcore::actions::{ACTION_FAILED, Action, Rule, default_on, failure};

use crate::actions::Service;

fn restored(id: u64, identity: Identity) -> Alert {
    Alert {
        id: AlertId(id),
        identity,
        priority: engine_api::Priority::Caution,
        condition: Condition::Active,
        details: engine_api::Details::default(),
        raised: ms(0),
        changed: ms(0),
        ended: None,
        acknowledged: None,
        silence: None,
        escalated: None,
    }
}

fn engine_alert(kind: &'static str, origin: &'static str, subject: Subject) -> Identity {
    Identity {
        kind: kind.into(),
        subject,
        origin: engine_api::Origin::Engine(origin.into()),
    }
}

fn condition(p: &Pipeline, id: u64) -> Option<Condition> {
    let list = p.alerts().load();
    list.iter()
        .find(|a| a.id == AlertId(id))
        .map(|a| a.condition)
}

// The cautions of the outputs: with nothing to write to, there is nothing wrong, once that has had
// time to show.
#[test]
fn an_output_caution_ends_once_there_has_been_time_to_judge() {
    let outputs = [
        crate::inputs::course_output::identity(),
        crate::inputs::relay::identity(),
        crate::inputs::alert_output::identity(),
        crate::inputs::join::caution(),
    ];
    let saved: Vec<Alert> = outputs
        .into_iter()
        .zip(1..)
        .map(|(identity, id)| restored(id, identity))
        .collect();
    let mut p = Pipeline::new(&[]);
    p.restore_alerts(saved, 4, ms(0));
    p.tick(ms(1000));
    for id in 1..=4 {
        assert_eq!(condition(&p, id), Some(Condition::Unknown), "{id}");
    }
    p.tick(ms(12_000));
    for id in 1..=4 {
        assert_eq!(condition(&p, id), Some(Condition::Ended), "{id}");
    }
}

// They are judged at the very moment that there has been time.
#[test]
fn an_output_caution_is_judged_as_soon_as_its_trouble_would_no_longer_hold() {
    let outputs = [
        crate::inputs::course_output::identity(),
        crate::inputs::relay::identity(),
        crate::inputs::alert_output::identity(),
        crate::inputs::join::caution(),
    ];
    let saved: Vec<Alert> = outputs
        .into_iter()
        .zip(1..)
        .map(|(identity, id)| restored(id, identity))
        .collect();
    let mut p = Pipeline::new(&[]);
    p.restore_alerts(saved, 4, ms(0));
    p.tick(ms(11_000));
    for id in 1..=4 {
        assert_eq!(condition(&p, id), Some(Condition::Ended), "{id}");
    }
}

#[test]
fn a_failed_action_stays_unknown_until_its_rule_is_tried_again() {
    let data = std::env::temp_dir().join(format!("restart-actions-{}", std::process::id()));
    let mut service = Service::new(&data);
    service.configure(vec![Rule {
        id: "horn".to_owned(),
        label: "horn".to_owned(),
        enabled: true,
        priorities: None,
        kinds: Some(vec!["mob".to_owned()]),
        subjects: None,
        on: default_on(),
        action: Action::Sound,
        repeat: None,
    }]);
    let gone = engine_alert(ACTION_FAILED, "actions", Subject::Output("removed".into()));
    let mut p = Pipeline::new(&[]);
    p.restore_alerts(
        vec![restored(1, failure("horn").identity), restored(2, gone)],
        2,
        ms(0),
    );
    service.step(&mut p, ms(1000));
    assert_eq!(condition(&p, 1), Some(Condition::Unknown));
    // A rule that is no longer there cannot fail.
    assert_eq!(condition(&p, 2), Some(Condition::Ended));
}

// "It is announced like any unacknowledged alert": also by a rule that does not repeat.
#[test]
fn a_rule_that_does_not_repeat_runs_for_a_restored_alert() {
    let mut actions = navcore::actions::Actions::default();
    actions.set_rules(vec![Rule {
        id: "notify".to_owned(),
        label: "notify".to_owned(),
        enabled: true,
        priorities: None,
        kinds: None,
        subjects: None,
        on: default_on(),
        action: Action::Sound,
        repeat: None,
    }]);
    let mob = engine_alert("mob", "beacons", Subject::OwnVessel);
    let mut p = Pipeline::new(&[]);
    p.restore_alerts(vec![restored(1, mob)], 1, ms(0));
    let found = p.take_restored().expect("restored");
    assert_eq!(actions.announce(&found, ms(1000)).len(), 1);
    assert!(p.take_restored().is_none());
}

// SPEC-0214, criterion 15.
#[test]
fn restored_alerts_of_a_connection_that_is_gone_are_ended() {
    let of_device = |source: &str| Identity {
        kind: "device".into(),
        subject: Subject::Instance("pump".into()),
        origin: engine_api::Origin::Device {
            source: source.into(),
            id: 1,
        },
    };
    let datum = |source: &str| Identity {
        kind: "datum.not-wgs84".into(),
        subject: Subject::Source(source.into()),
        origin: engine_api::Origin::Engine("datum".into()),
    };
    let saved = [
        of_device("nmea2000:bus:0"),
        of_device("nmea2000:gone:0"),
        of_device("nmea2000:bus:10-0-0-7/0"),
        datum("nmea0183:gps:GPDTM"),
        datum("nmea0183:gone:GPDTM"),
        engine_alert("mob", "beacons", Subject::OwnVessel),
    ];
    let saved: Vec<Alert> = saved
        .into_iter()
        .zip(1..)
        .map(|(identity, id)| restored(id, identity))
        .collect();
    let mut p = Pipeline::new(&[]);
    p.restore_alerts(saved, 6, ms(0));
    let configured = ["bus", "gps"].map(str::to_owned).into_iter().collect();
    p.settle_restored(&configured, ms(100));
    p.tick(ms(200));
    for (id, ended) in [
        (1, false),
        (2, true),
        (3, false),
        (4, false),
        (5, true),
        (6, false),
    ] {
        let now = condition(&p, id);
        assert_eq!(now == Some(Condition::Ended), ended, "{id}: {now:?}");
    }
}
