//! SPEC-0103, criteria 6 to 10.

#![allow(clippy::expect_used)]

mod common;

use common::{directory, route, waypoint};
use database::library::Library;
use engine_api::{Id, LegMethod, LibraryChange, LibraryError, LibraryRead};
use route::gpx;

fn library(name: &str) -> Library {
    Library::open(&directory(name)).expect("open")
}

fn filled(name: &str) -> Library {
    let mut library = library(name);
    let mut mark = waypoint("Mark", 1.0, 2.0);
    mark.note = "rocks\nto the north".to_owned();
    let mark = library.add_waypoint(&mark).expect("waypoint");
    let mut plan = route("Plan", &[(1.0, 2.0), (3.0, 4.0)]);
    plan.points[0].waypoint = Some(mark.id);
    plan.points[1].leg.method = LegMethod::GreatCircle;
    plan.points[1].leg.arrival_radius = Some(30.0);
    library.add_route(&plan).expect("route");
    library
}

fn all(library: &Library) -> String {
    library
        .export(&[], engine_api::Times::default())
        .expect("export")
}

fn import(library: &mut Library, text: &str) -> engine_api::Report {
    library.import(text.as_bytes()).expect("import")
}

#[test]
fn an_export_imported_into_an_empty_library_is_the_same_ids_included() {
    let source = filled("source");
    let mut target = library("target");
    let report = import(&mut target, &all(&source));
    assert_eq!((report.waypoints, report.routes, report.present), (1, 1, 0));
    assert!(report.renumbered.is_empty() && report.skipped.is_empty());
    assert_eq!(all(&target), all(&source));
    let id = &source.routes().expect("list")[0].id;
    assert_eq!(
        target.route(id).expect("get"),
        source.route(id).expect("get")
    );
}

#[test]
fn what_is_there_already_is_not_added_again() {
    let mut library = filled("twice");
    let text = all(&library);
    let report = import(&mut library, &text);
    assert_eq!((report.waypoints, report.routes, report.present), (0, 0, 2));

    let foreign = r#"<gpx><wpt lat="5" lon="6"><name>F</name></wpt><rte><rtept lat="5" lon="6"/></rte></gpx>"#;
    let report = import(&mut library, foreign);
    assert_eq!((report.waypoints, report.routes, report.present), (1, 1, 0));
    let report = import(&mut library, foreign);
    assert_eq!((report.waypoints, report.routes, report.present), (0, 0, 2));
}

#[test]
fn the_same_id_with_other_content_is_added_beside_it_once() {
    let mut library = filled("beside");
    let before = library.waypoints().expect("list")[0].clone();
    let text = all(&library).replace("<name>Mark</name>", "<name>Edited</name>");
    let report = import(&mut library, &text);
    assert_eq!((report.waypoints, report.present), (1, 0));
    assert_eq!(
        report.renumbered,
        vec!["Edited".to_owned(), "Plan".to_owned()]
    );
    // The route of the file now leads to the new waypoint, so it differs too.
    assert_eq!(report.routes, 1);
    assert_eq!(library.waypoint(&before.id).expect("get"), before);
    let report = import(&mut library, &text);
    assert_eq!((report.waypoints, report.routes, report.present), (0, 0, 2));
}

#[test]
fn a_link_to_a_waypoint_that_is_nowhere_is_dropped() {
    let source = filled("linked");
    let id = source.routes().expect("list")[0].id.clone();
    let mut target = library("unlinked");
    import(
        &mut target,
        &source
            .export(std::slice::from_ref(&id), engine_api::Times::default())
            .expect("export"),
    );
    assert_eq!(
        target.route(&id).expect("get").data.points[0].waypoint,
        None
    );
}

#[test]
fn the_report_passes_on_what_the_file_lost() {
    let mut library = library("report");
    let report = import(
        &mut library,
        r#"<gpx><wpt lat="99" lon="0"/><wpt lat="1" lon="1"><magvar>1</magvar></wpt><trk/></gpx>"#,
    );
    // The track has no point, so it is reported and not added.
    assert_eq!((report.waypoints, report.tracks, report.dropped), (1, 0, 1));
    assert_eq!(report.skipped.len(), 2);
}

#[test]
fn an_export_of_an_unknown_id_fails() {
    let library = library("unknown");
    let id = Id::parse(&"a".repeat(32)).expect("id");
    assert_eq!(
        library.export(std::slice::from_ref(&id), engine_api::Times::default()),
        Err(LibraryError::NotFound(id))
    );
}

#[test]
fn an_id_never_names_both_a_waypoint_and_a_route() {
    let mut library = filled("shared-id");
    let route = library.routes().expect("list")[0].id.clone();
    let text = format!(
        r#"<gpx xmlns:x="urn:x-marine:gpx:1"><wpt lat="7" lon="8"><name>W</name><extensions><x:id>{route}</x:id></extensions></wpt></gpx>"#
    );
    let report = import(&mut library, &text);
    assert_eq!((report.waypoints, report.renumbered.len()), (1, 1));
    assert!(
        library
            .waypoints()
            .expect("list")
            .iter()
            .all(|w| w.id != route)
    );
}

