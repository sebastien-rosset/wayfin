//! SPEC-0187, criteria 1, 4 to 8 and 10.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use chart::model::{
    Attribute, Code, Edge, EdgeUse, Feature, FeatureId, Geometry, Node, Quality, Sounding,
    SoundingGroup, Staleness, Value, Values,
};
use chart::pieces::{EdgeRef, Point, Shape, pieces, qualities};
use geodesy::Position;

use super::*;
use engine_api::{Area, ChartSigning, RasterChart};

struct Dir(PathBuf);

impl Dir {
    fn new() -> Self {
        static MADE: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "charts-{}-{}",
            std::process::id(),
            MADE.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn open(&self) -> Charts {
        Charts::open(&self.0).unwrap()
    }

    fn sql(&self, sql: &str) {
        Connection::open(self.0.join(FILE))
            .unwrap()
            .execute_batch(sql)
            .unwrap();
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn at(longitude: f64, latitude: f64) -> Position {
    Position::from_degrees(latitude, longitude).unwrap()
}

fn header(name: &str, edition: u32, update: u32) -> Header {
    Header {
        name: name.into(),
        agency: 550,
        edition,
        update,
        issued: (2026, 12, 1),
        behind: None,
        usage: Value::Given(5),
        scale: Value::Unknown,
        vertical_datum: Value::Absent,
        sounding_datum: Value::Given(12),
        signing: ChartSigning::NotSigned,
    }
}

fn feature(number: u32, class: Class, geometry: Geometry) -> Feature {
    let values = Values {
        depth_from: Value::Given(f64::from(number)),
        ..Values::default()
    };
    Feature {
        id: FeatureId {
            agency: 550,
            number,
            subdivision: 1,
        },
        class,
        source: Code::Number(42),
        name: "".into(),
        geometry,
        values,
        attributes: vec![Attribute {
            code: Code::Number(116),
            text: "name".into(),
            national: false,
        }],
        written: Vec::new(),
        links: Vec::new(),
    }
}

/// An area of one degree from (`x`, 10), a point at its corner, soundings inside it and a
/// feature that is nowhere.
fn cell_at(header: Header, x: f64) -> Cell {
    let node = |position| Node {
        position,
        quality: Quality::default(),
    };
    let edge = Edge {
        start: 0,
        end: 0,
        between: vec![at(x + 1.0, 10.0), at(x + 1.0, 11.0), at(x, 11.0)],
        quality: Quality {
            position: Value::Given(4),
            accuracy: Value::Absent,
        },
    };
    let ring = vec![EdgeUse {
        edge: 0,
        reversed: false,
        data_limit: false,
        masked: false,
    }];
    let soundings = SoundingGroup {
        soundings: vec![Sounding {
            position: at(x + 0.5, 10.5),
            depth: 3.25,
        }],
        quality: Quality::default(),
    };
    Cell::new(
        header,
        vec![node(at(x, 10.0))],
        vec![edge],
        vec![soundings],
        vec![
            feature(
                1,
                Class::DepthArea,
                Geometry::Area {
                    outer: ring,
                    holes: Vec::new(),
                },
            ),
            feature(2, Class::Wreck, Geometry::Point(0)),
            feature(3, Class::Soundings, Geometry::Soundings(vec![0])),
            feature(4, Class::Other, Geometry::None),
        ],
    )
    .unwrap()
}

fn cell(name: &str, edition: u32, update: u32) -> Cell {
    cell_at(header(name, edition, update), 20.0)
}

fn area(south: f64, north: f64, west: f64, east: f64) -> Area {
    Area {
        south,
        north,
        west,
        east,
    }
}

fn places(found: &[Found]) -> Vec<(&str, usize)> {
    found.iter().map(|f| (f.cell.as_str(), f.place)).collect()
}

fn everywhere() -> Area {
    area(-90.0, 90.0, -180.0, 180.0)
}

#[test]
fn a_cell_comes_back_as_it_was_added() {
    let dir = Dir::new();
    let mut charts = dir.open();
    let added = cell("A", 2, 3);
    assert_eq!(charts.add(&added, &Sources::new()).unwrap(), Added::New);
    drop(charts);
    let charts = dir.open();
    assert_eq!(charts.cells().unwrap(), [added.header().clone()]);
    assert_eq!(charts.header("A").unwrap().as_ref(), Some(added.header()));
    assert_eq!(charts.header("B").unwrap(), None);
    let area = charts.feature("A", 0).unwrap().unwrap();
    let corners = [(20.0, 10.0), (21.0, 10.0), (21.0, 11.0), (20.0, 11.0)];
    let corners = corners.map(|(x, y)| Point::new(at(x, y))).to_vec();
    assert_eq!(area.pieces[0].shape, Shape::Area(vec![corners]));
    for (place, feature) in added.features().iter().enumerate() {
        let got = charts.feature("A", place).unwrap().unwrap();
        assert_eq!(got.class, feature.class);
        assert_eq!(got.pieces, pieces(&added, feature));
        assert_eq!(
            got.record,
            Record {
                id: feature.id,
                source: feature.source.clone(),
                name: "".into(),
                values: feature.values.clone(),
                attributes: feature.attributes.clone(),
                written: Vec::new(),
                links: feature.links.clone(),
                qualities: qualities(&added, feature),
            }
        );
    }
    assert_eq!(charts.feature("A", 4).unwrap(), None);
    assert_eq!(charts.feature("B", 0).unwrap(), None);
}

#[test]
fn find_gives_what_is_in_the_area_in_order() {
    let dir = Dir::new();
    let mut charts = dir.open();
    charts.add(&cell("B", 1, 0), &Sources::new()).unwrap();
    charts.add(&cell("A", 1, 0), &Sources::new()).unwrap();
    charts
        .add(&cell_at(header("C", 1, 0), 40.0), &Sources::new())
        .unwrap();
    let inside = charts.find(&area(10.4, 10.6, 20.4, 20.6), None).unwrap();
    // The area's box holds the place; the corner point's does not.
    assert_eq!(places(&inside), [("A", 0), ("A", 2), ("B", 0), ("B", 2)]);
    assert!(
        inside[1]
            .pieces
            .iter()
            .all(|p| matches!(p.shape, Shape::Soundings(_)))
    );
    let wrecks = charts.find(&everywhere(), Some(&[Class::Wreck])).unwrap();
    assert_eq!(places(&wrecks), [("A", 1), ("B", 1), ("C", 1)]);
    // The edges of the area belong to it, and so do those of a box.
    let touching = charts.find(&area(9.0, 10.0, 19.0, 20.0), Some(&[Class::Wreck]));
    assert_eq!(places(&touching.unwrap()), [("A", 1), ("B", 1)]);
    assert!(
        charts
            .find(&area(0.0, 9.9, 0.0, 50.0), None)
            .unwrap()
            .is_empty()
    );
    assert!(matches!(
        charts.find(&area(1.0, 0.0, 0.0, 1.0), None),
        Err(ChartError::BadArea)
    ));
}

#[test]
fn an_area_across_180_degrees_finds_both_sides() {
    let dir = Dir::new();
    let mut charts = dir.open();
    charts
        .add(&cell_at(header("EAST", 1, 0), 178.0), &Sources::new())
        .unwrap();
    charts
        .add(&cell_at(header("WEST", 1, 0), -179.0), &Sources::new())
        .unwrap();
    charts
        .add(&cell_at(header("OVER", 1, 0), 179.5), &Sources::new())
        .unwrap();
    let found = charts
        .find(&area(10.0, 11.0, 178.5, -178.5), Some(&[Class::DepthArea]))
        .unwrap();
    assert_eq!(places(&found), [("EAST", 0), ("OVER", 0), ("WEST", 0)]);
    assert_eq!(found[1].pieces.len(), 2);
    // Only the far side of the cell that lies across it.
    let found = charts
        .find(&area(10.0, 11.0, -179.9, -179.6), Some(&[Class::DepthArea]))
        .unwrap();
    assert_eq!(places(&found), [("OVER", 0)]);
    assert_eq!(found[0].pieces.len(), 1);
    // A wreck on the meridian is found from either side.
    charts
        .add(&cell_at(header("LINE", 1, 0), 180.0), &Sources::new())
        .unwrap();
    for (west, east) in [(179.0, 180.0), (-180.0, -179.9)] {
        let found = charts.find(&area(10.0, 10.0, west, east), Some(&[Class::Wreck]));
        assert!(places(&found.unwrap()).contains(&("LINE", 1)));
    }
}

#[test]
fn a_newer_or_equal_cell_replaces_and_an_older_one_does_not() {
    let dir = Dir::new();
    let mut charts = dir.open();
    charts.add(&cell("A", 2, 3), &Sources::new()).unwrap();
    for (edition, update) in [(2, 3), (2, 4), (3, 0)] {
        let newer = cell("A", edition, update);
        assert_eq!(
            charts.add(&newer, &Sources::new()).unwrap(),
            Added::Replaced
        );
        assert_eq!(charts.cells().unwrap(), [newer.header().clone()]);
    }
    assert_eq!(charts.find(&everywhere(), None).unwrap().len(), 3);
    for (edition, update) in [(2, 9), (1, 0)] {
        let older = cell_at(header("A", edition, update), 40.0);
        assert_eq!(
            charts.add(&older, &Sources::new()).unwrap(),
            Added::Older { marked: false }
        );
    }
    assert_eq!(charts.header("A").unwrap(), Some(header("A", 3, 0)));
    let mut other = header("A", 9, 0);
    other.agency = 540;
    assert!(matches!(
        charts.add(&cell_at(other, 20.0), &Sources::new()),
        Err(ChartError::OtherAgency)
    ));
}

#[test]
fn what_an_older_cell_says_is_missing_marks_the_stored_one() {
    let dir = Dir::new();
    let mut charts = dir.open();
    charts.add(&cell("A", 2, 3), &Sources::new()).unwrap();
    let behind = |update, next, why| {
        let mut h = header("A", 2, update);
        h.behind = Some(Behind { next, why });
        cell_at(h, 20.0)
    };
    // The stored cell holds update 3.
    let got = charts
        .add(&behind(2, 3, Staleness::Damaged), &Sources::new())
        .unwrap();
    assert_eq!(got, Added::Older { marked: false });
    assert_eq!(charts.header("A").unwrap().unwrap().behind, None);
    // Update 4 is one the stored cell does not hold.
    let got = charts
        .add(&behind(2, 4, Staleness::Missing), &Sources::new())
        .unwrap();
    assert_eq!(got, Added::Older { marked: true });
    let got = charts
        .add(&behind(1, 5, Staleness::Damaged), &Sources::new())
        .unwrap();
    assert_eq!(got, Added::Older { marked: true });
    let stored = charts.header("A").unwrap().unwrap();
    assert_eq!((stored.update, stored.behind.map(|b| b.next)), (3, Some(5)));
    let got = charts
        .add(&behind(0, 1, Staleness::NewEdition), &Sources::new())
        .unwrap();
    assert_eq!(got, Added::Older { marked: true });
    let stored = charts.header("A").unwrap().unwrap();
    assert_eq!(stored.behind.map(|b| b.why), Some(Staleness::NewEdition));
}

#[test]
fn a_mark_is_cleared_by_a_good_copy_but_not_the_news_of_a_new_edition() {
    let dir = Dir::new();
    let mut charts = dir.open();
    charts.add(&cell("A", 2, 3), &Sources::new()).unwrap();
    let mark = |why| Behind { next: 4, why };
    for why in [
        Staleness::Missing,
        Staleness::Sequence,
        Staleness::Checksum,
        Staleness::Damaged,
        Staleness::OtherCell,
    ] {
        assert!(charts.mark_behind("A", mark(why), 3).unwrap());
        assert_eq!(charts.header("A").unwrap().unwrap().behind, Some(mark(why)));
        charts.add(&cell("A", 2, 3), &Sources::new()).unwrap();
        assert_eq!(charts.header("A").unwrap().unwrap().behind, None);
    }
    charts
        .mark_behind("A", mark(Staleness::NewEdition), 3)
        .unwrap();
    charts.add(&cell("A", 2, 3), &Sources::new()).unwrap();
    assert_eq!(
        charts.header("A").unwrap().unwrap().behind,
        Some(mark(Staleness::NewEdition))
    );
    charts.add(&cell("A", 3, 0), &Sources::new()).unwrap();
    assert_eq!(charts.header("A").unwrap().unwrap().behind, None);
    assert!(
        !charts
            .mark_behind("B", mark(Staleness::Damaged), 3)
            .unwrap()
    );
}

/// SPEC-0272, criterion 2.
#[test]
fn a_removed_cell_leaves_nothing() {
    let dir = Dir::new();
    let mut charts = dir.open();
    charts.add(&cell("A", 1, 0), &Sources::new()).unwrap();
    charts.add(&cell("B", 1, 0), &Sources::new()).unwrap();
    assert!(charts.remove("A").unwrap());
    assert!(!charts.remove("A").unwrap());
    assert_eq!(charts.find(&everywhere(), None).unwrap().len(), 3);
    assert!(charts.remove("B").unwrap());
    let connection = Connection::open(dir.0.join(FILE)).unwrap();
    for table in ["cell", "feature", "piece", "box", "edge", "boundary"] {
        let rows: i64 = connection
            .query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
            .unwrap();
        assert_eq!(rows, 0, "{table}");
    }
}

/// SPEC-0272, criterion 1.
#[test]
fn the_edges_of_a_cell_are_kept_once_with_who_runs_along_them() {
    let dir = Dir::new();
    let mut charts = dir.open();
    charts.add(&cell("A", 1, 0), &Sources::new()).unwrap();
    charts.add(&cell("A", 2, 0), &Sources::new()).unwrap();
    let whole = charts.whole_cell("A").unwrap().unwrap();
    assert_eq!(places(&whole.features).len(), 4);
    let used = EdgeRef {
        edge: 0,
        reversed: false,
        data_limit: false,
        masked: false,
    };
    assert_eq!(
        whole.topology.features,
        [(0, vec![vec![used]])].into_iter().collect()
    );
    let corners = [(20.0, 10.0), (21.0, 10.0), (21.0, 11.0), (20.0, 11.0)];
    let mut line = corners.map(|(x, y)| Point::new(at(x, y))).to_vec();
    line.push(line[0]);
    assert_eq!(whole.topology.edges, [(0, line)].into_iter().collect());
    // SPEC-0296, criterion 1: the edge of the cell says its position is approximate.
    assert_eq!(whole.topology.positions, [(0, 4)].into_iter().collect());
    dir.sql("UPDATE edge SET position = NULL");
    let whole = charts.whole_cell("A").unwrap().unwrap();
    assert!(whole.topology.positions.is_empty());
    assert_eq!(charts.whole_cell("B").unwrap(), None);
    dir.sql("UPDATE boundary SET runs = x'01'");
    assert!(charts.whole_cell("A").is_err());
}

#[test]
fn a_cell_that_fails_half_way_leaves_the_old_one() {
    let dir = Dir::new();
    let mut charts = dir.open();
    charts.add(&cell("A", 1, 0), &Sources::new()).unwrap();
    let before = charts.find(&everywhere(), None).unwrap();
    dir.sql(
        "CREATE TRIGGER stop BEFORE INSERT ON feature WHEN new.place = 2
         BEGIN SELECT RAISE(ABORT, 'stop'); END",
    );
    assert!(
        charts
            .add(&cell_at(header("A", 2, 0), 40.0), &Sources::new())
            .is_err()
    );
    assert!(charts.add(&cell("B", 1, 0), &Sources::new()).is_err());
    assert_eq!(charts.cells().unwrap(), [header("A", 1, 0)]);
    assert_eq!(charts.find(&everywhere(), None).unwrap(), before);
}

#[test]
fn a_reader_sees_one_version_or_the_other() {
    let dir = Dir::new();
    let mut writer = dir.open();
    writer.add(&cell("A", 1, 0), &Sources::new()).unwrap();
    let reader = dir.open();
    let writing = std::thread::spawn(move || {
        for edition in 2..40 {
            let x = f64::from(edition % 2) * 20.0 + 20.0;
            writer
                .add(&cell_at(header("A", edition, 0), x), &Sources::new())
                .unwrap();
        }
    });
    while !writing.is_finished() {
        let found = reader.find(&everywhere(), None).unwrap();
        assert_eq!(places(&found), [("A", 0), ("A", 1), ("A", 2)]);
        // All from one version: the two lie 20 degrees apart.
        let west: std::collections::BTreeSet<i32> = found
            .iter()
            .flat_map(|f| &f.pieces)
            .filter_map(|p| p.shape.bounds())
            .map(|b| b.west / 200_000_000)
            .collect();
        assert_eq!(west.len(), 1, "{west:?}");
    }
    writing.join().unwrap();
}

#[test]
fn another_version_and_other_files_are_left_as_they_are() {
    let dir = Dir::new();
    drop(dir.open());
    dir.sql("PRAGMA user_version = 99");
    assert!(matches!(
        Charts::open(&dir.0),
        Err(ChartError::Unreadable(_))
    ));
    let other = Dir::new();
    std::fs::write(
        other.0.join(FILE),
        b"not a database, and longer than a header",
    )
    .unwrap();
    assert!(matches!(
        Charts::open(&other.0),
        Err(ChartError::Unreadable(_))
    ));
    assert_eq!(
        std::fs::read(other.0.join(FILE)).unwrap(),
        b"not a database, and longer than a header"
    );
}

#[test]
fn a_damaged_value_is_reported() {
    for damage in [
        "UPDATE piece SET shape = x'ff'",
        "UPDATE piece SET quality = x'ff'",
        "UPDATE feature SET record = x'ff'",
        "UPDATE feature SET class = 'Reef'",
        "UPDATE cell SET behind_next = 1, behind_why = 'asleep'",
        "UPDATE cell SET usage = 1000",
    ] {
        let dir = Dir::new();
        let mut charts = dir.open();
        charts.add(&cell("A", 1, 0), &Sources::new()).unwrap();
        dir.sql(damage);
        let got = charts
            .cells()
            .and_then(|_| charts.find(&everywhere(), None));
        assert!(matches!(got, Err(ChartError::Unreadable(_))), "{damage}");
    }
}

#[test]
fn the_same_cells_give_the_same_results() {
    let results = || {
        let dir = Dir::new();
        let mut charts = dir.open();
        charts.add(&cell("B", 1, 0), &Sources::new()).unwrap();
        charts.add(&cell("A", 1, 0), &Sources::new()).unwrap();
        (
            charts.cells().unwrap(),
            charts.find(&everywhere(), None).unwrap(),
        )
    };
    assert_eq!(results(), results());
    assert_eq!(Point::new(at(20.0, 10.0)).degrees(), (20.0, 10.0));
}

#[test]
fn a_mark_stays_until_the_update_that_is_known_of_is_held() {
    let dir = Dir::new();
    let mut charts = dir.open();
    charts.add(&cell("A", 2, 1), &Sources::new()).unwrap();
    let behind = Behind {
        next: 2,
        why: Staleness::Missing,
    };
    // Update 3 is known to exist.
    assert!(charts.mark_behind("A", behind, 3).unwrap());
    for update in [1, 2] {
        charts.add(&cell("A", 2, update), &Sources::new()).unwrap();
        let stored = charts.header("A").unwrap().unwrap();
        assert_eq!(
            stored.behind,
            Some(Behind {
                next: update + 1,
                why: Staleness::Missing
            })
        );
    }
    charts.add(&cell("A", 2, 3), &Sources::new()).unwrap();
    assert_eq!(charts.header("A").unwrap().unwrap().behind, None);
}

#[test]
fn the_news_of_a_new_edition_outlasts_other_marks() {
    let dir = Dir::new();
    let mut charts = dir.open();
    let with = |edition, update, behind| {
        let mut h = header("A", edition, update);
        h.behind = behind;
        cell_at(h, 20.0)
    };
    let new_edition = Behind {
        next: 4,
        why: Staleness::NewEdition,
    };
    let damaged = |next| {
        Some(Behind {
            next,
            why: Staleness::Damaged,
        })
    };
    charts
        .add(&with(2, 3, Some(new_edition)), &Sources::new())
        .unwrap();
    charts
        .add(&with(2, 3, damaged(4)), &Sources::new())
        .unwrap();
    charts
        .add(&with(2, 2, damaged(5)), &Sources::new())
        .unwrap();
    charts.mark_behind("A", damaged(4).unwrap(), 3).unwrap();
    charts.add(&with(2, 4, None), &Sources::new()).unwrap();
    assert_eq!(
        charts.header("A").unwrap().unwrap().behind,
        Some(new_edition)
    );
}

#[test]
fn an_earlier_edition_marks_nothing() {
    let dir = Dir::new();
    let mut charts = dir.open();
    charts.add(&cell("A", 3, 0), &Sources::new()).unwrap();
    for why in [Staleness::NewEdition, Staleness::Missing] {
        let mut old = header("A", 2, 4);
        old.behind = Some(Behind { next: 5, why });
        let got = charts.add(&cell_at(old, 20.0), &Sources::new()).unwrap();
        assert_eq!(got, Added::Older { marked: false });
    }
    assert_eq!(charts.header("A").unwrap().unwrap().behind, None);
}

/// SPEC-0191, criteria 2 and 3.
#[test]
fn a_read_gives_the_cells_and_counts_what_was_asked_for() {
    let dir = Dir::new();
    let mut charts = dir.open();
    charts.add(&cell("B", 1, 0), &Sources::new()).unwrap();
    charts.add(&cell("A", 1, 0), &Sources::new()).unwrap();
    let wanted = [Class::Wreck];
    let (found, cells) = charts
        .read(&everywhere(), Some(&wanted), &[Class::Soundings], 2)
        .unwrap();
    assert_eq!(places(&found), [("A", 1), ("A", 2), ("B", 1), ("B", 2)]);
    let names: Vec<_> = cells.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["A", "B"]);
    assert!(matches!(
        charts.read(&everywhere(), Some(&wanted), &[], 1),
        Err(ChartError::TooMany)
    ));
    // Three features of each cell have a place.
    assert!(charts.read(&everywhere(), None, &[], 6).is_ok());
    assert!(matches!(
        charts.read(&everywhere(), None, &[], 5),
        Err(ChartError::TooMany)
    ));
}

/// SPEC-0187, criterion 11: a cancellation is remembered.
#[test]
fn a_cancelled_cell_is_not_added_again_from_older_data() {
    let dir = Dir::new();
    let mut charts = dir.open();
    let issued = |day: u8| {
        let mut header = header("B", 1, 0);
        header.issued = (2026, 3, day);
        cell_at(header, 10.0)
    };
    charts.add(&issued(1), &Sources::new()).unwrap();
    // Another agency's cancellation removes nothing.
    assert!(!charts.cancel("B", 540, (2026, 3, 5)).unwrap());
    assert!(charts.cancel("B", 550, (2026, 3, 5)).unwrap());
    assert!(charts.cells().unwrap().is_empty());
    for day in [1, 5] {
        assert_eq!(
            charts.add(&issued(day), &Sources::new()).unwrap(),
            Added::Cancelled,
            "{day}"
        );
    }
    assert!(charts.cells().unwrap().is_empty());
    // An earlier cancellation does not take the place of a later one.
    assert!(!charts.cancel("B", 550, (2026, 3, 2)).unwrap());
    assert_eq!(
        charts.add(&issued(5), &Sources::new()).unwrap(),
        Added::Cancelled
    );
    // Data issued since is the producer's newer word, and ends the cancellation.
    assert_eq!(charts.add(&issued(6), &Sources::new()).unwrap(), Added::New);
    assert!(charts.remove("B").unwrap());
    assert_eq!(charts.add(&issued(1), &Sources::new()).unwrap(), Added::New);
}

#[test]
fn removing_a_cell_forgets_its_cancellation() {
    let dir = Dir::new();
    let mut charts = dir.open();
    assert!(!charts.cancel("B", 550, (2030, 1, 1)).unwrap());
    assert_eq!(
        charts.add(&cell("B", 1, 0), &Sources::new()).unwrap(),
        Added::Cancelled
    );
    charts.remove("B").unwrap();
    assert_eq!(
        charts.add(&cell("B", 1, 0), &Sources::new()).unwrap(),
        Added::New
    );
}

/// Criterion 12.
#[test]
fn the_files_of_a_cell_are_kept_with_it() {
    let dir = Dir::new();
    let mut charts = dir.open();
    let files = |text: &str| Sources::from([(0, vec![7; 10_000]), (1, text.into())]);
    let one = Cell::new(header("A", 1, 1), vec![], vec![], vec![], vec![]).unwrap();
    charts.add(&one, &files("one")).unwrap();
    assert_eq!(charts.sources("A").unwrap(), files("one"));
    assert_eq!(charts.sources("B").unwrap(), Sources::new());
    // A newer cell brings its own, an older one none.
    let two = Cell::new(header("A", 1, 2), vec![], vec![], vec![], vec![]).unwrap();
    charts.add(&two, &files("two")).unwrap();
    charts.add(&one, &files("one")).unwrap();
    assert_eq!(charts.sources("A").unwrap(), files("two"));
    dir.sql("UPDATE source SET bytes = x'00' WHERE number = 1");
    assert!(matches!(
        charts.sources("A"),
        Err(ChartError::Unreadable(_))
    ));
    charts.remove("A").unwrap();
    assert_eq!(charts.sources("A").unwrap(), Sources::new());
}

#[test]
fn a_kept_file_that_unpacks_to_too_much_is_damaged() {
    let packed = pack(&[7; 100]).unwrap();
    assert_eq!(unpack(&packed, 100).unwrap(), [7; 100]);
    assert!(matches!(
        unpack(&packed, 99),
        Err(ChartError::Unreadable(_))
    ));
}

/// SPEC-0200, criteria 2, 4 and 6.
#[test]
fn files_follow_the_names_a_cell_refers_to() {
    let dir = Dir::new();
    let mut charts = dir.open();
    charts.add(&cell("A", 1, 0), &Sources::new()).unwrap();
    let names = |all: &[&str]| all.iter().map(|&n| n.to_owned()).collect();
    let files = |all: &[(&str, &[u8])]| {
        all.iter()
            .map(|&(name, bytes)| (name.to_owned(), bytes.to_vec()))
            .collect()
    };
    let read = |charts: &Charts, name| charts.file("A", name).unwrap();
    let both = files(&[("ONE.TXT", b"one"), ("TWO.TXT", b"two")]);
    charts
        .keep_files("A", &names(&["ONE.TXT", "TWO.TXT"]), &both)
        .unwrap();
    // A new version replaces, one that is not carried stays.
    let newer = files(&[("ONE.TXT", b"newer")]);
    charts
        .keep_files("A", &names(&["ONE.TXT", "TWO.TXT"]), &newer)
        .unwrap();
    assert_eq!(read(&charts, "one.txt"), Some(b"newer".to_vec()));
    assert_eq!(read(&charts, "TWO.TXT"), Some(b"two".to_vec()));
    // What is no longer named goes, and what is too large is not taken.
    let large = vec![0; MAX_FILE + 1];
    let large = files(&[("TWO.TXT", &large)]);
    charts
        .keep_files("A", &names(&["TWO.TXT"]), &large)
        .unwrap();
    assert_eq!(read(&charts, "ONE.TXT"), None);
    assert_eq!(read(&charts, "TWO.TXT"), Some(b"two".to_vec()));
    // Replacing the cell keeps them.
    charts.add(&cell("A", 1, 1), &Sources::new()).unwrap();
    assert_eq!(read(&charts, "TWO.TXT"), Some(b"two".to_vec()));
    dir.sql("UPDATE file SET bytes = x'00'");
    assert!(charts.file("A", "TWO.TXT").is_err());
    assert!(charts.remove("A").unwrap());
    assert_eq!(read(&charts, "TWO.TXT"), None);
}

/// SPEC-0199, criterion 14: what tells a keeper of what was built from the store that it changed.
#[test]
fn the_revision_moves_with_every_change() {
    let dir = Dir::new();
    let mut store = dir.open();
    let first = store.revision().unwrap();
    store.find(&everywhere(), None).unwrap();
    assert_eq!(store.revision().unwrap(), first);
    // By another connection.
    dir.open().add(&cell("C1", 1, 0), &Sources::new()).unwrap();
    let second = store.revision().unwrap();
    assert_ne!(second, first);
    // And by this one.
    assert!(store.remove("C1").unwrap());
    assert_ne!(store.revision().unwrap(), second);
}

/// Three areas side by side, each a square of one degree from 20° E, 10° N, which share the edges
/// between them: depth areas of 3 and 5 m at the ends and a dredged area of no charted depth.
/// A second dredged area lies north of the first depth area's place, beside land only.
fn channel_cell() -> Cell {
    let node = |x, y| Node {
        position: at(x, y),
        quality: Quality::default(),
    };
    let nodes = vec![
        node(20.0, 10.0),
        node(21.0, 10.0),
        node(22.0, 10.0),
        node(23.0, 10.0),
        node(20.0, 11.0),
        node(21.0, 11.0),
        node(22.0, 11.0),
        node(23.0, 11.0),
        node(21.0, 12.0),
        node(22.0, 12.0),
    ];
    let edge = |start, end| Edge {
        start,
        end,
        between: Vec::new(),
        quality: Quality::default(),
    };
    let edges = vec![
        edge(0, 1), // 0
        edge(1, 2), // 1
        edge(2, 3), // 2
        edge(4, 5), // 3
        edge(5, 6), // 4
        edge(6, 7), // 5
        edge(0, 4), // 6
        edge(1, 5), // 7, between the first and the dredged
        edge(2, 6), // 8, between the dredged and the last
        edge(3, 7), // 9
        edge(6, 9), // 10
        edge(9, 8), // 11
        edge(8, 5), // 12
    ];
    let ring = |uses: &[(usize, bool)]| Geometry::Area {
        outer: uses
            .iter()
            .map(|&(edge, reversed)| EdgeUse {
                edge,
                reversed,
                data_limit: false,
                masked: false,
            })
            .collect(),
        holes: Vec::new(),
    };
    let area = |number, class, depth: Option<f64>, geometry| {
        let mut one = feature(number, class, geometry);
        one.values.depth_from = depth.map_or(Value::Absent, Value::Given);
        one
    };
    let features = vec![
        area(
            1,
            Class::DepthArea,
            Some(3.0),
            ring(&[(0, false), (7, false), (3, true), (6, true)]),
        ),
        area(
            2,
            Class::DredgedArea,
            None,
            ring(&[(1, false), (8, false), (4, true), (7, true)]),
        ),
        area(
            3,
            Class::DepthArea,
            Some(5.0),
            ring(&[(2, false), (9, false), (5, true), (8, true)]),
        ),
        // Beside the dredged area above and land: the neighbour of unknown depth is not counted.
        area(
            4,
            Class::DredgedArea,
            None,
            ring(&[(4, false), (10, false), (11, false), (12, false)]),
        ),
        area(
            5,
            Class::Land,
            None,
            ring(&[(4, false), (10, false), (11, false), (12, false)]),
        ),
        // One with a charted depth keeps it and takes none.
        area(
            6,
            Class::DredgedArea,
            Some(9.0),
            ring(&[(0, false), (7, false), (3, true), (6, true)]),
        ),
    ];
    Cell::new(header("C", 1, 0), nodes, edges, Vec::new(), features).unwrap()
}

/// SPEC-0204, criterion 1.
#[test]
fn a_dredged_area_with_no_depth_takes_the_shallowest_beside_it() {
    let dir = Dir::new();
    let mut charts = dir.open();
    charts.add(&channel_cell(), &Sources::new()).unwrap();
    let values = |place| charts.feature("C", place).unwrap().unwrap().record.values;
    assert_eq!(values(1).depth_taken, Value::Given(3.0));
    assert_eq!(values(1).depth_from, Value::Absent);
    // SPEC-0204, criterion 10: the shallowest depth area beside each dredged area.
    assert_eq!(values(1).depth_beside, Value::Given(3.0));
    assert_eq!(values(5).depth_beside, Value::Given(3.0));
    assert_eq!(values(3).depth_beside, Value::Absent);
    assert_eq!(values(0).depth_beside, Value::Absent);
    assert_eq!(values(3).depth_taken, Value::Absent);
    assert_eq!(values(5).depth_taken, Value::Absent);
    assert_eq!(values(0).depth_taken, Value::Absent);
}

mod protected;

#[test]
fn a_cell_keeps_who_signed_it() {
    // SPEC-0213, criterion 11.
    let dir = Dir::new();
    let mut charts = dir.open();
    for signing in [
        ChartSigning::Verified,
        ChartSigning::Unverified,
        ChartSigning::NotSigned,
    ] {
        let header = Header {
            signing,
            ..header("US5TEST", 1, 0)
        };
        charts.add(&cell_at(header, 0.0), &Sources::new()).unwrap();
        assert_eq!(charts.header("US5TEST").unwrap().unwrap().signing, signing);
        assert_eq!(charts.cells().unwrap()[0].signing, signing);
    }
}

#[test]
fn files_kept_while_unverified_do_not_go_with_a_verified_cell() {
    // SPEC-0213, criterion 11.
    let dir = Dir::new();
    let mut charts = dir.open();
    let mut add = |signing| {
        let header = Header {
            signing,
            ..header("A", 1, 0)
        };
        charts.add(&cell_at(header, 0.0), &Sources::new()).unwrap();
        let note = charts.file("A", "ONE.TXT").unwrap();
        let names = BTreeSet::from(["ONE.TXT".to_owned()]);
        let new = Files::from([("ONE.TXT".to_owned(), b"one".to_vec())]);
        charts.keep_files("A", &names, &new).unwrap();
        note.is_some()
    };
    assert!(!add(ChartSigning::Unverified));
    // Becoming verified drops them; staying so keeps them.
    assert!(!add(ChartSigning::Verified));
    assert!(add(ChartSigning::Verified));
}

/// SPEC-0237, criteria 8 to 10 and 12.
#[test]
fn a_raster_chart_is_kept_replaced_and_removed_with_its_tiles() {
    let dir = Dir::new();
    let mut charts = dir.open();
    let chart = |number: &str, name: &str| RasterChart {
        number: number.into(),
        name: name.into(),
        scale: Some(25_000),
        bounds: Area {
            south: 47.9,
            north: 48.1,
            west: -123.1,
            east: -122.9,
        },
        min_zoom: 10,
        max_zoom: 11,
    };
    let tiles = Tiles::from([((10, 1, 2), vec![1]), ((11, 2, 4), vec![2])]);
    assert_eq!(charts.rasters().unwrap(), []);
    charts.put_raster(&chart("2", "Second"), &tiles).unwrap();
    charts.put_raster(&chart("1", "First"), &tiles).unwrap();
    assert_eq!(
        charts.rasters().unwrap(),
        [chart("1", "First"), chart("2", "Second")]
    );
    assert_eq!(charts.raster_tile("1", 11, 2, 4).unwrap(), Some(vec![2]));
    assert_eq!(charts.raster_tile("1", 11, 2, 5).unwrap(), None);
    assert_eq!(charts.raster_tile("3", 11, 2, 4).unwrap(), None);
    // No raster chart is a cell, so nothing that checks a route reads it.
    assert_eq!(charts.cells().unwrap(), []);

    let new = Tiles::from([((10, 1, 2), vec![3])]);
    charts.put_raster(&chart("1", "New"), &new).unwrap();
    assert_eq!(charts.raster_tile("1", 10, 1, 2).unwrap(), Some(vec![3]));
    assert_eq!(charts.raster_tile("1", 11, 2, 4).unwrap(), None);
    assert_eq!(charts.raster_tile("2", 11, 2, 4).unwrap(), Some(vec![2]));

    assert!(charts.remove_raster("1").unwrap());
    assert!(!charts.remove_raster("1").unwrap());
    assert_eq!(charts.raster_tile("1", 10, 1, 2).unwrap(), None);
    assert_eq!(charts.rasters().unwrap(), [chart("2", "Second")]);
}
