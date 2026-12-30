//! SPEC-0203, criterion 14: the margins of a leg as text, in a file and when a route is checked.

use engine_api::{Fit, Id, Leg, Route, RoutePoint, Saved, Simplify};

use super::*;
use crate::gpx::{Item, read, write};
use crate::library::{check_route, simplified};

const EVERY: [FindingKind; 12] = [
    FindingKind::Land,
    FindingKind::Shallow { depth: -0.5 },
    FindingKind::UnknownDepth,
    FindingKind::Unsurveyed,
    FindingKind::Structure,
    FindingKind::Mark,
    FindingKind::OverheadTooLow {
        clearance: Some(12.5),
    },
    FindingKind::OverheadTooLow { clearance: None },
    FindingKind::EntryProhibited,
    FindingKind::AgainstLane,
    FindingKind::NoCoverage,
    FindingKind::CoarseChart,
];

fn place(longitude: f64) -> Position {
    Position::from_degrees(37.5, longitude).unwrap()
}

fn margins(set: LegSet) -> LegMargins {
    let warnings = EVERY
        .into_iter()
        .map(|kind| LegWarning {
            kind,
            position: place(-122.25),
            distance: Distance::from_metres(12.5),
        })
        .collect();
    LegMargins { set, warnings }
}

fn route(of: [Option<LegMargins>; 3]) -> Route {
    let points = of
        .into_iter()
        .zip([-122.3, -122.2, -122.1])
        .map(|(margins, longitude)| RoutePoint {
            extras: Default::default(),
            position: place(longitude),
            name: String::new(),
            waypoint: None,
            leg: Leg::default(),
            margins,
        })
        .collect();
    Route {
        profile: None,
        extras: Default::default(),
        name: "Out".to_owned(),
        note: String::new(),
        points,
    }
}

#[test]
fn every_set_and_kind_is_read_back() {
    for set in [LegSet::Passage, LegSet::BelowMinimum, LegSet::CloseQuarters] {
        assert_eq!(set_named(set_name(set)), Some(set));
        let kept = margins(set);
        assert_eq!(decode(&encode(&kept)), Some(kept));
    }
    let bare = LegMargins {
        set: LegSet::Passage,
        warnings: Vec::new(),
    };
    assert_eq!(encode(&bare), "passage");
    assert_eq!(decode("passage"), Some(bare));
}

#[test]
fn a_kind_that_does_not_block_is_not_kept() {
    for kind in [FindingKind::Restricted, FindingKind::LowQuality] {
        assert_eq!(kind_name(&kind), None);
    }
}

#[test]
fn text_that_was_not_written_so_is_refused() {
    for text in [
        "",
        "wide",
        "passage;",
        "passage;land",
        "passage;land,,37,-122",
        "passage;reef,,37,-122,1",
        "passage;shallow,,37,-122,1",
        "passage;shallow,deep,37,-122,1",
        "passage;shallow,NaN,37,-122,1",
        "passage;land,2,37,-122,1",
        "passage;land,,91,-122,1",
        "passage;land,,37,181,1",
        "passage;land,,37,-122,-1",
        "passage;land,,37,-122,inf",
        "passage;land,,37,-122,1,2",
    ] {
        assert_eq!(decode(text), None, "{text}");
    }
    assert!(decode("passage;land,,37,180,0").is_some());
}

#[test]
fn a_gpx_file_keeps_them() {
    let kept = route([
        None,
        Some(margins(LegSet::CloseQuarters)),
        Some(margins(LegSet::Passage)),
    ]);
    let item = Item {
        id: None,
        data: kept.clone(),
    };
    let found = read(write(&[], &[item]).as_bytes()).unwrap();
    assert_eq!(found.routes.first().map(|item| &item.data), Some(&kept));
}

