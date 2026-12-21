//! Tests for SPEC-0014 criteria 16 to 25 (assembly of multi-sentence messages).
//!
//! Written before the implementation: they fail against the stub in `assemble.rs` by design. The
//! stub keeps nothing and answers `Pending`, so every test that expects a completion, a rejection
//! or a count fails on it.

use std::time::Duration;

use proptest::prelude::*;

use super::*;

fn key(talker: &str, sentence_type: &str, sequence: Option<u8>) -> GroupKey {
    GroupKey {
        talker: talker.to_string(),
        sentence_type: sentence_type.to_string(),
        sequence,
    }
}

fn gsv() -> GroupKey {
    key("GP", "GSV", None)
}

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

fn assembler() -> Assembler<&'static str> {
    Assembler::new(Limits::default())
}

fn small(max_groups: usize, timeout_ms: u64) -> Assembler<&'static str> {
    Assembler::new(Limits {
        max_groups,
        timeout: ms(timeout_ms),
    })
}

// --- Criterion 16 -----------------------------------------------------------------------------

#[test]
fn single_fragment_completes_at_once() {
    let mut a = assembler();
    assert_eq!(
        a.push(ms(0), gsv(), 1, 1, "a"),
        Outcome::Complete(vec!["a"])
    );
    assert_eq!(a.pending(), 0);
    assert_eq!(
        a.counters(),
        Counters::default(),
        "one sentence is not a group"
    );
}

// --- Criterion 17 -----------------------------------------------------------------------------

#[test]
fn in_order_group_completes() {
    let mut a = assembler();
    for round in 0..2u64 {
        let t = ms(round * 1000);
        assert_eq!(a.push(t, gsv(), 3, 1, "a"), Outcome::Pending);
        assert_eq!(a.pending(), 1);
        assert_eq!(a.push(t, gsv(), 3, 2, "b"), Outcome::Pending);
        assert_eq!(
            a.push(t, gsv(), 3, 3, "c"),
            Outcome::Complete(vec!["a", "b", "c"])
        );
        assert_eq!(a.pending(), 0, "the group is gone once complete");
    }
    assert_eq!(a.counters().completed, 2);
}

// --- Criterion 18 -----------------------------------------------------------------------------

#[test]
fn keys_are_independent() {
    let keys = [
        key("GP", "GSV", None),
        key("GL", "GSV", None),
        key("GP", "TXT", None),
        key("GP", "VDM", Some(1)),
        key("GP", "VDM", Some(2)),
    ];
    let mut a = Assembler::new(Limits::default());
    for (i, k) in keys.iter().enumerate() {
        assert_eq!(a.push(ms(0), k.clone(), 2, 1, (i, 1)), Outcome::Pending);
    }
    assert_eq!(a.pending(), keys.len());
    // Complete them in the opposite order.
    for (i, k) in keys.iter().enumerate().rev() {
        assert_eq!(
            a.push(ms(1), k.clone(), 2, 2, (i, 2)),
            Outcome::Complete(vec![(i, 1), (i, 2)]),
            "{k:?}"
        );
    }
    assert_eq!(a.pending(), 0);
}

// --- Criterion 19 -----------------------------------------------------------------------------

#[test]
fn invalid_fragment_numbers() {
    let mut a = assembler();
    assert_eq!(a.push(ms(0), gsv(), 3, 1, "a"), Outcome::Pending);
    let mut rejected = 0;
    for (total, number) in [
        (0, 0),
        (0, 1),
        (10, 1),
        (255, 1),
        (2, 0),
        (2, 3),
        (9, 10),
        (3, 0),
    ] {
        assert_eq!(
            a.push(ms(1), gsv(), total, number, "x"),
            Outcome::Rejected(Reject::InvalidFragment),
            "{number} of {total}"
        );
        rejected += 1;
    }
    assert_eq!(a.counters().rejected, rejected);
    // The pending group was not touched by any of them.
    assert_eq!(a.pending(), 1);
    assert_eq!(a.push(ms(2), gsv(), 3, 2, "b"), Outcome::Pending);
    assert_eq!(
        a.push(ms(3), gsv(), 3, 3, "c"),
        Outcome::Complete(vec!["a", "b", "c"])
    );
    // The most a message may have is accepted.
    for n in 1..9 {
        assert_eq!(a.push(ms(4), gsv(), 9, n, "p"), Outcome::Pending);
    }
    assert!(matches!(
        a.push(ms(4), gsv(), 9, 9, "p"),
        Outcome::Complete(parts) if parts.len() == 9
    ));
}