#[test]
fn a_large_file_of_waypoints_is_imported_in_one_pass() {
    let mut library = library("large");
    let points: String = (0..20_000)
        .map(|i| format!(r#"<wpt lat="1" lon="2"><name>{i}</name></wpt>"#))
        .collect();
    let text = format!("<gpx>{points}</gpx>");
    assert_eq!(import(&mut library, &text).waypoints, 20_000);
    assert_eq!(import(&mut library, &text).present, 20_000);
}

#[test]
fn what_is_exported_can_always_be_imported() {
    let mut library = library("too-much");
    let points: Vec<(f64, f64)> = (0..10_000).map(|_| (1.0, 2.0)).collect();
    for n in 0..11 {
        library
            .add_route(&route(&n.to_string(), &points))
            .expect("route");
    }
    assert_eq!(
        library.export(&[], engine_api::Times::default()),
        Err(LibraryError::TooLarge)
    );
    let one = library.routes().expect("list")[0].id.clone();
    assert!(
        gpx::read(
            library
                .export(&[one], engine_api::Times::default())
                .expect("one")
                .as_bytes()
        )
        .is_ok()
    );

    let mut library = Library::open(&directory("too-long")).expect("open");
    let mut mark = waypoint("M", 1.0, 2.0);
    mark.note = "&".repeat(10_000);
    for n in 0..2_100 {
        mark.name = n.to_string();
        library.add_waypoint(&mark).expect("waypoint");
    }
    assert_eq!(
        library.export(&[], engine_api::Times::default()),
        Err(LibraryError::TooLarge)
    );
}

#[test]
fn many_routes_are_imported_in_one_pass() {
    let mut library = library("many-routes");
    let routes: String = (0..20_000)
        .map(|i| {
            format!(
                r#"<rte><name>same</name><rtept lat="1" lon="{}"/></rte>"#,
                f64::from(i) / 1000.0
            )
        })
        .collect();
    let text = format!("<gpx>{routes}</gpx>");
    let started = std::time::Instant::now();
    assert_eq!(import(&mut library, &text).routes, 20_000);
    assert_eq!(import(&mut library, &text).present, 20_000);
    assert!(started.elapsed() < std::time::Duration::from_secs(20));
}

#[test]
fn an_id_held_by_the_other_kind_is_added_only_once() {
    let mut library = filled("other-kind");
    let waypoint = library.waypoints().expect("list")[0].id.clone();
    let route = library.routes().expect("list")[0].id.clone();
    let text = format!(
        r#"<gpx xmlns:x="urn:x-marine:gpx:1"><wpt lat="7" lon="8"><name>W</name><extensions><x:id>{route}</x:id></extensions></wpt><rte><name>R</name><extensions><x:id>{waypoint}</x:id></extensions><rtept lat="1" lon="2"/></rte></gpx>"#
    );
    let report = import(&mut library, &text);
    assert_eq!((report.waypoints, report.routes), (1, 1));
    let report = import(&mut library, &text);
    assert_eq!((report.waypoints, report.routes, report.present), (0, 0, 2));
}

#[test]
fn a_track_is_saved_already_only_under_its_own_id_and_with_the_same_points() {
    // SPEC-0103, criterion 19.
    let file = |id: &str, latitude: f64| {
        format!(
            r#"<gpx version="1.1" creator="x" xmlns="http://www.topografix.com/GPX/1/1" xmlns:e="urn:x-marine:gpx:1"><trk><name>Home</name><extensions><e:id>{id}</e:id></extensions><trkseg><trkpt lat="{latitude}" lon="2"/></trkseg></trk></gpx>"#
        )
    };
    let (one, two) = ("1".repeat(32), "2".repeat(32));
    let mut library = library("track-identity");
    assert_eq!(import(&mut library, &file(&one, 1.0)).tracks, 1);
    assert_eq!(import(&mut library, &file(&one, 1.0)).present, 1);
    // Another id with the same points is another track, and so are other points under the id.
    assert_eq!(import(&mut library, &file(&two, 1.0)).tracks, 1);
    assert_eq!(import(&mut library, &file(&one, 3.0)).tracks, 1);
    assert_eq!(library.tracks().expect("tracks").len(), 3);
}

#[test]
fn a_renumbered_track_is_not_added_again_and_an_export_holds_no_more_tracks_than_a_file_may() {
    // SPEC-0103, criteria 6, 19 and 20.
    let track = |id: &str, latitude: f64| {
        format!(
            r#"<trk><name>Home</name><extensions><e:id>{id}</e:id></extensions><trkseg><trkpt lat="{latitude}" lon="2"/></trkseg></trk>"#
        )
    };
    let file = |tracks: &str| {
        format!(
            r#"<gpx version="1.1" creator="x" xmlns="http://www.topografix.com/GPX/1/1" xmlns:e="urn:x-marine:gpx:1">{tracks}</gpx>"#
        )
    };
    let one = "1".repeat(32);
    let mut library = library("track-renumbered");
    assert_eq!(import(&mut library, &file(&track(&one, 1.0))).tracks, 1);
    assert_eq!(import(&mut library, &file(&track(&one, 3.0))).tracks, 1);
    assert_eq!(import(&mut library, &file(&track(&one, 3.0))).present, 1);

    let many: String = (0..999)
        .map(|n| track(&format!("{:032x}", 0x1000 + n), 5.0))
        .collect();
    assert_eq!(import(&mut library, &file(&many)).tracks, 999);
    let ids: Vec<Id> = library
        .tracks()
        .expect("tracks")
        .into_iter()
        .map(|track| track.id)
        .collect();
    assert_eq!(ids.len(), 1001);
    let export = |ids: &[Id]| library.export(ids, engine_api::Times::default());
    assert_eq!(export(&ids), Err(LibraryError::TooLarge));
    assert!(export(&ids[..1000]).is_ok());
}
