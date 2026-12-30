#![allow(dead_code, clippy::expect_used)]

use std::path::PathBuf;

use engine_api::{Leg, Route, RoutePoint, Waypoint};
use geodesy::Position;

pub fn directory(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("library-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).expect("directory");
    path
}

fn at(latitude: f64, longitude: f64) -> Position {
    Position::from_degrees(latitude, longitude).expect("position")
}

pub fn waypoint(name: &str, latitude: f64, longitude: f64) -> Waypoint {
    Waypoint {
        extras: Default::default(),
        name: name.to_owned(),
        position: at(latitude, longitude),
        note: String::new(),
    }
}

pub fn route(name: &str, points: &[(f64, f64)]) -> Route {
    Route {
        profile: None,
        extras: Default::default(),
        name: name.to_owned(),
        note: String::new(),
        points: points
            .iter()
            .map(|&(latitude, longitude)| RoutePoint {
                extras: Default::default(),
                position: at(latitude, longitude),
                name: String::new(),
                waypoint: None,
                leg: Leg::default(),
                margins: None,
            })
            .collect(),
    }
}
