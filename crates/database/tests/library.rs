//! SPEC-0103, criteria 1 to 5, 12 and 13.

#![allow(clippy::expect_used, clippy::print_stdout)]

mod common;

use std::io::{BufRead, BufReader, Read};
use std::process::{Command, Stdio};

use common::{directory, route, waypoint};
use database::library::{BACKUP, FILE, Library};
use engine_api::{
    FindingKind, Id, Invalid, LegMargins, LegMethod, LegSet, LegWarning, LibraryChange,
    LibraryError, LibraryRead, Link, Points, SavedCourse, SavedRoute, Times,
};
use geodesy::Distance;

#[test]
fn what_is_saved_is_there_when_opened_again() {
    let data = directory("again");
    let mut library = Library::open(&data).expect("open");
    let mark = library
        .add_waypoint(&waypoint("Mark", 1.0, 2.0))
        .expect("waypoint");
    let mut plan = route("Plan", &[(1.0, 2.0), (3.0, 4.0)]);
    plan.note = "tide at 10".to_owned();
    plan.points[0].waypoint = Some(mark.id.clone());
    plan.points[1].name = "Bar".to_owned();
    plan.points[1].leg.method = LegMethod::GreatCircle;
    plan.points[1].leg.arrival_radius = Some(90.0);
    plan.points[1].leg.cross_track_limit = Some(185.2);
    let saved = library.add_route(&plan).expect("route");
    assert_eq!((mark.revision, saved.revision), (1, 1));
    drop(library);

    let library = Library::open(&data).expect("open");
    assert_eq!(library.waypoints().expect("list"), vec![mark.clone()]);
    assert_eq!(library.waypoint(&mark.id).expect("get"), mark);
    assert_eq!(library.route(&saved.id).expect("get"), saved);
    let listed = library.routes().expect("list");
    assert_eq!(listed.len(), 1);
    assert_eq!((listed[0].name.as_str(), listed[0].points), ("Plan", 2));
    assert!(listed[0].length > 300_000.0);
}

#[test]
fn a_value_outside_the_limits_is_refused_and_named() {
    let data = directory("refused");
    let mut library = Library::open(&data).expect("open");
    assert_eq!(
        library.add_waypoint(&waypoint("", 1.0, 2.0)),
        Err(LibraryError::Invalid(Invalid("name")))
    );
    assert_eq!(
        library.add_route(&route("R", &[])),
        Err(LibraryError::Invalid(Invalid("points")))
    );
    let mut linked = route("R", &[(1.0, 2.0)]);
    linked.points[0].waypoint = Id::parse(&"a".repeat(32));
    assert_eq!(
        library.add_route(&linked),
        Err(LibraryError::Invalid(Invalid("waypoint")))
    );
    assert!(library.waypoints().expect("list").is_empty());
    assert!(library.routes().expect("list").is_empty());
}

#[test]
fn a_replace_of_another_revision_changes_nothing() {
    let data = directory("revision");
    let mut library = Library::open(&data).expect("open");
    let saved = library
        .add_route(&route("R", &[(1.0, 2.0)]))
        .expect("route");
    let next = library
        .replace_route(&saved.id, 1, &route("S", &[(3.0, 4.0)]))
        .expect("replace");
    assert_eq!(next.revision, 2);
    assert_eq!(
        library.replace_route(&saved.id, 1, &route("T", &[(5.0, 6.0)])),
        Err(LibraryError::Changed { revision: 2 })
    );
    assert_eq!(library.route(&saved.id).expect("get"), next);
    let mark = library
        .add_waypoint(&waypoint("M", 1.0, 2.0))
        .expect("waypoint");
    assert_eq!(
        library.replace_waypoint(&mark.id, 7, &waypoint("N", 1.0, 2.0), Points::Keep),
        Err(LibraryError::Changed { revision: 1 })
    );
    let moved = library
        .replace_waypoint(&mark.id, 1, &waypoint("M", 3.0, 4.0), Points::Keep)
        .expect("replace");
    assert_eq!(library.waypoint(&mark.id).expect("get"), moved);
    assert_eq!(moved.revision, 2);
}

