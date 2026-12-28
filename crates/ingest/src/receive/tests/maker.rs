//! SPEC-0183, criteria 1, 3 and 5: what the sentences of a maker say.

use std::time::Duration;

use engine_api::{Content, Value};

use super::{origin, sentence};
use crate::receive::{Received, Sentences};

/// The values a line gives, by path; `None` for one that is not live.
fn values(lines: &mut Sentences, seconds: u64, body: &str) -> Vec<(String, Option<f64>)> {
    let said = match lines.receive(Duration::from_secs(seconds), sentence(body).as_bytes()) {
        Ok(Received::Values(said)) => said,
        _ => return Vec::new(),
    };
    said.into_iter()
        .filter_map(|s| match s.content {
            Content::Value {
                path,
                value: Value::Number(v),
                ..
            } => Some((path.as_str().to_owned(), Some(v))),
            Content::NoValidData { path, .. } => Some((path.as_str().to_owned(), None)),
            _ => None,
        })
        .collect()
}

const ATTITUDE: &str = "PSXN,23,0.30,-0.97,298.57,0.13";

/// Which values of a `23` are void after a `20` with these codes: height, heading, attitude.
fn void_after(codes: &str, later: u64) -> Vec<String> {
    let mut lines = Sentences::new(origin());
    values(&mut lines, 0, &format!("PSXN,20,0,{codes}"));
    values(&mut lines, later, ATTITUDE)
        .into_iter()
        .filter(|(_, value)| value.is_none())
        .map(|(path, _)| path)
        .collect()
}

#[test]
fn an_invalid_quality_voids_what_it_covers() {
    assert_eq!(void_after("2,0,0", 1), ["environment.heave"]);
    assert_eq!(void_after("0,2,0", 5), ["navigation.headingTrue"]);
    assert_eq!(
        void_after("0,0,2", 1),
        ["navigation.attitude.pitch", "navigation.attitude.roll"]
    );
    assert!(void_after("1,1,1", 1).is_empty());
    // Heard too long ago.
    assert!(void_after("2,2,2", 6).is_empty());
}

#[test]
fn an_optimum_angle_past_180_is_to_port() {
    let said = values(&mut Sentences::new(origin()), 0, "PNKEP,03,320.0,55.2,67.1");
    let [(path, Some(angle))] = said.as_slice() else {
        panic!("{said:?}");
    };
    assert_eq!(path, "performance.targetAngle");
    assert!((angle - (-40.0_f64).to_radians()).abs() < 1e-9, "{angle}");
}

// Criterion 5: what has no stated sign or reference is not used.
#[test]
fn what_is_not_used_changes_nothing() {
    let mut lines = Sentences::new(origin());
    for body in ["PRDID,-10.37,2.34,230.34", "PFEC,GPatt,298.5,+01.2,-03.4"] {
        let paths: Vec<String> = values(&mut lines, 0, body)
            .into_iter()
            .map(|v| v.0)
            .collect();
        assert_eq!(paths, ["navigation.headingTrue"], "{body}");
    }
    assert!(values(&mut lines, 0, "PFEC,GPhve,00.125,A").is_empty());
}
