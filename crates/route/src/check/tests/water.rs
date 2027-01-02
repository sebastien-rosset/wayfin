//! SPEC-0283, criteria 1 to 6. Deep water of 20 m but for what a test adds; zone A1, which asks
//! about half a metre more than the 2.5 m of draft and clearance.

use engine_api::LegWater;

use super::*;
use crate::water::{Station, Tides};

/// Stations with the lowest and highest height of each, by when the leg is begun.
struct Fake {
    stations: Vec<Station>,
    /// Before time 1000 and from it on; with no window, the first.
    heights: Vec<[(f64, f64); 2]>,
}

impl Tides for Fake {
    fn stations(&self) -> &[Station] {
        &self.stations
    }

    fn range(&self, station: usize, window: Option<(i64, i64)>) -> (f64, f64) {
        let later = window.is_some_and(|(from, _)| from >= 1000);
        self.heights[station][usize::from(later)]
    }
}

fn station(id: &str, x: f64, datum: Option<u8>) -> Station {
    Station {
        id: id.to_owned(),
        position: at(x, 500.0),
        datum,
        high_water: None,
        mean: 0.0,
    }
}

/// One station on the leg, sounding as the chart does, with these heights.
fn tide(lowest: f64, highest: f64) -> Fake {
    Fake {
        stations: vec![station("one", 1000.0, Some(12))],
        heights: vec![[(lowest, highest); 2]],
    }
}

fn line() -> [CheckPoint; 2] {
    [at(0.0, 0.0), at(2000.0, 0.0)].map(|position| CheckPoint {
        position,
        method: LegMethod::Rhumb,
        set: None,
    })
}

fn checked(
    things: Vec<Thing>,
    tides: &Fake,
    departs: Option<i64>,
) -> (Vec<FindingKind>, Option<LegWater>) {
    let mut sea = Sea {
        tides,
        windows: vec![departs.map(|at| (at, at + 100))],
        told: vec![None],
    };
    let chart = Chart(things);
    let check = check_sea(&line(), &|_| LIMITS, &chart, Some(&mut sea)).unwrap();
    let kinds = check.findings.into_iter().map(|f| f.kind).collect();
    (kinds, sea.told.remove(0))
}

fn shoal(depth: f64) -> Vec<Thing> {
    with([thing("B", Class::DepthArea, square(900.0, -100.0, 1100.0, 100.0)).depth(depth)])
}

fn shallow(kinds: &[FindingKind]) -> bool {
    kinds
        .iter()
        .any(|kind| matches!(kind, FindingKind::Shallow { .. }))
}

#[test]
fn with_no_station_near_the_charted_depths_are_used() {
    let mut far = tide(-5.0, 5.0);
    far.stations[0].position = at(1000.0, 20_000.0);
    let (kinds, water) = checked(shoal(3.5), &far, None);
    assert_eq!(kinds, []);
    assert_eq!(water, None);
}

#[test]
fn a_low_water_that_leaves_too_little_blocks_and_is_named() {
    assert!(!shallow(&checked(shoal(3.5), &tide(0.0, 2.0), None).0));
    let (kinds, water) = checked(shoal(3.5), &tide(-1.0, 2.0), None);
    assert!(shallow(&kinds));
    let told = LegWater {
        lowest_from_mean: -1.0,
        lowest: -1.0,
        highest: 2.0,
        stations: vec!["one".to_owned()],
    };
    assert_eq!(water, Some(told));
}

#[test]
fn a_shoal_is_passed_when_the_tide_of_the_time_is_high_enough() {
    let mut tides = tide(0.0, 0.0);
    tides.heights = vec![[(3.0, 3.5), (0.5, 1.0)]];
    assert!(!shallow(&checked(shoal(1.0), &tides, Some(0)).0));
    assert!(shallow(&checked(shoal(1.0), &tides, Some(1000)).0));
}