#[test]
fn route_points_follow_a_waypoint_only_when_asked() {
    let data = directory("follow");
    let mut library = Library::open(&data).expect("open");
    let mark = library
        .add_waypoint(&waypoint("M", 1.0, 2.0))
        .expect("waypoint");
    let mut plan = route("R", &[(1.0, 2.0), (3.0, 4.0)]);
    plan.points[0].waypoint = Some(mark.id.clone());
    let plan = library.add_route(&plan).expect("route");
    let other = library
        .add_route(&route("other", &[(1.0, 2.0)]))
        .expect("route");

    let moved = waypoint("Moved", 5.0, 6.0);
    library
        .replace_waypoint(&mark.id, 1, &moved, Points::Keep)
        .expect("keep");
    assert_eq!(library.route(&plan.id).expect("get"), plan);

    library
        .replace_waypoint(&mark.id, 2, &moved, Points::Move)
        .expect("move");
    let after = library.route(&plan.id).expect("get");
    assert_eq!(after.revision, 2);
    assert_eq!(after.data.points[0].position, moved.position);
    assert_eq!(after.data.points[0].name, "Moved");
    assert_eq!(after.data.points[1], plan.data.points[1]);
    assert_eq!(library.route(&other.id).expect("get"), other);

    library.delete(&mark.id).expect("delete");
    let unlinked = library.route(&plan.id).expect("get");
    assert_eq!(unlinked.revision, 3);
    assert_eq!(unlinked.data.points[0].waypoint, None);
    assert_eq!(unlinked.data.points[0].name, "Moved");
    assert_eq!(
        library.delete(&mark.id),
        Err(LibraryError::NotFound(mark.id.clone()))
    );
    library.delete(&plan.id).expect("delete");
    assert_eq!(library.routes().expect("list").len(), 1);
}

/// Not a test of its own: the process that the next one kills.
#[test]
fn writes_until_killed() {
    let Some(data) = std::env::var_os("LIBRARY_KILL_TEST") else {
        return;
    };
    let mut library = Library::open(std::path::Path::new(&data)).expect("open");
    let points: Vec<(f64, f64)> = (0..50).map(|i| (f64::from(i), 0.0)).collect();
    loop {
        let saved = library.add_route(&route("R", &points)).expect("route");
        println!("saved {}", saved.id);
    }
}

#[test]
fn every_change_that_was_answered_survives_a_kill_and_none_is_there_in_part() {
    let data = directory("kill");
    let mut child = Command::new(std::env::current_exe().expect("this test"))
        .args(["writes_until_killed", "--exact", "--nocapture"])
        .env("LIBRARY_KILL_TEST", &data)
        .stdout(Stdio::piped())
        .spawn()
        .expect("child");
    let mut out = BufReader::new(child.stdout.take().expect("output"));
    let mut answered = Vec::new();
    let mut line = String::new();
    while answered.len() < 20 {
        line.clear();
        assert!(
            out.read_line(&mut line).expect("line") > 0,
            "the child ended"
        );
        if let Some((_, id)) = line.trim().split_once("saved ") {
            answered.push(Id::parse(id).expect("id"));
        }
    }
    child.kill().expect("kill");
    let mut rest = String::new();
    let _ = out.read_to_string(&mut rest);
    let _ = child.wait();

    let library = Library::open(&data).expect("open");
    for id in &answered {
        assert_eq!(library.route(id).expect("answered").data.points.len(), 50);
    }
    assert!(
        library
            .routes()
            .expect("list")
            .iter()
            .all(|r| r.points == 50)
    );
}

#[test]
fn a_file_that_is_not_a_library_is_left_as_it_is() {
    let data = directory("unreadable");
    std::fs::write(data.join(FILE), vec![7u8; 4096]).expect("garbage");
    assert!(matches!(
        Library::open(&data),
        Err(LibraryError::Unreadable(_))
    ));
    assert_eq!(
        std::fs::read(data.join(FILE)).expect("read"),
        vec![7u8; 4096]
    );
    assert!(!data.join(BACKUP).exists());
}

#[test]
fn another_schema_version_is_unreadable() {
    let data = directory("version");
    let mut library = Library::open(&data).expect("open");
    library
        .add_waypoint(&waypoint("M", 1.0, 2.0))
        .expect("waypoint");
    drop(library);
    // The schema version is the four bytes at 60 of the file's header.
    let mut bytes = std::fs::read(data.join(FILE)).expect("read");
    bytes[60..64].copy_from_slice(&99u32.to_be_bytes());
    std::fs::write(data.join(FILE), &bytes).expect("write");
    assert!(matches!(
        Library::open(&data),
        Err(LibraryError::Unreadable(_))
    ));
    assert_eq!(std::fs::read(data.join(FILE)).expect("read"), bytes);
}