#[test]
fn a_gpx_route_whose_margins_cannot_be_read_is_not_taken() {
    let of = |inside: &str| {
        let file = format!(
            r#"<gpx version="1.1" xmlns="http://www.topografix.com/GPX/1/1" xmlns:x="{}"><rte><name>Out</name><rtept lat="1" lon="1"/><rtept lat="2" lon="2"><extensions>{inside}</extensions></rtept></rte></gpx>"#,
            crate::gpx::NAMESPACE
        );
        read(file.as_bytes()).unwrap().routes.len()
    };
    let warning = r#"<x:warning kind="land" lat="1.5" lon="1.5" distance="3"/>"#;
    assert_eq!(
        of(&format!(
            r#"<x:margins set="passage">{warning}</x:margins>"#
        )),
        1
    );
    assert_eq!(of(r#"<x:margins set="wide"/>"#), 0);
    assert_eq!(of(r#"<x:margins/>"#), 0);
    let bad = r#"<x:warning kind="reef" lat="1.5" lon="1.5" distance="3"/>"#;
    assert_eq!(
        of(&format!(r#"<x:margins set="passage">{bad}</x:margins>"#)),
        0
    );
    let many = warning.repeat(MAX_FINDINGS);
    assert_eq!(
        of(&format!(r#"<x:margins set="passage">{many}</x:margins>"#)),
        1
    );
    let over = warning.repeat(MAX_FINDINGS + 1);
    assert_eq!(
        of(&format!(r#"<x:margins set="passage">{over}</x:margins>"#)),
        0
    );
}

#[test]
fn a_route_is_saved_only_with_margins_that_can_be_kept() {
    let passage = || Some(margins(LegSet::Passage));
    assert!(check_route(&route([None, passage(), None])).is_ok());
    assert!(check_route(&route([passage(), None, None])).is_err());
    let with = |kind, distance| {
        let mut kept = margins(LegSet::Passage);
        kept.warnings = vec![LegWarning {
            kind,
            position: place(-122.2),
            distance: Distance::from_metres(distance),
        }];
        check_route(&route([None, Some(kept), None])).is_ok()
    };
    assert!(with(FindingKind::Land, 0.0));
    assert!(!with(FindingKind::Land, -1.0));
    assert!(!with(FindingKind::Land, f64::INFINITY));
    assert!(!with(FindingKind::Restricted, 1.0));
    assert!(!with(FindingKind::Shallow { depth: f64::NAN }, 1.0));
    // The most of one check over the whole route.
    let many = |count: usize| {
        let mut kept = margins(LegSet::Passage);
        kept.warnings = vec![kept.warnings[0].clone(); count];
        let mut one = margins(LegSet::Passage);
        one.warnings.truncate(1);
        check_route(&route([None, Some(kept), Some(one)])).is_ok()
    };
    assert!(many(MAX_FINDINGS - 1));
    assert!(!many(MAX_FINDINGS));
}

#[test]
fn a_leg_that_simplifying_changes_loses_its_margins() {
    let passage = || Some(margins(LegSet::Passage));
    let mut data = route([None, passage(), passage()]);
    let mut fourth = data.points[2].clone();
    fourth.position = place(-122.0);
    data.points.push(fourth);
    let saved = Saved {
        id: Id::parse(&"a".repeat(32)).unwrap(),
        revision: 1,
        data,
    };
    // The third point is on the line from the second to the fourth.
    let found = simplified(
        &saved,
        &Simplify {
            fit: Fit::Within(1_000.0),
            keep: vec![1],
            keep_named: false,
            marks: Vec::new(),
        },
    )
    .unwrap();
    assert_eq!(found.kept, [0, 1, 3]);
    let kept: Vec<_> = found
        .route
        .points
        .iter()
        .map(|p| p.margins.clone())
        .collect();
    assert_eq!(kept, [None, passage(), None]);
}

#[test]
fn only_the_engines_own_margins_of_a_point_are_read() {
    let of = |route: &str, point: &str| {
        let file = format!(
            r#"<gpx version="1.1" xmlns="http://www.topografix.com/GPX/1/1" xmlns:x="{}" xmlns:o="urn:other"><rte><name>Out</name><extensions>{route}</extensions><rtept lat="1" lon="1"/><rtept lat="2" lon="2"><extensions>{point}</extensions></rtept></rte></gpx>"#,
            crate::gpx::NAMESPACE
        );
        read(file.as_bytes()).unwrap()
    };
    let margins = |found: &crate::gpx::Document| found.routes[0].data.points[1].margins.clone();
    // Another program's elements of the same names, and ours where they mean nothing.
    for (route, point) in [
        ("", r#"<o:margins set="passage"/>"#),
        (r#"<x:margins set="passage"/>"#, ""),
    ] {
        let found = of(route, point);
        assert_eq!(
            (margins(&found), found.dropped),
            (None, 1),
            "{route}{point}"
        );
    }
    let other = r#"<x:margins set="passage"><o:warning kind="reef"/></x:margins>"#;
    let kept = margins(&of("", other)).unwrap();
    assert_eq!(kept.warnings, []);
    // One warning too many is refused as it is read, before the route is made.
    let many =
        r#"<x:warning kind="land" lat="1.5" lon="1.5" distance="3"/>"#.repeat(MAX_FINDINGS + 1);
    let found = of(
        "",
        &format!(r#"<x:margins set="passage">{many}</x:margins>"#),
    );
    assert!(
        found.skipped[0].contains("a leg's warnings cannot be read"),
        "{:?}",
        found.skipped
    );
}
