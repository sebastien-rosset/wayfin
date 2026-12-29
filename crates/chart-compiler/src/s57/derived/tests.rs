//! SPEC-0202, criteria 10 to 13.

use chart::model::{Code, Feature};

use super::super::tests::build::{CONNECTED, CellFile, EDGE, Feature as Built, ISOLATED};
use super::super::{Read, Warning, read_cell};

const OBSTRN: u16 = 86;
const UWTROC: u16 = 153;
const WRECKS: u16 = 159;
const DEPARE: u16 = 42;
const UNSARE: u16 = 154;

const CATOBS: u16 = 42;
const CATWRK: u16 = 71;
const EXPSOU: u16 = 93;
const HEIGHT: u16 = 95;
const DRVAL1: u16 = 87;
const VALSOU: u16 = 179;
const WATLEV: u16 = 187;

type Written = &'static [(u16, &'static str)];

/// An area of the class over the square from `west` to `east`, its edges numbered from `id`.
fn area(cell: &mut CellFile, id: u32, west: f64, east: f64, class: u16, written: Written) {
    let (a, b) = (10 * id, 10 * id + 1);
    cell.node(CONNECTED, a, 48.0, west);
    cell.node(CONNECTED, b, 48.1, east);
    cell.edge(a, a, b, &[(48.0, east)]);
    cell.edge(b, b, a, &[(48.1, west)]);
    cell.feature(Built {
        primitive: 3,
        class,
        attributes: written.to_vec(),
        spatial: vec![(EDGE, a, 1, 1, 2), (EDGE, b, 1, 1, 2)],
        ..Built::default()
    });
}

/// A point of the class at this longitude.
fn hazard(cell: &mut CellFile, longitude: f64, class: u16, written: Written) {
    cell.node(ISOLATED, 900, 48.05, longitude);
    cell.feature(Built {
        primitive: 1,
        class,
        attributes: written.to_vec(),
        spatial: vec![(ISOLATED, 900, 255, 255, 255)],
        ..Built::default()
    });
}

/// The surrounding depth and the default clearance depth of the last feature.
fn derived(cell: &CellFile) -> (Option<String>, Option<String>) {
    let read: Read = read_cell(&cell.bytes(), None, &[]).unwrap();
    of(read.cell.features().last().unwrap())
}

fn of(feature: &Feature) -> (Option<String>, Option<String>) {
    let text = |name: &str| {
        feature
            .attributes
            .iter()
            .find(|a| matches!(&a.code, Code::Name(n) if &**n == name))
            .map(|a| a.text.clone())
    };
    (text("surroundingDepth"), text("defaultClearanceDepth"))
}

fn pair(surrounding: &str, clearance: &str) -> (Option<String>, Option<String>) {
    let given = |text: &str| (!text.is_empty()).then(|| text.to_owned());
    (given(surrounding), given(clearance))
}

/// One hazard in one depth area from 5.4 m.
fn in_water(class: u16, written: Written) -> (Option<String>, Option<String>) {
    let mut cell = CellFile::default();
    area(&mut cell, 1, -123.0, -122.9, DEPARE, &[(DRVAL1, "5.4")]);
    hazard(&mut cell, -122.95, class, written);
    derived(&cell)
}

#[test]
fn a_hazard_has_the_depth_around_it_and_a_clearance_only_where_its_depth_is_unknown() {
    // Criteria 10 and 11.
    for (class, written, clearance) in [
        (UWTROC, &[(VALSOU, "2")][..], ""),
        (UWTROC, &[(EXPSOU, "1"), (WATLEV, "3")], "5.4"),
        (UWTROC, &[(WATLEV, "3")], "0.1"),
        (UWTROC, &[(WATLEV, "5")], "0"),
        (UWTROC, &[(WATLEV, "4")], "-15"),
        (UWTROC, &[], "-15"),
        (OBSTRN, &[(HEIGHT, "1"), (WATLEV, "2")], ""),
        (OBSTRN, &[(WATLEV, "2")], ""),
        (OBSTRN, &[(CATOBS, "6")], "0.1"),
        (OBSTRN, &[(EXPSOU, "3"), (WATLEV, "3")], "5.4"),
        (OBSTRN, &[(CATOBS, "1"), (WATLEV, "3")], "0.1"),
        (OBSTRN, &[(WATLEV, "5")], "0"),
        (OBSTRN, &[], "-15"),
        (WRECKS, &[(CATWRK, "1")], "20.1"),
        (WRECKS, &[(CATWRK, "2"), (WATLEV, "3")], "-15"),
        (WRECKS, &[(WATLEV, "3")], "0"),
        (WRECKS, &[(WATLEV, "4")], "-15"),
        (WRECKS, &[(EXPSOU, "1"), (WATLEV, "3")], "5.4"),
        (WRECKS, &[(HEIGHT, "3"), (CATWRK, "5")], ""),
    ] {
        assert_eq!(
            in_water(class, written),
            pair("5.4", clearance),
            "{class} {written:?}"
        );
    }
}

#[test]
fn a_wreck_not_dangerous_to_shipping_in_very_deep_water_clears_66_metres_less_than_it() {
    // Criterion 11.
    let mut cell = CellFile::default();
    area(&mut cell, 1, -123.0, -122.9, DEPARE, &[(DRVAL1, "100")]);
    hazard(&mut cell, -122.95, WRECKS, &[(CATWRK, "1")]);
    assert_eq!(derived(&cell), pair("100", "34"));
}

