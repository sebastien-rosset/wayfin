//! Tests for SPEC-0086: an engine that stopped by itself (criterion 12) and the notices.

use engine_api::{
    Alert, AlertId, Change, Condition, Details, Identity, Monotonic, NotAcknowledged, NotSilenced,
    Origin, Priority, Safety, Subject, Transition,
};
use navcore::store::Store;

use super::*;

/// A handle of an engine whose thread is gone, and which last saw a connection that was up.
fn stopped() -> Handle {
    let shared = Shared {
        said: Said::default(),
        connections: vec![Connection {
            name: "gps".to_owned(),
            state: Some(LinkState::Connected),
            ..Connection::default()
        }],
        outputs: Vec::new(),
        limits: Vec::new(),
        finished: false,
        transitions: VecDeque::new(),
        anchor: None,
        course: None,
        dates: DateKeeper::default(),
        display: Display::default(),
        position: None,
        arrival: None,
    };
    let thread = std::thread::spawn(|| {});
    while !thread.is_finished() {
        std::thread::sleep(Duration::from_millis(1));
    }
    Handle {
        bundled: std::sync::Arc::default(),
        data: std::path::PathBuf::new(),
        replayed: None,
        clock: None,
        cell: Store::new(navcore::store::Config::new()).cell(),
        alerts: navcore::alerts::Alerts::default().cell(),
        alerts_refused: navcore::alerts::Alerts::default().refused_cell(),
        approaches: navcore::collision::ApproachCell::new(Arc::default()),
        receivers: navcore::receivers::Receivers::default().cell(),
        devices: navcore::devices::Devices::default().cell(),
        received_routes: navcore::received_routes::ReceivedRoutes::default().cell(),
        reading_log: Arc::default(),
        radar: navcore::radar::Radar::default().cell(),
        // Nobody takes what is asked.
        asks: std::sync::mpsc::channel().0,
        origin: transport::Time::Since(Instant::now()),
        base: Duration::ZERO,
        shared: Arc::new(Mutex::new(shared)),
        zones: local_time::Zones::load(&std::env::temp_dir().join("no-such-directory")).0,
        magnetic: magnetic::Store::load(&std::env::temp_dir().join("no-such-directory")).0,
        stop: Arc::default(),
        signal_k: None,
        thread: Some(thread),
        copies: None,
        watches: None,
    }
}

#[test]
fn an_engine_that_stopped_is_failed_not_finished_and_shows_no_connection_as_up() {
    let engine = stopped();
    assert!(engine.has_failed());
    assert!(!engine.is_finished());
    assert!(engine.connections().is_empty());
    // Nothing watches a limit any more (SPEC-0110, criterion 13).
    lock(&engine.shared).limits.push(engine_api::LimitSetting {
        name: "shallow".to_owned(),
        path: "environment.depth.belowKeel".to_owned(),
        bound: engine_api::LimitBound::Below(3.0),
        priority: engine_api::Priority::Alarm,
        delay: std::time::Duration::ZERO,
        margin: Some(0.0),
        magnitude: false,
    });
    assert!(engine.limits().is_empty());
}

#[test]
fn the_oldest_notice_makes_room_for_a_new_one() {
    let mut said = Said::default();
    let problem = || Event::Problem(String::new());
    for _ in 0..KEPT_NOTICES {
        said.push(problem());
    }
    assert_eq!(said.kept.front().map(|n| n.number), Some(1));
    said.push(problem());
    assert_eq!(said.kept.len(), KEPT_NOTICES);
    assert_eq!(said.kept.front().map(|n| n.number), Some(2));
}

// SPEC-0104, criterion 3.
#[test]
fn the_oldest_transition_makes_room_for_a_new_one() {
    let transition = |sequence| Transition {
        sequence,
        change: Change::Raised,
        alert: Alert {
            id: AlertId(1),
            identity: Identity {
                kind: "source.lost".into(),
                subject: Subject::OwnVessel,
                origin: Origin::Engine("store".into()),
            },
            priority: Priority::Caution,
            condition: Condition::Active,
            details: Details::default(),
            raised: Monotonic::ZERO,
            changed: Monotonic::ZERO,
            ended: None,
            acknowledged: None,
            silence: None,
            escalated: None,
        },
    };
    let engine = stopped();
    let kept = u64::try_from(KEPT_TRANSITIONS).expect("small");
    lock(&engine.shared).keep((1..=kept).map(transition));
    assert_eq!(engine.alert_transitions(0)[0].sequence, 1);
    lock(&engine.shared).keep([transition(kept + 1)]);
    let all = engine.alert_transitions(0);
    assert_eq!(all.len(), KEPT_TRANSITIONS);
    assert_eq!(all[0].sequence, 2);
    assert_eq!(engine.alert_transitions(kept).len(), 1);
}

// SPEC-0104, criterion 7.
#[test]
fn an_engine_that_stopped_takes_no_acknowledgement_and_does_not_wait() {
    let safety = stopped().safety("cli");
    assert_eq!(
        safety.acknowledge(AlertId(1)),
        Err(NotAcknowledged::EngineStopped)
    );
    assert_eq!(safety.silence(AlertId(1)), Err(NotSilenced::EngineStopped));
}

// SPEC-0106: a distance that nothing renews is not shown as the distance now.
#[test]
fn an_engine_that_stopped_shows_the_watch_with_no_distance() {
    let engine = stopped();
    lock(&engine.shared).anchor = Some(AnchorWatch {
        anchor: Position::from_degrees(48.0, 11.0).expect("a position"),
        radius: 40.0,
        sector: None,
        by: "cli".to_owned(),
        distance: Some(12.0),
    });
    let watch = engine.read().anchor().cloned().expect("a watch");
    assert_eq!(watch.distance, None);
}

#[test]
fn an_engine_that_stopped_shows_no_satellites_as_in_view() {
    let mut receivers = navcore::receivers::Receivers::default();
    let satellites = engine_api::SkyReport::InView {
        set: "GP".to_owned(),
        satellites: Vec::new(),
    };
    let at = engine_api::Monotonic::ZERO;
    receivers.sky(
        &engine_api::SourceId::new("nmea0183:gps:GPGSV"),
        satellites,
        at,
    );
    receivers.tick(at);
    let mut engine = stopped();
    engine.receivers = receivers.cell();
    assert!(engine.read().receivers().is_empty());
}

// SPEC-0238, criterion 9: what a replay instance holds is never sent as the boat now, also when
// its log has been read to the end.
#[test]
fn what_is_sent_to_watches_is_marked_replayed_in_a_replay_and_while_a_log_is_read() {
    assert!(marked_replayed(true, false));
    assert!(marked_replayed(true, true));
    assert!(marked_replayed(false, true));
    assert!(!marked_replayed(false, false));
}