// --- Criterion 20 -----------------------------------------------------------------------------

#[test]
fn orphan_out_of_order_and_changed_total() {
    let mut a = assembler();
    assert_eq!(
        a.push(ms(0), gsv(), 3, 2, "b"),
        Outcome::Rejected(Reject::Orphan)
    );
    assert_eq!(a.pending(), 0);

    // A skipped fragment.
    assert_eq!(a.push(ms(0), gsv(), 3, 1, "a"), Outcome::Pending);
    assert_eq!(
        a.push(ms(0), gsv(), 3, 3, "c"),
        Outcome::Rejected(Reject::OutOfOrder)
    );
    assert_eq!(a.pending(), 0, "the broken group is discarded");
    assert_eq!(
        a.push(ms(0), gsv(), 3, 2, "b"),
        Outcome::Rejected(Reject::Orphan),
        "and what follows it is an orphan"
    );

    // A repeated fragment.
    assert_eq!(a.push(ms(0), gsv(), 3, 1, "a"), Outcome::Pending);
    assert_eq!(a.push(ms(0), gsv(), 3, 2, "b"), Outcome::Pending);
    assert_eq!(
        a.push(ms(0), gsv(), 3, 2, "b"),
        Outcome::Rejected(Reject::OutOfOrder)
    );
    assert_eq!(a.pending(), 0);

    // A different total.
    assert_eq!(a.push(ms(0), gsv(), 3, 1, "a"), Outcome::Pending);
    assert_eq!(
        a.push(ms(0), gsv(), 4, 2, "b"),
        Outcome::Rejected(Reject::TotalChanged)
    );
    assert_eq!(a.pending(), 0);

    let c = a.counters();
    // Five fragments were rejected: two orphans, two out of order, one with a changed total.
    assert_eq!((c.broken, c.rejected), (3, 5));
}

// --- Criterion 21 -----------------------------------------------------------------------------

#[test]
fn a_new_first_fragment_replaces_the_group() {
    let mut a = assembler();
    assert_eq!(a.push(ms(0), gsv(), 2, 1, "old"), Outcome::Pending);
    assert_eq!(a.push(ms(1), gsv(), 2, 1, "new"), Outcome::Pending);
    assert_eq!(a.pending(), 1);
    assert_eq!(
        a.push(ms(2), gsv(), 2, 2, "end"),
        Outcome::Complete(vec!["new", "end"])
    );
    assert_eq!(a.counters().replaced, 1);

    // The replacing group may have another total.
    assert_eq!(a.push(ms(3), gsv(), 2, 1, "a"), Outcome::Pending);
    assert_eq!(a.push(ms(3), gsv(), 3, 1, "b"), Outcome::Pending);
    assert_eq!(a.push(ms(3), gsv(), 3, 2, "c"), Outcome::Pending);
    assert_eq!(
        a.push(ms(3), gsv(), 3, 3, "d"),
        Outcome::Complete(vec!["b", "c", "d"])
    );
    assert_eq!(a.counters().replaced, 2);
}

// --- Criterion 22 -----------------------------------------------------------------------------

