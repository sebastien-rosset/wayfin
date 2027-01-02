//! SPEC-0348: the area of a mobile aid as a guard zone.

use engine_api::{AidLine, Extent, ExtentPart};

use super::*;

/// An aid that has sent these parts, about the place `metres` north.
fn aid(parts: &[Extent], metres: f64, at: u64) -> Target {
    let mut target = ship(metres, 0.0, at);
    target.kind = Kind::AidToNavigation;
    target.motion = None;
    let extents = parts
        .iter()
        .map(|&extent| Group {
            value: ExtentPart {
                extent,
                position: Some(north(metres)),
            },
            source: SourceId::new("ais"),
            received: secs(at),
            quality: Quality::Good,
        })
        .collect();
    target.details = Arc::new(TargetDetails {
        extents,
        ..TargetDetails::default()
    });
    target
}

fn guarding() -> Watch {
    let mut watch = Watch::default();
    watch.assessor.set_limits(Limits {
        guard_radius: Some(100.0),
        ..Limits::default()
    });
    watch
}

const CIRCLE: Extent = Extent::Circle {
    radius: Some(300.0),
};

// SPEC-0348, criteria 1 and 4.
#[test]
fn the_area_of_an_aid_is_warned_of_while_the_boat_is_in_it() {
    let mut watch = guarding();
    watch.at(1, own(0.0), &[aid(&[CIRCLE], 200.0, 1)]);
    assert_eq!(watch.live(), [(AID_AREA.to_owned(), Condition::Active)]);
    watch.at(3, None, &[aid(&[CIRCLE], 200.0, 3)]);
    assert!(
        watch
            .live()
            .contains(&(AID_AREA.to_owned(), Condition::Unknown))
    );
    // Outside, it ends after half a minute.
    for t in 4..=40 {
        watch.at(t, own(0.0), &[aid(&[CIRCLE], 2000.0, t)]);
    }
    assert!(watch.live().iter().all(|(kind, _)| kind != AID_AREA));
}

// SPEC-0348, criteria 2 and 3.
#[test]
fn only_marked_areas_are_watched_and_only_with_the_guard_zone_on() {
    let swing = Extent::SwingCircle {
        radius: Some(300.0),
    };
    let structure = Extent::Structure {
        radius: Some(300.0),
        height: None,
    };
    let mut watch = guarding();
    watch.at(1, own(0.0), &[aid(&[swing, structure], 200.0, 1)]);
    assert_eq!(watch.live(), []);
    let mut off = Watch::default();
    off.at(1, own(0.0), &[aid(&[CIRCLE], 200.0, 1)]);
    assert_eq!(off.live(), []);
    // Turned off while it is live.
    watch.at(3, own(0.0), &[aid(&[CIRCLE], 200.0, 3)]);
    watch.assessor.set_limits(Limits::default());
    watch.at(5, own(0.0), &[aid(&[CIRCLE], 200.0, 5)]);
    assert_eq!(watch.live(), []);
}

/// Polygon corner `number` of four, at these metres north and east of the boat's place.
fn corner(number: u16, north_of: f64, east: f64) -> (Extent, Position) {
    let place = Position::from_degrees(45.0 + north_of / NORTH, 7.0 + east / 78_800.0).unwrap();
    (Extent::PolygonCorner { number, lines: 5 }, place)
}

/// The square about the boat, with its corners placed one by one.
fn square(corners: &[u16], at: u64) -> Target {
    let mut all = vec![
        corner(1, -200.0, -200.0),
        corner(2, 200.0, -200.0),
        corner(3, 200.0, 200.0),
        corner(4, -200.0, 200.0),
        corner(0, -200.0, -200.0),
    ];
    all.retain(|(extent, _)| {
        matches!(extent, Extent::PolygonCorner { number, .. } if corners.contains(number))
    });
    let mut target = aid(&[], 0.0, at);
    target.details = Arc::new(TargetDetails {
        extents: all
            .into_iter()
            .map(|(extent, position)| Group {
                value: ExtentPart {
                    extent,
                    position: Some(position),
                },
                source: SourceId::new("ais"),
                received: secs(at),
                quality: Quality::Good,
            })
            .collect(),
        ..TargetDetails::default()
    });
    target
}

// SPEC-0348, criteria 1 and 3.
#[test]
fn a_closed_polygon_is_watched_and_an_open_line_is_not() {
    let mut watch = guarding();
    watch.at(1, own(0.0), &[square(&[1, 2, 3], 1)]);
    assert_eq!(watch.live(), []);
    watch.at(3, own(0.0), &[square(&[0, 1, 2, 3, 4], 3)]);
    assert_eq!(watch.live(), [(AID_AREA.to_owned(), Condition::Active)]);
}

// SPEC-0348, criterion 4: an area that can no longer be built does not say the boat has left.
#[test]
fn an_area_that_has_lost_a_part_is_unknown_and_does_not_end() {
    let mut watch = guarding();
    watch.at(1, own(0.0), &[square(&[0, 1, 2, 3, 4], 1)]);
    for t in 2..=60 {
        watch.at(t, own(0.0), &[square(&[1, 2, 3], t)]);
    }
    assert_eq!(watch.live(), [(AID_AREA.to_owned(), Condition::Unknown)]);
}

// SPEC-0348, criterion 1: a sector, from north clockwise to east of its centre.
#[test]
fn a_sector_is_watched_on_its_side_only() {
    let side = |kind, degrees: f64| Extent::Line {
        kind,
        bearing: Angle::from_degrees(degrees),
        length: Some(300.0),
    };
    let parts = [
        side(AidLine::SectorSide, 135.0),
        side(AidLine::FromPosition, 225.0),
    ];
    // The centre north of the boat, whose bearing from it is south, is within.
    let mut watch = guarding();
    watch.at(1, own(0.0), &[aid(&parts, 100.0, 1)]);
    assert_eq!(watch.live(), [(AID_AREA.to_owned(), Condition::Active)]);
    // The centre south of it, whose bearing to the boat is north, is not.
    let mut watch = guarding();
    watch.at(1, own(0.0), &[aid(&parts, -100.0, 1)]);
    assert_eq!(watch.live(), []);
}