#[test]
fn credit_is_only_given_where_chart_and_station_share_a_datum() {
    for datum in [Some(23), None] {
        let mut tides = tide(3.0, 3.5);
        tides.stations[0].datum = datum;
        assert!(shallow(&checked(shoal(1.0), &tides, None).0), "{datum:?}");
        tides.heights = vec![[(-1.0, 0.0); 2]];
        assert!(shallow(&checked(shoal(3.5), &tides, None).0), "{datum:?}");
    }
}

#[test]
fn of_several_stations_the_worst_counts_and_a_far_one_not_at_all() {
    let stations = vec![
        station("high", 500.0, Some(12)),
        station("low", 1500.0, Some(12)),
        station("far", 40_000.0, Some(12)),
    ];
    let tides = Fake {
        stations,
        heights: vec![[(3.0, 3.5); 2], [(0.0, 1.0); 2], [(-9.0, 9.0); 2]],
    };
    let (kinds, water) = checked(shoal(1.0), &tides, None);
    assert!(shallow(&kinds));
    let water = water.unwrap();
    assert_eq!((water.lowest, water.highest), (0.0, 3.5));
    assert_eq!(water.stations, ["high", "low"]);
    // The one that rises most counts for what is overhead.
    let bridge = bridge(18.0, 17);
    assert!(too_low(&checked(bridge, &tides, None).0));
}

fn bridge(clearance: f64, datum: u8) -> Vec<Thing> {
    with([
        thing("B", Class::Bridge, square(990.0, -100.0, 1010.0, 100.0)).values(|v| {
            v.vertical_clearance = Value::Given(clearance);
            v.vertical_datum = Value::Given(datum);
        }),
    ])
}

fn too_low(kinds: &[FindingKind]) -> bool {
    kinds
        .iter()
        .any(|kind| matches!(kind, FindingKind::OverheadTooLow { .. }))
}

#[test]
fn the_rise_of_the_water_takes_from_the_height_overhead() {
    // The boat needs 16 m.
    assert!(!too_low(
        &checked(bridge(17.0, 16), &tide(-1.0, -0.5), None).0
    ));
    assert!(too_low(&checked(bridge(17.0, 16), &tide(0.0, 2.0), None).0));
    let mut tides = tide(0.0, 2.0);
    tides.stations[0].high_water = Some(1.5);
    assert!(!too_low(&checked(bridge(17.0, 16), &tides, None).0));
    assert!(too_low(&checked(bridge(16.4, 16), &tides, None).0));
    // Above another datum than mean high water, the rise is counted from the station's.
    assert!(too_low(&checked(bridge(17.0, 17), &tides, None).0));
}

// SPEC-0283, criterion 4
#[test]
fn an_area_of_another_datum_takes_the_credit_and_the_allowance_of_high_water() {
    let area = |class, datum| {
        thing("B", class, square(800.0, -200.0, 1200.0, 200.0))
            .values(|v| v.vertical_datum = Value::Given(datum))
    };
    let mut things = shoal(1.0);
    things.push(area(Class::SoundingDatumArea, 3));
    assert!(shallow(&checked(things, &tide(3.0, 3.5), None).0));

    let mut tides = tide(0.0, 2.0);
    tides.stations[0].high_water = Some(1.5);
    let mut things = bridge(17.0, 16);
    things.push(area(Class::VerticalDatumArea, 3));
    assert!(too_low(&checked(things, &tides, None).0));
}

// SPEC-0283, criterion 4
#[test]
fn an_area_of_another_datum_away_from_the_leg_changes_nothing() {
    let away = thing(
        "B",
        Class::SoundingDatumArea,
        square(900.0, 700.0, 1100.0, 900.0),
    )
    .values(|v| v.vertical_datum = Value::Given(3));
    let mut things = shoal(1.0);
    things.push(away);
    assert!(!shallow(&checked(things, &tide(3.0, 3.5), None).0));
}

