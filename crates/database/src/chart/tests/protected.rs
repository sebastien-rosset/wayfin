//! SPEC-0218, criteria 3 and 7: what the store keeps of a protected cell, and what it says once
//! the permit has ended.

use std::time::{SystemTime, UNIX_EPOCH};

use super::*;

/// Today, as days since 1970-01-01.
fn today() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    since.as_secs() / 86_400
}

fn permit(server: &str, expires: (u16, u8, u8)) -> Protection {
    Protection {
        server: server.to_owned(),
        expires,
    }
}

#[test]
fn a_day_number_is_the_date_of_the_calendar() {
    // SPEC-0218, criterion 7.
    for (days, date) in [
        (0, (1970, 1, 1)),
        (59, (1970, 3, 1)),
        (364, (1970, 12, 31)),
        (365, (1971, 1, 1)),
        (11_016, (2000, 2, 29)),
        (11_017, (2000, 3, 1)),
        (20_817, (2026, 12, 30)),
        (47_540, (2100, 2, 28)),
        (47_541, (2100, 3, 1)),
        (157_113, (2400, 2, 29)),
    ] {
        assert_eq!(civil(days), date, "{days}");
    }
}

#[test]
fn a_day_is_counted_from_today() {
    // SPEC-0218, criterion 7.
    for days in [0, 1, 30] {
        let before = today();
        let found = day_after(days);
        let after = today();
        assert!(
            [civil(before + days), civil(after + days)].contains(&found),
            "{days}: {found:?}"
        );
    }
}

#[test]
fn a_cell_is_behind_from_the_day_after_its_permit_ends() {
    // SPEC-0218, criterion 7.
    let dir = Dir::new();
    let mut charts = dir.open();
    let last = permit("PM", civil(today()));
    charts
        .add_protected(&cell("A", 1, 2), &Sources::new(), &last)
        .unwrap();
    assert_eq!(charts.cells().unwrap()[0].behind, None);
    assert_eq!(charts.reported("A").unwrap().unwrap().behind, None);
    let ended = permit("PM", civil(today() - 1));
    assert!(charts.set_permit("A", &ended).unwrap());
    let behind = Some(Behind {
        next: 3,
        why: Staleness::PermitExpired,
    });
    assert_eq!(charts.cells().unwrap()[0].behind, behind);
    assert_eq!(charts.reported("A").unwrap().unwrap().behind, behind);
    // What the store keeps does not say it: a later permit ends it.
    assert_eq!(charts.header("A").unwrap().unwrap().behind, None);
    assert_eq!(charts.reported("B").unwrap(), None);
    // Something else that is known to be missing says more.
    let missing = Behind {
        next: 3,
        why: Staleness::Missing,
    };
    charts.mark_behind("A", missing, 3).unwrap();
    assert_eq!(charts.reported("A").unwrap().unwrap().behind, Some(missing));
}

#[test]
fn only_a_protected_cell_has_a_permit() {
    // SPEC-0218, criterion 3.
    let dir = Dir::new();
    let mut charts = dir.open();
    let first = permit("PM", (9999, 12, 30));
    let second = permit("GB", (9999, 12, 31));
    charts.add(&cell("A", 1, 0), &Sources::new()).unwrap();
    assert_eq!(charts.protection("A").unwrap(), None);
    assert!(!charts.set_permit("A", &first).unwrap());
    assert!(!charts.set_permit("B", &first).unwrap());
    assert_eq!(charts.protection("A").unwrap(), None);
    charts
        .add_protected(&cell("A", 1, 1), &Sources::new(), &first)
        .unwrap();
    assert_eq!(charts.protection("A").unwrap(), Some(first));
    assert!(charts.set_permit("A", &second).unwrap());
    assert_eq!(charts.protection("A").unwrap(), Some(second));
    // A plain cell that takes its place is not protected.
    charts.add(&cell("A", 1, 2), &Sources::new()).unwrap();
    assert_eq!(charts.protection("A").unwrap(), None);
}
