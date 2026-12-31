//! SPEC-0214: the saved alerts and their history, in `alerts.db`.

#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::path::PathBuf;

use database::alerts::{AlertStore, Entry, FILE, Saved};
use engine_api::{
    Acknowledgement, Alert, AlertHistoryError, AlertHistoryRequest, AlertId, Call, CallCategory,
    CallFormat, Change, Condition, Details, DistressNature, Expansion, Identity,
    KEPT_ALERT_HISTORY, Key, Monotonic, Origin, OtherDatum, Priority, Silence, SourceId, Subject,
};
use geodesy::Position;

fn data(name: &str) -> PathBuf {
    let directory = std::env::temp_dir().join(format!("alerts-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).expect("a directory");
    directory
}

fn plain(id: u64, kind: &str) -> Alert {
    Alert {
        id: AlertId(id),
        identity: Identity {
            kind: kind.to_owned().into(),
            subject: Subject::OwnVessel,
            origin: Origin::Engine("anchor".into()),
        },
        priority: Priority::Alarm,
        condition: Condition::Active,
        details: Details::default(),
        raised: Monotonic::from_secs(5),
        changed: Monotonic::from_secs(6),
        ended: None,
        acknowledged: None,
        silence: None,
        escalated: None,
    }
}

/// An alert with something in every field.
fn full(id: u64) -> Alert {
    let position = Position::from_degrees(48.117_3, 11.516_666_666_666_7).unwrap();
    let mut alert = plain(id, "dsc.distress");
    alert.identity.subject = Subject::Target(338_040_079);
    alert.identity.origin = Origin::Device {
        source: "nmea2000:bus:abc".into(),
        id: 7,
    };
    alert.priority = Priority::Emergency;
    alert.condition = Condition::Unknown;
    alert.details = Details {
        values: vec![
            ("distance".into(), 0.1 + 0.2),
            ("bad".into(), f64::INFINITY),
        ],
        by: Some("crew".to_owned()),
        position: Some(position),
        text: Some("Å \"quoted\"".to_owned()),
        keys: [
            (
                Key::own("navigation.position").unwrap(),
                Some(SourceId::new("gps")),
            ),
            (Key::own("navigation.speedOverGround").unwrap(), None),
        ]
        .into(),
        call: Some(Box::new(Call {
            format: CallFormat::Distress,
            category: Some(CallCategory::Distress),
            nature: Some(DistressNature::Sinking),
            caller: Some(1),
            in_distress: Some(2),
            position: Some(position),
            time: Some((20, 19)),
            relay: true,
            acknowledgement: true,
            cancelled: true,
            expansion: Expansion::Added,
            datum: Some(OtherDatum::Wgs72),
        })),
        repeats: Some(engine_api::Repeats {
            times: 3,
            last: Monotonic::from_secs(6),
            worst: 1.9,
            worst_excess: 1.1,
            acknowledged_excess: Some(0.4),
        }),
    };
    alert.ended = Some(Monotonic::from_secs(7));
    alert.acknowledged = Some(Acknowledgement {
        actor: "crew".to_owned(),
        at: Monotonic::from_secs(8),
    });
    alert.silence = Some(Silence {
        actor: "crew".to_owned(),
        at: Monotonic::from_secs(9),
        until: Monotonic::from_secs(39),
    });
    alert.escalated = Some(Monotonic::from_secs(4));
    alert
}

fn entry(time: i64, change: Change, alert: Alert) -> Entry {
    Entry {
        time,
        change,
        alert,
    }
}

// Criterion 1.
#[test]
fn what_is_saved_is_what_is_read_back() {
    let data = data("roundtrip");
    let mut store = AlertStore::open(&data).expect("opens");
    let mut alerts = vec![full(1), plain(2, "anchor.drag")];
    let subjects = [
        Subject::Source("gps".into()),
        Subject::Instance("engine0".into()),
        Subject::Output("horn".into()),
    ];
    for (subject, id) in subjects.into_iter().zip(3..) {
        let mut alert = plain(id, "source.lost");
        alert.identity.subject = subject;
        alerts.push(alert);
    }
    let saved = Saved {
        alerts,
        last_id: 9,
        clock: Monotonic::from_secs(100),
        time: 1_700_000_000_000,
    };
    store.save(&saved, &[]).expect("saved");
    drop(store);
    let read = AlertStore::open(&data)
        .expect("opens")
        .load()
        .expect("read");
    assert_eq!(read, Some(saved));
}

fn saved_nothing() -> Saved {
    Saved {
        alerts: Vec::new(),
        last_id: 0,
        clock: Monotonic::ZERO,
        time: 0,
    }
}

// Criterion 10.
#[test]
fn the_history_is_read_newest_first_by_time_kind_and_id() {
    let data = data("history");
    let mut store = AlertStore::open(&data).expect("opens");
    let entries = [
        entry(100, Change::Raised, plain(1, "anchor.drag")),
        entry(200, Change::Raised, plain(2, "mob")),
        entry(300, Change::Acknowledged, full(1)),
    ];
    store.save(&saved_nothing(), &entries).expect("saved");
    let read = |request: &AlertHistoryRequest| {
        let page = store.history(request).expect("read");
        page.records.iter().map(|r| r.time).collect::<Vec<_>>()
    };
    let all = AlertHistoryRequest::default();
    assert_eq!(read(&all), [300, 200, 100]);
    let from = AlertHistoryRequest {
        from: Some(200),
        ..all.clone()
    };
    assert_eq!(read(&from), [300, 200]);
    let to = AlertHistoryRequest {
        to: Some(200),
        ..all.clone()
    };
    assert_eq!(read(&to), [200, 100]);
    let kind = AlertHistoryRequest {
        kind: Some("mob".to_owned()),
        ..all.clone()
    };
    assert_eq!(read(&kind), [200]);
    let id = AlertHistoryRequest {
        id: Some(AlertId(1)),
        ..all.clone()
    };
    assert_eq!(read(&id), [300, 100]);

    let first = AlertHistoryRequest {
        limit: Some(2),
        ..all.clone()
    };
    let page = store.history(&first).expect("read");
    assert_eq!(page.records.len(), 2);
    assert_eq!(page.records[0].change, Change::Acknowledged);
    assert_eq!(page.records[0].alert, full(1));
    let rest = AlertHistoryRequest {
        before: page.next,
        ..first
    };
    let page = store.history(&rest).expect("read");
    assert_eq!(
        page.records.iter().map(|r| r.time).collect::<Vec<_>>(),
        [100]
    );
    assert_eq!(page.next, None);
}

// Criterion 10.
#[test]
fn a_page_holds_a_thousand_at_most() {
    let data = data("page");
    let mut store = AlertStore::open(&data).expect("opens");
    let entries: Vec<Entry> = (0..1200)
        .map(|t| entry(t, Change::Updated, plain(1, "mob")))
        .collect();
    store.save(&saved_nothing(), &entries).expect("saved");
    for limit in [None, Some(5000)] {
        let request = AlertHistoryRequest {
            limit,
            ..AlertHistoryRequest::default()
        };
        let page = store.history(&request).expect("read");
        assert_eq!(page.records.len(), 1000);
        assert!(page.next.is_some());
    }
}

// Criterion 11.
#[test]
fn only_the_newest_hundred_thousand_are_kept() {
    let data = data("limit");
    let mut store = AlertStore::open(&data).expect("opens");
    let kept = i64::try_from(KEPT_ALERT_HISTORY).unwrap();
    for from in (0..kept + 5).step_by(5000) {
        let entries: Vec<Entry> = (from..(from + 5000).min(kept + 5))
            .map(|t| entry(t, Change::Updated, plain(1, "mob")))
            .collect();
        store.save(&saved_nothing(), &entries).expect("saved");
    }
    let count: i64 = rusqlite::Connection::open(data.join(FILE))
        .unwrap()
        .query_row("SELECT count(*) FROM history", [], |row| row.get(0))
        .unwrap();
    assert_eq!(count, kept);
    let oldest = AlertHistoryRequest {
        to: Some(5),
        ..AlertHistoryRequest::default()
    };
    let page = store.history(&oldest).expect("read");
    assert_eq!(page.records.iter().map(|r| r.time).collect::<Vec<_>>(), [5]);
}

// Criterion 9.
#[test]
fn a_file_that_cannot_be_read_is_left_as_it_is() {
    let junk = b"not a database at all, but long enough";
    let folder = data("junk");
    std::fs::write(folder.join(FILE), junk).unwrap();
    let refused = AlertStore::open(&folder);
    assert!(matches!(refused, Err(AlertHistoryError::Unreadable(_))));
    assert_eq!(std::fs::read(folder.join(FILE)).unwrap(), junk);
    let data = data("version");
    let other = rusqlite::Connection::open(data.join(FILE)).unwrap();
    other
        .execute_batch("PRAGMA user_version = 99; CREATE TABLE x(y)")
        .unwrap();
    drop(other);
    let before = std::fs::read(data.join(FILE)).unwrap();
    assert!(matches!(
        AlertStore::open(&data),
        Err(AlertHistoryError::Unreadable(_))
    ));
    assert_eq!(std::fs::read(data.join(FILE)).unwrap(), before);
}