// SPEC-0283, criterion 10
#[test]
fn where_the_chart_sounds_from_mean_sea_level_the_fall_is_counted_from_there() {
    // The water stays above the station's datum, and falls 1 m below its mean.
    let mut tides = tide(1.0, 3.0);
    tides.stations[0].mean = 2.0;
    let mut things = shoal(3.5);
    things.push(
        thing(
            "B",
            Class::SoundingDatumArea,
            square(800.0, -200.0, 1200.0, 200.0),
        )
        .values(|v| v.vertical_datum = Value::Given(3)),
    );
    assert!(shallow(&checked(things, &tides, None).0));
    assert!(!shallow(&checked(shoal(3.5), &tides, None).0));
}

// SPEC-0283, criterion 11
#[test]
fn a_shortcut_is_judged_with_the_water() {
    let line = [(0.0, 0.0), (1000.0, 500.0), (2000.0, 0.0)].map(|(x, y)| CheckPoint {
        position: at(x, y),
        method: LegMethod::Rhumb,
        set: None,
    });
    let may = |tides: &Fake| {
        crate::check::may_replace(&line, &LIMITS, &Chart(shoal(3.5)), Some(tides)).unwrap()
    };
    assert!(may(&tide(0.0, 2.0)));
    assert!(!may(&tide(-1.0, 2.0)));
}

fn on_datum(kinds: &[FindingKind]) -> bool {
    kinds
        .iter()
        .any(|kind| matches!(kind, FindingKind::ShallowOnDatum { .. }))
}

// SPEC-0346, criteria 2 and 3: a chart that may sound from above the station's datum.
#[test]
fn a_fall_that_the_datums_may_hide_is_reported_and_does_not_block() {
    // The chart of these things sounds from mean lower low water (12).
    let mut tides = tide(0.5, 11.0);
    tides.stations[0].mean = 10.0;
    assert_eq!(checked(shoal(8.0), &tides, None).0, []);
    // Above lowest astronomical tide (23), the chart's datum is higher by an amount not kept.
    tides.stations[0].datum = Some(23);
    let kinds = checked(shoal(8.0), &tides, None).0;
    assert!(on_datum(&kinds) && !shallow(&kinds), "{kinds:?}");
    assert!(kinds.iter().all(|kind| !kind.blocks()));
    // Deep enough for any such datum.
    assert_eq!(checked(shoal(20.0), &tides, None).0, []);
    // What is shallow anyway is said as that.
    let kinds = checked(shoal(1.0), &tides, None).0;
    assert!(shallow(&kinds) && !on_datum(&kinds), "{kinds:?}");
}

// SPEC-0346, criterion 2: the report stands beside what else the chart says.
#[test]
fn the_datum_report_hides_nothing_else() {
    let mut tides = tide(0.5, 11.0);
    tides.stations[0].mean = 10.0;
    tides.stations[0].datum = Some(23);
    let wreck = thing("B", Class::Wreck, square(900.0, -100.0, 1100.0, 100.0)).depth(8.0);
    let restricted = with([wreck.attribute(131, "7")]);
    let kinds = checked(restricted, &tides, None).0;
    assert!(kinds.contains(&FindingKind::EntryProhibited), "{kinds:?}");
    assert!(on_datum(&kinds), "{kinds:?}");
}

// SPEC-0346, criterion 2: a sounding too far to count takes nothing from the report.
#[test]
fn a_shallow_sounding_off_the_track_does_not_hide_the_report() {
    let mut tides = tide(0.5, 11.0);
    tides.stations[0].mean = 10.0;
    tides.stations[0].datum = Some(23);
    let soundings = thing(
        "B",
        Class::Soundings,
        Shape::Soundings(vec![(m(1000.0, 0.0), 8.0), (m(1000.0, 300.0), 1.0)]),
    );
    let kinds = checked(with([soundings]), &tides, None).0;
    assert!(on_datum(&kinds), "{kinds:?}");
}