#[test]
fn the_copy_follows_the_library_and_is_a_library() {
    let data = directory("copy");
    let mut library = Library::open(&data).expect("open");
    library
        .add_waypoint(&waypoint("one", 1.0, 2.0))
        .expect("waypoint");
    drop(library);
    assert!(!data.join(BACKUP).exists());
    // Made when a changed library is opened.
    let mut library = Library::open(&data).expect("open");
    let first = std::fs::read(data.join(BACKUP)).expect("copy");
    library.backup().expect("unchanged");
    assert_eq!(std::fs::read(data.join(BACKUP)).expect("copy"), first);
    library
        .add_waypoint(&waypoint("two", 1.0, 2.0))
        .expect("waypoint");
    library.backup().expect("changed");
    drop(library);

    let restored = directory("restored");
    std::fs::copy(data.join(BACKUP), restored.join(FILE)).expect("restore");
    let library = Library::open(&restored).expect("open");
    assert_eq!(library.waypoints().expect("list").len(), 2);
}

#[test]
fn a_damaged_or_missing_library_does_not_replace_the_copy() {
    let data = directory("keep-copy");
    let mut library = Library::open(&data).expect("open");
    library
        .add_waypoint(&waypoint("one", 1.0, 2.0))
        .expect("waypoint");
    library.backup().expect("copy");
    drop(library);
    let copy = std::fs::read(data.join(BACKUP)).expect("copy");

    std::fs::write(data.join(FILE), vec![7u8; 4096]).expect("garbage");
    assert!(Library::open(&data).is_err());
    assert_eq!(std::fs::read(data.join(BACKUP)).expect("copy"), copy);

    std::fs::remove_file(data.join(FILE)).expect("lose it");
    assert!(matches!(
        Library::open(&data),
        Err(LibraryError::Unreadable(_))
    ));
    assert!(!data.join(FILE).exists());
    assert_eq!(std::fs::read(data.join(BACKUP)).expect("copy"), copy);
}

#[test]
fn an_empty_file_where_a_copy_exists_is_not_taken_for_a_new_library() {
    let data = directory("emptied");
    let mut library = Library::open(&data).expect("open");
    library
        .add_waypoint(&waypoint("one", 1.0, 2.0))
        .expect("waypoint");
    library.backup().expect("copy");
    drop(library);
    std::fs::write(data.join(FILE), []).expect("empty it");
    assert!(matches!(
        Library::open(&data),
        Err(LibraryError::Unreadable(_))
    ));
}

#[test]
fn another_version_with_changes_not_yet_in_the_file_is_left_as_it_is() {
    let data = directory("version-wal");
    let other = rusqlite::Connection::open(data.join(FILE)).expect("open");
    other
        .query_row("PRAGMA journal_mode = WAL", [], |_| Ok(()))
        .expect("wal");
    other
        .execute_batch(
            "PRAGMA wal_autocheckpoint = 0; CREATE TABLE t(a); PRAGMA user_version = 99;",
        )
        .expect("write");
    // As a killed engine leaves it: copied while the writer still has it open.
    let left = directory("version-wal-left");
    for name in [FILE.to_owned(), format!("{FILE}-wal")] {
        std::fs::copy(data.join(&name), left.join(&name)).expect("copy");
    }
    let before = std::fs::read(left.join(FILE)).expect("read");
    let log = std::fs::read(left.join(format!("{FILE}-wal"))).expect("read");
    assert!(matches!(
        Library::open(&left),
        Err(LibraryError::Unreadable(_))
    ));
    assert_eq!(std::fs::read(left.join(FILE)).expect("read"), before);
    assert_eq!(
        std::fs::read(left.join(format!("{FILE}-wal"))).expect("read"),
        log
    );
}

#[test]
fn a_new_library_opened_by_many_at_once_opens_for_all() {
    for round in 0..40 {
        let data = directory(&format!("at-once-{round}"));
        std::thread::scope(|scope| {
            let opened: Vec<_> = (0..8)
                .map(|_| scope.spawn(|| Library::open(&data).map(|_| ())))
                .collect();
            for one in opened {
                assert_eq!(one.join().expect("thread"), Ok(()));
            }
        });
        let _ = std::fs::remove_dir_all(&data);
    }
}