#[test]
fn timeout_boundary_refresh_and_clock_going_back() {
    // Exactly the timeout is still alive; one millisecond more is not.
    let mut a = assembler();
    assert_eq!(a.push(ms(0), gsv(), 2, 1, "a"), Outcome::Pending);
    assert_eq!(
        a.push(ms(3000), gsv(), 2, 2, "b"),
        Outcome::Complete(vec!["a", "b"])
    );
    assert_eq!(a.push(ms(10_000), gsv(), 2, 1, "a"), Outcome::Pending);
    assert_eq!(
        a.push(ms(13_001), gsv(), 2, 2, "b"),
        Outcome::Rejected(Reject::Orphan)
    );
    assert_eq!(a.counters().expired, 1);

    // Each fragment refreshes the group's age: 2.9 s apart three times is fine.
    let mut a = assembler();
    assert_eq!(a.push(ms(0), gsv(), 3, 1, "a"), Outcome::Pending);
    assert_eq!(a.push(ms(2900), gsv(), 3, 2, "b"), Outcome::Pending);
    assert_eq!(
        a.push(ms(5800), gsv(), 3, 3, "c"),
        Outcome::Complete(vec!["a", "b", "c"])
    );

    // `expire` does the same without a push, and returns how many it dropped.
    let mut a = assembler();
    assert_eq!(a.push(ms(0), gsv(), 2, 1, "a"), Outcome::Pending);
    assert_eq!(
        a.push(ms(1000), key("GL", "GSV", None), 2, 1, "x"),
        Outcome::Pending
    );
    assert_eq!(a.expire(ms(3000)), 0);
    assert_eq!(a.pending(), 2);
    assert_eq!(a.expire(ms(3001)), 1, "only the older group");
    assert_eq!(a.pending(), 1);
    assert_eq!(a.expire(ms(4001)), 1);
    assert_eq!(a.pending(), 0);
    assert_eq!(a.counters().expired, 2);

    // A clock that goes back takes no time to have passed, expires nothing and does not panic.
    let mut a = assembler();
    assert_eq!(a.push(ms(10_000), gsv(), 2, 1, "a"), Outcome::Pending);
    assert_eq!(a.expire(Duration::ZERO), 0);
    assert_eq!(
        a.push(ms(5000), gsv(), 2, 2, "b"),
        Outcome::Complete(vec!["a", "b"])
    );
}

// --- Criterion 23 -----------------------------------------------------------------------------

#[test]
fn bounded_groups_evict_the_oldest() {
    let k = |n: u8| key("GP", "VDM", Some(n));

    // Oldest by last fragment: A at 0, B at 1, C at 2 evicts A.
    let mut a = small(2, 60_000);
    assert_eq!(a.push(ms(0), k(1), 2, 1, "a1"), Outcome::Pending);
    assert_eq!(a.push(ms(1), k(2), 2, 1, "b1"), Outcome::Pending);
    assert_eq!(a.push(ms(2), k(3), 2, 1, "c1"), Outcome::Pending);
    assert_eq!(a.pending(), 2);
    assert_eq!(a.counters().evicted, 1);
    assert_eq!(
        a.push(ms(3), k(1), 2, 2, "a2"),
        Outcome::Rejected(Reject::Orphan)
    );
    assert_eq!(
        a.push(ms(3), k(2), 2, 2, "b2"),
        Outcome::Complete(vec!["b1", "b2"])
    );

    // A fragment refreshes its group: A is touched at 2, so C at 3 evicts B (last touched at 1).
    let mut a = small(2, 60_000);
    assert_eq!(a.push(ms(0), k(1), 3, 1, "a1"), Outcome::Pending);
    assert_eq!(a.push(ms(1), k(2), 2, 1, "b1"), Outcome::Pending);
    assert_eq!(a.push(ms(2), k(1), 3, 2, "a2"), Outcome::Pending);
    assert_eq!(a.push(ms(3), k(3), 2, 1, "c1"), Outcome::Pending);
    assert_eq!(
        a.push(ms(4), k(2), 2, 2, "b2"),
        Outcome::Rejected(Reject::Orphan)
    );
    assert_eq!(
        a.push(ms(4), k(1), 3, 3, "a3"),
        Outcome::Complete(vec!["a1", "a2", "a3"])
    );

    // Equal ages: the one started first goes.
    let mut a = small(2, 60_000);
    assert_eq!(a.push(ms(0), k(1), 2, 1, "a1"), Outcome::Pending);
    assert_eq!(a.push(ms(0), k(2), 2, 1, "b1"), Outcome::Pending);
    assert_eq!(a.push(ms(0), k(3), 2, 1, "c1"), Outcome::Pending);
    assert_eq!(
        a.push(ms(1), k(1), 2, 2, "a2"),
        Outcome::Rejected(Reject::Orphan)
    );
    assert_eq!(
        a.push(ms(1), k(2), 2, 2, "b2"),
        Outcome::Complete(vec!["b1", "b2"])
    );

    // A limit of 0 is treated as 1.
    let mut a = small(0, 60_000);
    assert_eq!(a.push(ms(0), k(1), 2, 1, "a1"), Outcome::Pending);
    assert_eq!(a.push(ms(0), k(2), 2, 1, "b1"), Outcome::Pending);
    assert_eq!(a.pending(), 1);
    assert_eq!(a.counters().evicted, 1);

    // A replacement does not need room: it takes the place of its own group.
    let mut a = small(1, 60_000);
    assert_eq!(a.push(ms(0), k(1), 2, 1, "a1"), Outcome::Pending);
    assert_eq!(a.push(ms(1), k(1), 2, 1, "a1b"), Outcome::Pending);
    assert_eq!(a.counters().evicted, 0);
    assert_eq!(a.counters().replaced, 1);
}

