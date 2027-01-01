//! SPEC-0285, criteria 1 and 2.

use engine_api::{Area, Position};
use proptest::prelude::*;

use super::{CatalogueRefused, is_area, meets, read};

fn cell(name: &str, status: &str, vertices: &[(f64, f64)]) -> String {
    let ring: String = vertices
        .iter()
        .map(|(lat, long)| format!("<vertex><lat>{lat}</lat><long>{long}</long></vertex>"))
        .collect();
    format!(
        "<cell><name>{name}</name><lname>Sound &amp; strait</lname><cscale>22000</cscale>\
         <status>{status}</status><coast_guard_districts><coast_guard_district>13\
         </coast_guard_district></coast_guard_districts><states><state>WA</state></states>\
         <zipfile_location>https://elsewhere.example/x.zip</zipfile_location>\
         <zipfile_size>178960</zipfile_size><edtn>12</edtn><updn>3</updn>\
         <isdt>2026-08-04</isdt><cov><panel><panel_no>1</panel_no><type>E</type>{ring}</panel>\
         </cov></cell>"
    )
}

fn catalogue(cells: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" ?><EncProductCatalog><Header>\
         <dt_valid>2026-12-31T05:56:22Z</dt_valid></Header>{cells}</EncProductCatalog>"
    )
}

const BOX: [(f64, f64); 5] = [
    (47.0, -123.0),
    (48.0, -123.0),
    (48.0, -122.0),
    (47.0, -122.0),
    (47.0, -123.0),
];

#[test]
fn the_cells_in_force_are_read_in_order() {
    let text = catalogue(
        &(cell("US5SEALN", "Active", &BOX)
            + &cell("US1GONE1", "Cancelled", &BOX)
            + &cell("US4AAAAA", "Active", &BOX)
            + &cell("../up", "Active", &BOX)),
    );
    let read = read(text.as_bytes()).expect("a catalogue");
    assert_eq!(read.made, "2026-12-31T05:56:22Z");
    let names: Vec<_> = read.cells.iter().map(|cell| cell.name.as_str()).collect();
    assert_eq!(names, ["US4AAAAA", "US5SEALN"]);
    let cell = &read.cells[1];
    assert_eq!(cell.title, "Sound & strait");
    assert_eq!((cell.scale, cell.size), (22_000, 178_960));
    assert_eq!((cell.edition, cell.update), (12, 3));
    assert_eq!(cell.issued, "2026-08-04");
    assert_eq!(cell.districts, [13]);
    assert_eq!(cell.states, ["WA"]);
    assert_eq!(cell.coverage.len(), 1);
    assert_eq!(cell.coverage[0].len(), 5);
}

#[test]
fn what_is_not_a_catalogue_is_refused() {
    let whole = catalogue(&cell("US5SEALN", "Active", &BOX));
    for text in [
        "",
        "<html></html>",
        &catalogue(""),
        &whole[..whole.len() - 10],
        "<!DOCTYPE x [<!ENTITY a \"b\">]><EncProductCatalog/>",
    ] {
        assert_eq!(
            read(text.as_bytes()),
            Err(CatalogueRefused::Damaged),
            "{text}"
        );
    }
    let big = vec![b' '; super::MAX_CATALOGUE_BYTES + 1];
    assert_eq!(read(&big), Err(CatalogueRefused::TooLarge));
}

fn ring(vertices: &[(f64, f64)]) -> Vec<Vec<Position>> {
    vec![
        vertices
            .iter()
            .map(|&(lat, long)| Position::from_degrees(lat, long).expect("a position"))
            .collect(),
    ]
}

fn area(south: f64, west: f64, north: f64, east: f64) -> Area {
    Area {
        south,
        north,
        west,
        east,
    }
}

#[test]
fn coverage_meets_an_area_by_either_holding_the_other_or_crossing() {
    let box_ = ring(&BOX);
    assert!(meets(&box_, &area(47.4, -122.6, 47.5, -122.5)), "inside");
    assert!(meets(&box_, &area(40.0, -130.0, 50.0, -110.0)), "around");
    assert!(meets(&box_, &area(47.5, -124.0, 47.6, -121.0)), "across");
    assert!(!meets(&box_, &area(49.0, -123.0, 50.0, -122.0)), "north");
    // A triangle whose box holds the area, but which does not reach it.
    let triangle = ring(&[(0.0, 0.0), (10.0, 0.0), (0.0, 10.0)]);
    assert!(!meets(&triangle, &area(8.0, 8.0, 9.0, 9.0)));
}

#[test]
fn coverage_and_areas_cross_180() {
    let over = ring(&[(0.0, 170.0), (10.0, 170.0), (10.0, -170.0), (0.0, -170.0)]);
    assert!(meets(&over, &area(2.0, 178.0, 3.0, 179.0)));
    assert!(meets(&over, &area(2.0, -179.0, 3.0, -178.0)));
    assert!(meets(&over, &area(2.0, 175.0, 3.0, -175.0)));
    assert!(!meets(&over, &area(2.0, 0.0, 3.0, 1.0)));
    let east = ring(&[(0.0, -179.0), (10.0, -179.0), (10.0, -175.0)]);
    assert!(meets(&east, &area(0.0, 170.0, 10.0, -170.0)));
}

#[test]
fn an_area_is_within_the_globe() {
    assert!(is_area(&area(-1.0, 170.0, 1.0, -170.0)));
    assert!(!is_area(&area(1.0, 0.0, -1.0, 1.0)));
    assert!(!is_area(&area(0.0, 0.0, 91.0, 1.0)));
    assert!(!is_area(&area(0.0, f64::NAN, 1.0, 1.0)));
}

proptest! {
    #[test]
    fn reading_any_bytes_does_not_panic(bytes in proptest::collection::vec(any::<u8>(), 0..400)) {
        let _ = read(&bytes);
    }
}