#[test]
fn copies_made_at_the_same_time_do_not_spoil_one_another() {
    let data = directory("copies");
    let mut library = Library::open(&data).expect("open");
    let mut large = waypoint("M", 1.0, 2.0);
    large.note = "a".repeat(10_000);
    for _ in 0..200 {
        library.add_waypoint(&large).expect("waypoint");
    }
    for _ in 0..10 {
        library.add_waypoint(&large).expect("waypoint");
        let handles: Vec<Library> = (0..4)
            .map(|_| {
                // Opening copies too; take the copy away so that each has one to make.
                Library::open(&data).expect("open")
            })
            .collect();
        std::fs::remove_file(data.join(BACKUP)).expect("remove");
        std::thread::scope(|scope| {
            let made: Vec<_> = handles
                .into_iter()
                .map(|handle| scope.spawn(move || handle.backup()))
                .collect();
            for one in made {
                assert_eq!(one.join().expect("thread"), Ok(()));
            }
        });
    }
}

// SPEC-0143, criteria 10 and 11.
#[test]
fn the_active_course_is_kept_until_there_is_none() {
    let data = directory("course");
    let mut library = Library::open(&data).expect("open");
    assert_eq!(library.active_course(), Ok(None));
    let plan = route("Plan", &[(1.0, 2.0), (3.0, 4.0)]);
    let mut points = plan.points.clone();
    points[1].name = "Bar".to_owned();
    points[1].leg.method = LegMethod::GreatCircle;
    points[1].leg.arrival_radius = Some(90.0);
    points[1].leg.cross_track_limit = Some(185.2);
    let following = SavedCourse {
        points,
        route: Some(SavedRoute {
            id: Id::parse(&"a".repeat(32)).expect("id"),
            name: "Plan".to_owned(),
            revision: 3,
            reversed: true,
            activated: Some(1_797_768_000_123),
        }),
        index: 1,
        leg_start: plan.points[0].position,
        arrived: true,
        short: true,
        held: false,
    };
    library.set_active_course(Some(&following)).expect("saved");
    drop(library);
    let mut library = Library::open(&data).expect("open");
    assert_eq!(library.active_course(), Ok(Some(following.clone())));

    let going = SavedCourse {
        points: vec![following.points[1].clone()],
        route: None,
        index: 0,
        arrived: false,
        short: false,
        held: true,
        ..following
    };
    library.set_active_course(Some(&going)).expect("saved");
    assert_eq!(library.active_course(), Ok(Some(going)));
    library.set_active_course(None).expect("saved");
    assert_eq!(library.active_course(), Ok(None));
}

// SPEC-0203, criterion 14.
#[test]
fn the_margins_of_a_leg_are_there_when_opened_again() {
    let data = directory("margins");
    let mut library = Library::open(&data).expect("open");
    let mut plan = route("Out", &[(1.0, 2.0), (3.0, 4.0)]);
    plan.points[1].margins = Some(LegMargins {
        set: LegSet::CloseQuarters,
        warnings: vec![LegWarning {
            kind: FindingKind::Shallow { depth: 1.0 },
            position: plan.points[0].position,
            distance: Distance::from_metres(2.5),
        }],
    });
    let saved = library.add_route(&plan).expect("route");
    let course = SavedCourse {
        points: plan.points.clone(),
        route: None,
        index: 1,
        leg_start: plan.points[0].position,
        arrived: false,
        short: false,
        held: false,
    };
    library.set_active_course(Some(&course)).expect("course");
    drop(library);

    let library = Library::open(&data).expect("open");
    assert_eq!(library.route(&saved.id).expect("get"), saved);
    assert_eq!(library.route(&saved.id).expect("get").data, plan);
    assert_eq!(library.active_course(), Ok(Some(course)));
}