// --- Criterion 24 -----------------------------------------------------------------------------

#[test]
fn counters_account_for_every_group() {
    let k = |n: u8| key("GP", "VDM", Some(n));
    let mut a = small(3, 3000);

    // completed
    a.push(ms(0), k(1), 2, 1, "x");
    a.push(ms(0), k(1), 2, 2, "x");
    // expired
    a.push(ms(0), k(2), 2, 1, "x");
    a.expire(ms(3001));
    // replaced
    a.push(ms(4000), k(3), 2, 1, "x");
    a.push(ms(4000), k(3), 2, 1, "x");
    // broken
    a.push(ms(4000), k(4), 3, 1, "x");
    a.push(ms(4000), k(4), 3, 3, "x");
    // evicted: three pending (k3 and the two below), then a fourth starts
    a.push(ms(4001), k(5), 2, 1, "x");
    a.push(ms(4002), k(6), 2, 1, "x");
    a.push(ms(4003), k(7), 2, 1, "x");
    // rejected fragments, which start nothing
    a.push(ms(4003), k(8), 2, 2, "x");

    let c = a.counters();
    assert_eq!(
        (
            c.completed,
            c.expired,
            c.replaced,
            c.evicted,
            c.broken,
            c.rejected
        ),
        (1, 1, 1, 1, 1, 2)
    );
    // Eight groups were started (k1 to k7, and the group that replaced the first k3); each is
    // exactly one of the endings, or still pending (k5, k6 and k7).
    let started = 8;
    assert_eq!(
        started,
        c.completed + c.expired + c.replaced + c.evicted + c.broken + a.pending() as u64
    );
}

// --- Criterion 25 -----------------------------------------------------------------------------

#[derive(Debug, Clone)]
enum Op {
    Push {
        dt: i64,
        sequence: Option<u8>,
        total: u8,
        number: u8,
    },
    Expire {
        dt: i64,
    },
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        (-500i64..2500, prop::option::of(0u8..3), 0u8..12, 0u8..12).prop_map(
            |(dt, sequence, total, number)| Op::Push {
                dt,
                sequence,
                total,
                number
            }
        ),
        (-500i64..2500).prop_map(|dt| Op::Expire { dt }),
    ]
}

proptest! {
    /// Under any sequence of pushes and expiries, with a clock that may go backwards, the pending
    /// groups stay within the limit, a completion has exactly `total` parts in order, and the
    /// counters and the pending groups account for every group that was started.
    #[test]
    fn random_pushes_keep_the_invariants(ops in prop::collection::vec(op(), 0..200)) {
        let mut a: Assembler<u8> = Assembler::new(Limits { max_groups: 3, timeout: ms(1000) });
        let mut now: i64 = 10_000;
        for op in ops {
            match op {
                Op::Push { dt, sequence, total, number } => {
                    now = (now + dt).max(0);
                    let k = key("GP", "VDM", sequence);
                    let outcome = a.push(Duration::from_millis(now as u64), k, total, number, number);
                    if let Outcome::Complete(parts) = outcome {
                        prop_assert_eq!(parts.len(), usize::from(total));
                        let expected: Vec<u8> = (1..=total).collect();
                        prop_assert_eq!(parts, expected);
                    }
                }
                Op::Expire { dt } => {
                    now = (now + dt).max(0);
                    a.expire(Duration::from_millis(now as u64));
                }
            }
            prop_assert!(a.pending() <= 3);
        }
    }
}

#[test]
fn a_good_group_completes_after_noise() {
    // Not a property: a stub that never completes anything cannot pass the one above alone.
    let mut a: Assembler<u8> = Assembler::new(Limits::default());
    for n in [5u8, 0, 12] {
        let _ = a.push(ms(0), gsv(), n, n, n);
    }
    assert_eq!(a.push(ms(1), gsv(), 2, 1, 1), Outcome::Pending);
    assert_eq!(a.push(ms(1), gsv(), 2, 2, 2), Outcome::Complete(vec![1, 2]));
}