#[test]
fn across_two_areas_the_deeper_surrounds_and_the_shoaler_bounds() {
    // Criterion 12: a line obstruction from one depth area into the next.
    let mut cell = CellFile::default();
    area(&mut cell, 1, -123.0, -122.9, DEPARE, &[(DRVAL1, "5")]);
    area(&mut cell, 2, -122.9, -122.8, DEPARE, &[(DRVAL1, "10")]);
    cell.node(CONNECTED, 900, 48.05, -122.95);
    cell.node(CONNECTED, 901, 48.05, -122.85);
    cell.edge(900, 900, 901, &[]);
    cell.feature(Built {
        primitive: 2,
        class: OBSTRN,
        attributes: vec![(EXPSOU, "1"), (WATLEV, "3")],
        spatial: vec![(EDGE, 900, 1, 255, 255)],
        ..Built::default()
    });
    assert_eq!(derived(&cell), pair("10", "5"));
}

#[test]
fn where_the_depth_is_not_known_the_rules_for_unknown_water_apply() {
    // Criterion 13.
    let in_area = |class, written: Written, hazard_class, attributes: Written| {
        let mut cell = CellFile::default();
        area(&mut cell, 1, -123.0, -122.9, class, written);
        hazard(&mut cell, -122.95, hazard_class, attributes);
        derived(&cell)
    };
    let exposed: Written = &[(EXPSOU, "1"), (WATLEV, "3")];
    // Unsurveyed: the depth around is 0, and no depth bounds the clearance.
    assert_eq!(in_area(UNSARE, &[], UWTROC, exposed), pair("0", "0.1"));
    assert_eq!(
        in_area(UNSARE, &[], WRECKS, &[(CATWRK, "1")]),
        pair("0", "20.1")
    );
    // A depth area that states no depth.
    assert_eq!(in_area(DEPARE, &[], UWTROC, exposed), pair("", "0.1"));
    // Outside every depth area nothing is derived.
    let mut cell = CellFile::default();
    area(&mut cell, 1, -123.0, -122.9, DEPARE, &[(DRVAL1, "5")]);
    hazard(&mut cell, -122.5, UWTROC, exposed);
    assert_eq!(derived(&cell), pair("", ""));
}

#[test]
fn other_features_are_given_no_depths() {
    // Criterion 10.
    let mut cell = CellFile::default();
    area(&mut cell, 1, -123.0, -122.9, DEPARE, &[(DRVAL1, "5")]);
    hazard(&mut cell, -122.95, 17, &[]);
    let read = read_cell(&cell.bytes(), None, &[]).unwrap();
    assert!(read.cell.features().iter().all(|f| of(f) == (None, None)));
    assert!(
        !read
            .warnings
            .iter()
            .any(|w| matches!(w, Warning::NotDerived { .. }))
    );
}

#[test]
fn past_the_most_work_for_a_cell_the_rest_are_given_no_depths() {
    // Criterion 13.
    let mut cell = CellFile::default();
    area(&mut cell, 1, -123.0, -122.9, DEPARE, &[(DRVAL1, "5")]);
    hazard(&mut cell, -122.95, UWTROC, &[]);
    let read = read_cell(&cell.bytes(), None, &[]).unwrap();
    // Too little work, and more areas than may be held.
    for (work, held) in [(0, super::HELD), (super::WORK, 3)] {
        let (added, left) = super::depths_within(&read.cell, work, held);
        assert!(added.is_empty());
        assert_eq!(left, 1);
    }
}

#[test]
fn what_the_tables_have_no_row_for_takes_the_most_cautious_value() {
    // Criteria 11 and 13.
    let unsurveyed = |class, written: Written| {
        let mut cell = CellFile::default();
        area(&mut cell, 1, -123.0, -122.9, UNSARE, &[]);
        hazard(&mut cell, -122.95, class, written);
        derived(&cell).1
    };
    let given = |text: &str| Some(text.to_owned());
    assert_eq!(
        unsurveyed(WRECKS, &[(CATWRK, "1"), (WATLEV, "1")]),
        given("-15")
    );
    assert_eq!(unsurveyed(OBSTRN, &[(WATLEV, "2")]), given("-15"));
    // A rock that is said to be dry, with no height to say by how much.
    assert_eq!(in_water(UWTROC, &[(WATLEV, "1")]).1, given("-15"));
    // A category that is there and unknown is not the same as none.
    assert_eq!(
        in_water(WRECKS, &[(CATWRK, ""), (WATLEV, "3")]).1,
        given("-15")
    );
}

#[test]
fn a_line_that_only_touches_an_area_meets_it() {
    // Criterion 12: through two corners, and along a side.
    for (from, to) in [
        ((47.9, -123.1), (48.2, -122.8)),
        ((48.0, -123.1), (48.0, -122.8)),
    ] {
        let mut cell = CellFile::default();
        area(&mut cell, 1, -123.0, -122.9, DEPARE, &[(DRVAL1, "5")]);
        cell.node(CONNECTED, 900, from.0, from.1);
        cell.node(CONNECTED, 901, to.0, to.1);
        cell.edge(900, 900, 901, &[]);
        cell.feature(Built {
            primitive: 2,
            class: OBSTRN,
            attributes: vec![(EXPSOU, "1"), (WATLEV, "3")],
            spatial: vec![(EDGE, 900, 1, 255, 255)],
            ..Built::default()
        });
        assert_eq!(derived(&cell), pair("5", "5"), "{from:?} {to:?}");
    }
}