#[test]
fn what_is_kept_for_other_tools_is_saved_and_exported() {
    // SPEC-0103, criteria 15 to 17.
    let data = directory("extras");
    let mut library = Library::open(&data).expect("open");
    let mut mark = waypoint("Mark", 1.0, 2.0);
    mark.extras.symbol = "Flag".to_owned();
    mark.extras.elevation = Some(2.5);
    mark.extras.links.push(Link {
        href: "a".to_owned(),
        ..Link::default()
    });
    let mut plan = route("Plan", &[(1.0, 2.0), (3.0, 4.0)]);
    plan.extras.kind = "passage".to_owned();
    plan.points[1].extras.note = "leave to port".to_owned();
    let saved_mark = library.add_waypoint(&mark).expect("waypoint");
    let saved_plan = library.add_route(&plan).expect("route");
    library
        .set_active_course(Some(&SavedCourse {
            points: plan.points.clone(),
            route: None,
            index: 1,
            leg_start: plan.points[0].position,
            arrived: false,
            short: false,
            held: false,
        }))
        .expect("course");
    drop(library);

    let mut library = Library::open(&data).expect("open");
    assert_eq!(library.waypoint(&saved_mark.id).expect("get").data, mark);
    assert_eq!(library.route(&saved_plan.id).expect("get").data, plan);
    let course = library.active_course().expect("read").expect("course");
    assert_eq!(course.points, plan.points);

    let file = library.export(&[], Times::default()).expect("export");
    let other = directory("extras-other");
    let mut other = Library::open(&other).expect("open");
    other.import(file.as_bytes()).expect("import");
    assert_eq!(other.waypoint(&saved_mark.id).expect("get").data, mark);
    assert_eq!(other.route(&saved_plan.id).expect("get").data, plan);

    // Replacing changes them, and one outside the limits is refused and named.
    mark.extras.symbol = "Anchor".to_owned();
    plan.extras.comment = "by night".to_owned();
    library
        .replace_waypoint(&saved_mark.id, 1, &mark, Points::Keep)
        .expect("replace");
    library
        .replace_route(&saved_plan.id, 1, &plan)
        .expect("replace");
    assert_eq!(library.waypoint(&saved_mark.id).expect("get").data, mark);
    assert_eq!(library.route(&saved_plan.id).expect("get").data, plan);
    mark.extras.symbol = "x".repeat(201);
    assert_eq!(
        library.add_waypoint(&mark),
        Err(LibraryError::Invalid(Invalid("symbol")))
    );
    plan.extras.elevation = Some(1.0);
    assert!(matches!(
        library.add_route(&plan),
        Err(LibraryError::Invalid(_))
    ));
}

#[test]
fn waypoints_that_differ_only_in_what_is_kept_are_both_added() {
    // SPEC-0103, criterion 17.
    let data = directory("differ");
    let mut library = Library::open(&data).expect("open");
    let file = r#"<gpx version="1.1" creator="x" xmlns="http://www.topografix.com/GPX/1/1">
        <wpt lat="1" lon="2"><name>n</name><sym>A</sym></wpt>
        <wpt lat="1" lon="2"><name>n</name><sym>B</sym></wpt></gpx>"#;
    library.import(file.as_bytes()).expect("import");
    assert_eq!(library.waypoints().expect("list").len(), 2);
}

#[test]
fn a_route_keeps_the_profile_it_names() {
    // SPEC-0103, criterion 21.
    let data = directory("profile");
    let mut library = Library::open(&data).expect("open");
    let mut plan = route("Plan", &[(1.0, 2.0), (3.0, 4.0)]);
    // No file of this name is there, which the library does not mind.
    plan.profile = Some("cruise".to_owned());
    let saved = library.add_route(&plan).expect("route");
    drop(library);
    let mut library = Library::open(&data).expect("open");
    assert_eq!(library.route(&saved.id).expect("get").data, plan);
    plan.profile = Some("night_2".to_owned());
    let next = library.replace_route(&saved.id, 1, &plan).expect("replace");
    assert_eq!(library.route(&saved.id).expect("get"), next);
    assert_eq!(next.data.profile.as_deref(), Some("night_2"));
    plan.profile = None;
    library.replace_route(&saved.id, 2, &plan).expect("replace");
    assert_eq!(library.route(&saved.id).expect("get").data.profile, None);
    for bad in ["", "a b", "../x"] {
        plan.profile = Some(bad.to_owned());
        assert_eq!(
            library.add_route(&plan),
            Err(LibraryError::Invalid(Invalid("routing profile"))),
            "{bad}"
        );
    }
}
