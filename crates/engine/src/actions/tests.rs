//! Tests for SPEC-0101: the tones and the queue of runs.

use engine_api::Monotonic;
use engine_api::{Details, Identity, Origin};

use super::*;

/// The levels of the samples of a WAV file.
fn samples(bytes: &[u8]) -> Vec<i16> {
    let (pairs, _) = bytes[44..].as_chunks::<2>();
    pairs.iter().map(|&pair| i16::from_le_bytes(pair)).collect()
}

#[test]
fn a_tone_is_so_many_beeps_of_its_pitch() {
    let bytes = tone(2, 500);
    // Two beeps of three tenths of a second each, the last third of each silent.
    let samples = samples(&bytes);
    assert_eq!(samples.len(), 4800);
    let number = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().expect("four"));
    assert_eq!(number(4), 36 + 9600);
    assert_eq!((number(24), number(28), number(40)), (8000, 16_000, 9600));
    for beep in samples.chunks(2400) {
        assert!(beep[..1600].iter().all(|&s| s.abs() == 12_000));
        assert!(beep[1600..].iter().all(|&s| s == 0));
        // 500 Hz is 8 samples up and 8 down.
        assert!(beep[..8].iter().all(|&s| s == 12_000));
        assert!(beep[8..16].iter().all(|&s| s == -12_000));
    }
}

fn due(rule: &str, alert: u64, repeat: bool, change: Change) -> Due {
    Due {
        rule: rule.to_owned(),
        action: Action::Command(vec!["true".to_owned()]),
        change,
        alert: Alert {
            id: AlertId(alert),
            identity: Identity {
                kind: "test.condition".into(),
                subject: Subject::OwnVessel,
                origin: Origin::Engine("test".into()),
            },
            priority: Priority::Alarm,
            condition: Condition::Active,
            details: Details::default(),
            raised: Monotonic::ZERO,
            changed: Monotonic::ZERO,
            ended: None,
            acknowledged: None,
            silence: None,
            escalated: None,
        },
        repeat,
    }
}

fn runner() -> Runner {
    Runner {
        player: super::Player::default(),
        sounds: PathBuf::new(),
        limit: LIMIT,
        slots: BTreeMap::new(),
        ended: Vec::new(),
        stopped: Vec::new(),
        arrivals: 0,
        skipped: 0,
    }
}

fn waiting(runner: &Runner, rule: &str) -> Vec<(u64, bool, Change)> {
    runner.slots[rule]
        .waiting
        .iter()
        .map(|(id, (_, due))| (id.0, due.repeat, due.change))
        .collect()
}

// Criterion 11.
#[test]
fn a_repeat_does_not_take_the_place_of_news() {
    let mut runner = runner();
    runner.run(due("r", 1, false, Change::Ended));
    runner.run(due("r", 1, true, Change::Raised));
    assert_eq!(waiting(&runner, "r"), [(1, false, Change::Ended)]);
    runner.run(due("r", 2, true, Change::Raised));
    runner.run(due("r", 2, true, Change::Escalated));
    runner.run(due("r", 3, true, Change::Raised));
    runner.run(due("r", 3, false, Change::Ended));
    assert_eq!(
        waiting(&runner, "r"),
        [
            (1, false, Change::Ended),
            (2, true, Change::Escalated),
            (3, false, Change::Ended)
        ]
    );
    assert_eq!(runner.skipped, 3);
}

// Criterion 13.
#[test]
fn only_the_rules_that_are_named_are_cancelled() {
    let mut runner = runner();
    runner.run(due("a", 1, false, Change::Raised));
    runner.run(due("b", 1, false, Change::Raised));
    runner.ended.push(("a".to_owned(), Ok(())));
    runner.ended.push(("b".to_owned(), Ok(())));
    runner.cancel(&["a".to_owned()]);
    assert_eq!(runner.slots.keys().collect::<Vec<_>>(), ["b"]);
    assert_eq!(runner.ended, [("b".to_owned(), Ok(()))]);
}
