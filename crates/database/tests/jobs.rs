//! SPEC-0263 and SPEC-0268: the stored jobs, as the engine's queue uses them.

#![allow(clippy::expect_used)]

use std::path::PathBuf;

use database::jobs::{Jobs, New, RUNNING, WAITING};

struct Directory(PathBuf);

impl Directory {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("jobs-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("directory");
        Self(path)
    }

    fn open(&self) -> Jobs {
        Jobs::open(&self.0).expect("open")
    }
}

impl Drop for Directory {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A job of priority 0 that runs once, when the policy says.
fn plain(request: &str) -> New<'_> {
    New {
        request,
        priority: 0,
        not_before: None,
        every: None,
        regardless: false,
        local: None,
    }
}

fn states(jobs: &Jobs) -> Vec<(i64, i64)> {
    let all = jobs.all().expect("jobs");
    all.iter().map(|job| (job.id, job.state)).collect()
}

// SPEC-0263, criteria 1, 5 and 12
#[test]
fn jobs_are_listed_replaced_and_removed() {
    let data = Directory::new("listed");
    let mut jobs = data.open();
    let first = jobs.add(&plain("a")).expect("added");
    let second = jobs.add(&plain("b")).expect("added");
    assert_eq!(states(&data.open()), [(first, WAITING), (second, WAITING)]);
    let third = jobs
        .replace(first, &plain("c"))
        .expect("replaced")
        .expect("there");
    assert_eq!(states(&jobs), [(second, WAITING), (third, WAITING)]);
    assert_eq!(jobs.replace(first, &plain("d")).expect("asked"), None);
    assert!(jobs.remove(second).expect("removed"));
    assert!(!jobs.remove(second).expect("asked"));
    assert_eq!(states(&jobs), [(third, WAITING)]);
}

// SPEC-0264, criterion 1
#[test]
fn the_policy_is_what_was_last_set() {
    let data = Directory::new("policy");
    let mut jobs = data.open();
    assert_eq!(jobs.policy().expect("read"), None);
    jobs.set_policy("one").expect("set");
    jobs.set_policy("two").expect("set");
    assert_eq!(data.open().policy().expect("read").as_deref(), Some("two"));
}

// SPEC-0263, criteria 4 and 8; SPEC-0268, criterion 4
#[test]
fn each_claim_is_a_turn_and_only_what_nobody_holds_is_recovered() {
    let data = Directory::new("claimed");
    let mut jobs = data.open();
    let id = jobs.add(&plain("a")).expect("added");
    let claim = |jobs: &mut Jobs| jobs.claim(0, |_, _| true).expect("asked").expect("due");
    let first = claim(&mut jobs);
    assert_eq!((first.id, first.state), (id, RUNNING));
    jobs.recover(|held| held == id).expect("recovered");
    assert_eq!(states(&jobs), [(id, RUNNING)]);
    jobs.recover(|_| false).expect("recovered");
    assert_eq!(states(&jobs), [(id, WAITING)]);
    assert_eq!(claim(&mut jobs).turn, first.turn + 1);
}

// SPEC-0264, criterion 6: a job stopped by a policy is not claimed on an older one.
#[test]
fn a_claim_is_given_the_policy_of_its_own_moment() {
    let data = Directory::new("claimed-policy");
    let mut jobs = data.open();
    jobs.add(&plain("a")).expect("added");
    data.open().set_policy("now").expect("set");
    let claimed = jobs.claim(0, |_, policy| policy == Some("now"));
    assert!(claimed.expect("asked").is_some());
}
